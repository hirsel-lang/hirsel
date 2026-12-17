use super::*;
use crate::capture::{Provenance, SymbolSource};
use crate::{ObservationOptions, Profile, SourceRoots, run_rolling, snapshot};
use hirsel_core_rt as _;
use hirsel_rt_kernel::{
    prof,
    prof_join::{self, Edge, Entity, Served, Stage},
};
use std::fs::{self, File};
use std::time::{Duration, Instant};

#[inline(never)]
fn rolling_busy_leaf(duration: Duration) {
    let start = Instant::now();
    let mut value = 1u64;
    while start.elapsed() < duration {
        for _ in 0..100_000 {
            value = std::hint::black_box(value.wrapping_mul(3).wrapping_add(1));
        }
    }
}

fn stage(id: u64, edge: Edge) {
    prof_join::mark(Stage::Request, edge, (Entity::Request, id), Served::ONE);
}

#[test]
fn busy_wait_and_wrap() {
    exercise(false);
}

#[cfg(target_os = "linux")]
#[test]
fn denied_sampling_preserves_the_runtime_cut() {
    const DENIED: &str = "HIRSEL_PROF_ROLLING_TEST_DENIED";
    if std::env::var_os(DENIED).is_some() {
        perf::tests::deny_perf();
        exercise(true);
        println!("verified denied rolling capture");
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "host::rolling_cpu::tests::denied_sampling_preserves_the_runtime_cut",
            "--nocapture",
        ])
        .env(DENIED, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("verified denied rolling capture"));
}

fn exercise(denied: bool) {
    if let Some(path) = std::env::var_os("HIRSEL_PROFILE") {
        let path = std::path::PathBuf::from(path);
        let out = path.ancestors().nth(3).unwrap().join("busy.hprof");
        let _run = prof::Run::start().unwrap();
        let _worker = prof::Worker::enter();
        stage(1, Edge::Begin);
        rolling_busy_leaf(Duration::from_millis(180));
        stage(1, Edge::End);
        stage(2, Edge::Begin);
        std::thread::sleep(Duration::from_millis(100));
        stage(2, Edge::End);
        snapshot(&out).unwrap();
        stage(3, Edge::Begin);
        rolling_busy_leaf(Duration::from_millis(900));
        stage(3, Edge::End);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("busy.hprof");
    #[cfg(target_os = "linux")]
    let bytes = 2
        * ((perf::online_cpus().unwrap().len()
            * (perf::Ring::mapped_bytes(false).unwrap() + perf::Ring::mapped_bytes(true).unwrap())
            + (3 << 20)) as u64);
    #[cfg(target_os = "macos")]
    let bytes = 2 << 20;
    let options = CaptureOptions {
        out: &out,
        pmu: None,
        stack_bytes: None,
        freq: 997,
        kernel: false,
    };
    assert!(RollingCpu::new(&options, 1 << 20).is_err());
    let status = run_rolling(
        &Launch {
            executable: &std::env::current_exe().unwrap(),
            arguments: &[
                "host::rolling_cpu::tests::busy_wait_and_wrap".into(),
                "--exact".into(),
                "--nocapture".into(),
                "--test-threads=1".into(),
            ],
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
        &options,
        bytes,
        None,
        |_, _| Ok(SymbolSource::SymtabOnly),
    )
    .unwrap();
    assert!(status.success());
    for (name, stage) in [(dir.path().join("busy.hprof.1.hprof"), 1), (out, 3)] {
        let profile = Profile::open(&name).unwrap();
        let db = profile.connection();
        let quality = profile.quality().unwrap();
        assert_eq!(quality["recorder_bytes"], bytes);
        assert!(quality["recorder_charged_bytes"].as_u64().unwrap() <= bytes);
        assert_eq!(quality["cpu_requested_hz"], 997);
        let inside = |id: i64| -> i64 {
            db.query_row("SELECT count(*) FROM cpu_sample s JOIN thread t ON t.id=s.thread_id JOIN stage_interval i ON t.tid=i.begin_tid AND i.entity_id=?1 AND i.stage='request' WHERE s.ts_ns>=i.start_ns AND s.ts_ns<i.end_ns", [id],|row|row.get(0)).unwrap()
        };
        let busy = inside(stage);
        let wait = inside(2);
        eprintln!(
            "stage={stage} busy={busy} wait={wait} cpu={} total={} evicted={} lost={} truncated={} bytes={} reason={}",
            quality["cpu_status"],
            quality["samples_total"],
            quality["cpu_samples_evicted"],
            quality["samples_lost"],
            quality["stacks_truncated"],
            quality["recorder_charged_bytes"],
            quality["fallback_reason"]
        );
        assert_eq!(db.query_row("SELECT count(*) FROM stage_interval WHERE entity_id=?1 AND duration_ns>0 AND boundary IS NULL",[stage],|row|row.get::<_,i64>(0)).unwrap(),1);
        if denied {
            assert_eq!(quality["cpu_status"], "unavailable");
            assert!(
                quality["fallback_reason"]
                    .as_str()
                    .unwrap()
                    .contains("seccomp filter is active")
            );
        }
        if quality["cpu_status"] == "unavailable" {
            let reason = quality["fallback_reason"].as_str().unwrap();
            assert!(
                reason.contains("Permission denied")
                    || reason.contains("Operation not permitted")
                    || reason.contains("Function not implemented"),
                "{reason}"
            );
            assert_eq!(quality["cpu_enabled"], 0);
            assert_eq!(quality["samples_total"], 0);
            assert!(
                quality["fallback_reason"]
                    .as_str()
                    .unwrap()
                    .contains("perf_event_open(cpu-clock)")
            );
            assert!(
                quality["warnings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|w| w == "cpu_sampling_unavailable")
            );
            continue;
        }
        assert_eq!(quality["cpu_enabled"], 1);
        assert!(busy > 5 && wait < busy / 4, "{quality}");
        let hot:i64=db.query_row("SELECT coalesce(sum(s.sample_count),0) FROM fn_cpu_summary s JOIN function f ON f.id=s.function_id WHERE f.name LIKE '%rolling_busy_leaf%'",[],|r|r.get(0)).unwrap();
        assert!(hot > busy / 2, "busy={busy}, hot={hot}, {quality}");
        assert_eq!(db.query_row("SELECT count(*) FROM cpu_sample s LEFT JOIN thread t ON s.thread_id=t.id WHERE t.id IS NULL OR s.ts_ns<t.start_ns OR s.ts_ns>t.end_ns OR s.ts_ns>(SELECT value FROM run_meta WHERE key='snapshot_ns')",[],|row|row.get::<_,i64>(0)).unwrap(),0);
        if stage == 3 {
            assert!(quality["cpu_samples_evicted"].as_u64().unwrap() > 0);
            assert_eq!(inside(1), 0);
            let broken = dir.path().join("corrupt.hprof");
            fs::copy(&name, &broken).unwrap();
            let altered = rusqlite::Connection::open(&broken).unwrap();
            altered
                .execute("UPDATE run_meta SET value=0 WHERE key='cpu_last_ns'", [])
                .unwrap();
            assert_eq!(
                Profile::open(&broken).err().unwrap().to_string(),
                "inconsistent rolling CPU evidence"
            );
        }
    }
}

#[test]
fn walked_cut_validates_mapping_lifetime_and_truncation() {
    use hirsel_observation_format::{Kind, MAGIC};
    let dir = tempfile::tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let provenance = Provenance::load(&exe, &mut File::open(&exe).unwrap(), |_, _| {
        Ok(SymbolSource::OffsetsOnly)
    })
    .unwrap();
    for (index, time) in [5, 11, 7].into_iter().enumerate() {
        let mut bytes = MAGIC.to_vec();
        let mut record = |ts: u64, kind: Kind, seq: u64, words: &[u64], tail: &[u8]| {
            bytes.extend(ts.to_le_bytes());
            bytes.extend((if seq == 0 { 4u32 } else { 0 }).to_le_bytes());
            bytes.extend((kind as u16).to_le_bytes());
            bytes.extend((words.len() as u16).to_le_bytes());
            bytes.extend((tail.len() as u32).to_le_bytes());
            bytes.extend(seq.to_le_bytes());
            for word in words {
                bytes.extend(word.to_le_bytes());
            }
            bytes.extend(tail);
        };
        record(
            10,
            Kind::Snapshot,
            u64::MAX,
            &[3, 0, 0, 0, 2 << 20, 2 << 20, 0, 0, 0],
            &[],
        );
        record(
            6,
            Kind::Mapping,
            0,
            &[],
            b"1000-2000 r-xp 0 00:00 0 [anonymous]",
        );
        record(time, Kind::CpuSample, 0, &[99, 4, 1, 0x1010, 0x1050], &[]);
        record(12, Kind::Loss, 0, &[0, 0, 0, 2, 1], &[]);
        record(12, Kind::End, u64::MAX, &[1, 1, 0], &[]);
        let raw = dir.path().join("raw");
        fs::write(&raw, bytes).unwrap();
        let observation = Observation::read(&raw).unwrap();
        let writer = ProfileWriter::create(&dir.path().join(index.to_string())).unwrap();
        let db = writer.connection();
        let mut import = Import::new(
            db,
            2,
            SourceRoots::default(),
            provenance.main.clone(),
            provenance.identity,
        );
        let result = walked(&observation, &mut import, 1, 10);
        if time == 7 {
            assert!(result.unwrap());
            assert_eq!(db.query_row("SELECT t.tid,s.period,s.stack_root FROM cpu_sample s JOIN thread t ON t.id=s.thread_id",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?))).unwrap(),(99,4,"truncated".to_string()));
        } else {
            assert_eq!(
                result.unwrap_err().to_string(),
                "invalid rolling CPU sample"
            );
        }
    }
}
