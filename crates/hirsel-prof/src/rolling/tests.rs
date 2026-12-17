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

fn live(path: PathBuf, automatic: bool, producer: bool) {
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
    if producer {
        live_incident(&out, &path);
    }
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
    assert_eq!(q["hprof_version"], 9);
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
        live(raw.into(), automatic, case == "producer_incident");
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
    if case == "producer_incident" {
        assert_eq!(q["incident_failures"], 1);
        assert_eq!(q["incidents_published"], 2);
    }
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

#[test]
fn producer_incident() {
    exercise("producer_incident", false)
}

fn live_incident(out: &Path, raw: &Path) {
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader};
    let connect = || {
        BufReader::new(
            UnixStream::connect(std::env::var_os("HIRSEL_PROFILE_EVENTS").unwrap()).unwrap(),
        )
    };
    let ask = |c: &mut BufReader<UnixStream>, req: Value| -> Value {
        writeln!(c.get_mut(), "{req}").unwrap();
        let mut line = String::new();
        c.get_mut()
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        c.take(2048).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    let mut a = connect();
    let mut b = connect();
    let hello = json!({"op":"hello","version":1});
    let id = ask(&mut a, hello.clone());
    let second = ask(&mut b, hello);
    assert_eq!(id["pid"], std::process::id());
    assert_eq!(id["session"], second["session"]);
    assert_ne!(id["source"], second["source"]);
    assert_eq!(id["clock"], crate::host::CLOCK);
    let common = |identity: &Value, op: &str| json!({"op":op,"pid":id["pid"],"source":identity["source"],"session":id["session"],"window":u64::MAX,"sequence":42});
    let now = || crate::host::monotonic_ns().unwrap();
    let begin = |identity: &Value| {
        let mut x = common(identity, "begin");
        x["start_ns"] = now().into();
        x["thread_start_ns"] = id["now_ns"].clone();
        x["tid"] = 1.into();
        x["kind"] = "frame".into();
        x["threshold_ns"] = 50_000_000.into();
        x["correlation"] = u64::MAX.into();
        x
    };
    let mut wrong = begin(&id);
    wrong["session"] = "bad".into();
    assert_eq!(ask(&mut a, wrong)["ok"], false);
    let mut other = begin(&second);
    other["threshold_ns"] = Value::Null;
    assert_eq!(ask(&mut b, other)["ok"], true);
    let mut end = common(&second, "end");
    end["submitted_ns"] = now().into();
    end["end_ns"] = now().into();
    assert_eq!(ask(&mut b, end)["ok"], true);
    for seq in 43..=44 {
        let mut frame = begin(&second);
        frame["threshold_ns"] = Value::Null;
        frame["sequence"] = seq.into();
        assert_eq!(ask(&mut b, frame)["ok"], true);
        let mut end = common(&second, "end");
        end["sequence"] = seq.into();
        if seq == 43 {
            end["submitted_ns"] = now().into();
        }
        end["end_ns"] = now().into();
        assert_eq!(ask(&mut b, end)["ok"], true);
    }
    assert_eq!(ask(&mut a, begin(&id))["ok"], true);
    assert_eq!(ask(&mut a, begin(&id))["ok"], false);
    thread::sleep(Duration::from_millis(100));
    let mut present = common(&second, "present");
    present["presentation"] = "presented".into();
    present["presented_ns"] = 0.into();
    present["callback_ns"] = now().into();
    assert_eq!(ask(&mut b, present.clone())["ok"], false);
    present["presented_ns"] = now().into();
    present["callback_ns"] = now().into();
    assert_eq!(ask(&mut b, present)["ok"], true);
    let incident = sibling(out, ".incident.hprof");
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while !incident.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "no incident before completion"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let mut selection = hirsel_core_ids::prof_job::Selection {
        start_ns: None,
        end_ns: None,
        limit: 128,
        incident: None,
    };
    let report = crate::timeline(&incident, &selection).unwrap();
    assert_eq!(report["incident"]["event_id"], report["events"][0]["id"]);
    assert!(report["events"][0]["end_ns"].is_null());
    assert_eq!(report["events"][1]["presentation"], "presented");
    assert_eq!(report["events"][1]["correlation"], u64::MAX.to_string());
    assert_eq!(report["coverage"]["producer_rejected"], "3");
    assert!(!report["slices"].as_array().unwrap().is_empty());
    selection.start_ns = Some(
        report["events"][1]["callback_ns"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            + 1,
    );
    let outstanding = crate::timeline(&incident, &selection).unwrap();
    assert_eq!(outstanding["events"].as_array().unwrap().len(), 2);
    assert_eq!(
        outstanding["events"][0]["id"],
        report["incident"]["event_id"]
    );
    assert_eq!(outstanding["events"][1]["sequence"], "43");
    assert_eq!(outstanding["events"][1]["presentation"], "pending");
    assert!(outstanding["events"][1]["presented_ns"].is_null());
    selection.limit = 1;
    selection.incident = Some(report["incident"]["id"].as_str().unwrap().into());
    let pinned = crate::timeline(&incident, &selection).unwrap();
    assert_eq!(pinned["coverage"]["truncated"], true);
    assert_eq!(pinned["events"][0]["id"], report["events"][0]["id"]);
    selection.incident = Some("wrong".into());
    assert!(crate::timeline(&incident, &selection).is_err());
    let profile = Profile::open(&incident).unwrap();
    assert_eq!(
        profile
            .connection()
            .query_row("SELECT count(*) FROM producer_event", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        profile
            .connection()
            .query_row("SELECT source FROM incident", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        id["source"]
    );
    let before = report["incident"]["id"].clone();
    let mut again = begin(&id);
    again["sequence"] = 43.into();
    again["threshold_ns"] = 1.into();
    assert_eq!(ask(&mut a, again.clone())["ok"], true);
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    selection.start_ns = None;
    selection.incident = None;
    loop {
        let current = crate::timeline(&incident, &selection).unwrap();
        if current["incident"]["id"] != before {
            assert_eq!(current["incident"]["replaced"], "1");
            assert_eq!(current["events"][0]["sequence"], "43");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "no replacement");
        thread::sleep(Duration::from_millis(20));
    }
    selection.incident = Some(before.as_str().unwrap().into());
    assert!(crate::timeline(&incident, &selection).is_err());
    // Simulate an occupied raw destination during the next incident.
    let pending = raw.with_extension("pending");
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while !raw.with_extension("idle").exists() {
        assert!(std::time::Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    File::create_new(&pending).unwrap();
    again["sequence"] = 44.into();
    again["start_ns"] = now().into();
    assert_eq!(ask(&mut a, again)["ok"], true);
    while pending.exists() {
        assert!(std::time::Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    selection.incident = None;
    let retained = crate::timeline(&incident, &selection).unwrap();
    assert_eq!(retained["incident"]["replaced"], "1");
    assert_eq!(retained["events"][0]["sequence"], "43");
}

#[test]
fn full_run_producer_alignment() {
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader};
    if std::env::var_os("HIRSEL_PROFILE").is_some() {
        let _run = prof::Run::start().expect("profiled process");
        let _worker = prof::Worker::enter();
        let socket =
            UnixStream::connect(std::env::var_os("HIRSEL_PROFILE_EVENTS").unwrap()).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(socket);
        let mut ask = |request: Value| {
            writeln!(reader.get_mut(), "{request}").unwrap();
            let mut line = String::new();
            reader.by_ref().take(2048).read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        };
        let hello = ask(json!({"op":"hello","version":1}));
        assert_eq!(hello["rolling"], false);
        let mut begin = json!({"op":"begin","kind":"work","start_ns":crate::host::monotonic_ns().unwrap(),
            "thread_start_ns":hello["now_ns"],"session":hello["session"],"pid":hello["pid"],
            "tid":1,"window":0,"source":hello["source"],"sequence":1,"threshold_ns":1});
        assert_eq!(ask(begin.clone())["ok"], false);
        begin["threshold_ns"] = Value::Null;
        assert_eq!(ask(begin)["ok"], true);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("run.hprof");
    let raw = dir.path().join("capture");
    File::create_new(&raw).unwrap();
    let status = crate::run(
        &Launch {
            executable: &std::env::current_exe().unwrap(),
            arguments: &[
                "rolling::tests::full_run_producer_alignment".into(),
                "--exact".into(),
                "--nocapture".into(),
                "--test-threads=1".into(),
            ],
            record: None,
            observation: Some(ObservationOptions {
                path: &raw,
                tasks: true,
                mem: None,
                memory: Default::default(),
            }),
            source_roots: &SourceRoots::default(),
            stdio: None,
        },
        &CaptureOptions {
            out: &out,
            freq: 99,
            pmu: None,
            kernel: false,
            stack_bytes: None,
        },
        |_, _| Ok(SymbolSource::OffsetsOnly),
    )
    .unwrap();
    assert!(status.success());
    let report = crate::timeline(
        &out,
        &hirsel_core_ids::prof_job::Selection {
            start_ns: None,
            end_ns: None,
            limit: 128,
            incident: None,
        },
    )
    .unwrap();
    assert_eq!(report["mode"], "run");
    assert_eq!(report["events"][0]["kind"], "work");
    assert_eq!(report["coverage"]["producer_rejected"], "1");
    assert_eq!(report["clock"], crate::host::CLOCK);
    assert!(report["incident"].is_null());
}
