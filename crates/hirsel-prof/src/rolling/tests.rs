use super::*;
use crate::{Profile, Query, SourceRoots, query};
use hirsel_core_rt as _;
use hirsel_rt_kernel::{
    Context, causes, context, prof,
    prof_join::{self, Counter, Edge, Entity, Served, Stage},
    tasks,
};
use std::sync::{Arc, Barrier, mpsc};
use std::thread;

struct Blocked {
    entered: Barrier,
    release: std::sync::Mutex<mpsc::Receiver<()>>,
}

unsafe extern "C" fn parked(_: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: run_root copies a pointer to the Blocked value pinned by the worker.
    let gate = unsafe { &**input.cast::<*const Blocked>() };
    prof_join::mark(
        Stage::Request,
        Edge::Begin,
        (Entity::Request, 41),
        Served::ONE,
    );
    gate.entered.wait();
    let _ = gate.release.lock().unwrap().recv();
    prof_join::mark(
        Stage::Request,
        Edge::End,
        (Entity::Request, 41),
        Served::ONE,
    );
    0
}

fn live(path: PathBuf, automatic: bool) {
    let out = path.ancestors().nth(3).unwrap().join("live.hprof");
    let run = prof::Run::start().expect("profiled process");
    let (release, receiver) = mpsc::channel();
    let gate = Arc::new(Blocked {
        entered: Barrier::new(2),
        release: std::sync::Mutex::new(receiver),
    });
    let worker = gate.clone();
    let blocked = thread::spawn(move || {
        let mut ctx = context::new(1 << 20);
        causes::task_start(&mut ctx).unwrap();
        let before = ctx.available();
        let mut ptr = Arc::as_ptr(&worker);
        let mut result = 0u8;
        // SAFETY: the worker owns the root and keeps both operands alive through its return.
        let status = unsafe {
            tasks::run_root(
                &mut ctx,
                parked,
                (&raw mut ptr).cast(),
                &mut result,
                size_of_val(&ptr),
                0,
                Default::default(),
            )
        };
        assert_eq!(status, 0);
        assert_eq!(ctx.available(), before);
    });
    gate.entered.wait();
    let healthy = prof::Worker::enter();
    for id in 0..10_000 {
        prof_join::count(Counter::Operations, (Entity::Unit, 7), id);
    }
    let complete = |id| {
        prof_join::mark(
            Stage::Request,
            Edge::Begin,
            (Entity::Request, id),
            Served::ONE,
        );
        prof_join::mark(
            Stage::Request,
            Edge::End,
            (Entity::Request, id),
            Served::ONE,
        );
    };
    complete(42);
    let first = if automatic {
        let path = numbered(&out, 1);
        while !path.try_exists().unwrap() {
            thread::sleep(Duration::from_millis(5));
        }
        path
    } else {
        snapshot(&out).unwrap()
    };
    let report = query(&first, Query::Stages, 20).unwrap();
    let q = &report.quality;
    assert_eq!(q["hprof_version"], 8);
    assert_eq!(q["capture_mode"], "rolling");
    assert_eq!(q["runtime_trace_complete"], 1);
    assert_eq!(q["runtime_workers_active"], 2);
    assert_eq!(q["runtime_workers_retired"], 0);
    assert_eq!(q["runtime_events_lost"], 0);
    assert!(q["runtime_events_evicted"].as_u64().unwrap() > 9000);
    assert_eq!(
        q["runtime_events_retained"].as_u64().unwrap()
            + q["runtime_events_evicted"].as_u64().unwrap(),
        q["runtime_events_attempted"].as_u64().unwrap()
    );
    assert_eq!(
        q["snapshot_trigger"],
        if automatic { "threshold" } else { "manual" }
    );
    if automatic {
        assert_eq!(q["trigger_request"], 41);
    }
    assert_eq!(
        report.result["linked_waits"]["rows"],
        serde_json::json!([
            [41, "open", null, null, null, null, null, null],
            [42, "observed", null, null, null, null, null, null]
        ])
    );
    assert!(!out.exists());
    complete(43);
    if !automatic {
        let idle = path.with_extension("idle");
        let automatic = path.with_extension("automatic");
        fs::rename(&idle, &automatic).unwrap();
        assert_eq!(
            snapshot(&out).unwrap_err().to_string(),
            "another snapshot is in progress"
        );
        fs::rename(&automatic, &idle).unwrap();
        let pending = path.with_extension("pending");
        fs::write(&pending, b"stale").unwrap();
        assert_eq!(
            snapshot(&out).unwrap_err().to_string(),
            "snapshot failed before publication"
        );
        assert!(!numbered(&out, 2).exists());
    }
    let next = snapshot(&out).unwrap();
    let latest = query(
        &next,
        Query::Sql {
            statement: "SELECT entity_id,duration_ns IS NULL FROM stage_interval WHERE stage='request' ORDER BY entity_id",
            timeout: Duration::from_secs(2),
        },
        10,
    ).unwrap();
    assert_eq!(
        latest.result["rows"],
        serde_json::json!([[41, 1], [42, 0], [43, 0]])
    );
    assert_eq!(latest.quality["snapshot_trigger"], "manual");
    release.send(()).unwrap();
    blocked.join().unwrap();
    drop(healthy);
    drop(run);
}

fn exercise(case: &str, automatic: bool) {
    if let Some(raw) = std::env::var_os("HIRSEL_PROFILE") {
        live(raw.into(), automatic);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let directory = dir.path().join("profile".repeat(18));
    fs::create_dir(&directory).unwrap();
    let out = directory.join("live.hprof");
    let args = [
        format!("rolling::tests::{case}"),
        "--exact".into(),
        "--nocapture".into(),
        "--test-threads=1".into(),
    ];
    let status = run_rolling(
        &Launch {
            executable: &std::env::current_exe().unwrap(),
            arguments: &args,
            record: None,
            observation: Some(ObservationOptions {
                path: &out,
                tasks: true,
                mem: None,
                memory: Default::default(),
            }),
            source_roots: &SourceRoots::default(),
            stdio: None,
        },
        &CaptureOptions {
            out: &out,
            freq: 0,
            pmu: None,
            kernel: false,
            stack_bytes: None,
        },
        1 << 20,
        automatic.then_some(100_000_000),
        |_, _| Ok(SymbolSource::OffsetsOnly),
    )
    .unwrap();
    assert!(status.success());
    let q = Profile::open(&out).unwrap().quality().unwrap();
    assert_eq!(q["capture_mode"], "rolling");
    assert_eq!(q["snapshot_trigger"], "exit");
    assert_eq!(q["runtime_workers_retired"], 2);
    assert_eq!(q["runtime_workers_active"], 0);
    assert_eq!(
        query(&out, Query::Stages, 20).unwrap().result["request_latency"]["requests"],
        3
    );
    let corrupt = dir.path().join("corrupt.hprof");
    fs::copy(&out, &corrupt).unwrap();
    let db = rusqlite::Connection::open(&corrupt).unwrap();
    db.execute(
        "UPDATE run_meta SET value=value+1 WHERE key='runtime_events_attempted'",
        [],
    )
    .unwrap();
    assert_eq!(
        Profile::open(&corrupt).err().unwrap().to_string(),
        "inconsistent rolling profile evidence"
    );
    let export = dir.path().join("corrupt.pprof");
    for (change, refusal) in [
        (
            "UPDATE run_meta SET value='rolling ' WHERE key='capture_mode'",
            r#"unsupported .hprof capture_mode "rolling ""#,
        ),
        (
            "UPDATE run_meta SET value=x'72756e' WHERE key='capture_mode'",
            "invalid .hprof capture_mode: expected text",
        ),
        (
            "DELETE FROM run_meta WHERE key='capture_mode'",
            "profile is missing capture_mode",
        ),
    ] {
        assert_eq!(db.execute(change, []).unwrap(), 1);
        assert_eq!(Profile::open(&corrupt).err().unwrap().to_string(), refusal);
        assert_eq!(
            crate::export_pprof(&corrupt, &export)
                .unwrap_err()
                .to_string(),
            refusal
        );
        assert!(!export.exists());
        for (base, head) in [(&out, &corrupt), (&corrupt, &out)] {
            let diff = Query::Diff {
                head,
                by: crate::By::SelfCost,
                group: crate::Group::DefPath,
                min_delta_pct: 0.0,
            };
            assert_eq!(query(base, diff, 1).err().unwrap().to_string(), refusal);
        }
    }
}

#[test]
fn manual_snapshot_while_worker_is_parked() {
    exercise("manual_snapshot_while_worker_is_parked", false)
}

#[test]
fn threshold_snapshot_before_request_completion() {
    exercise("threshold_snapshot_before_request_completion", true)
}
