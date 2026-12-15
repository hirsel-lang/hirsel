use super::*;
use crate::{ProfileWriter, Query, RunMeta, query};
use hirsel_rt_kernel::prof::testing::Stream;
use serde_json::json;

fn profile(dir: &tempfile::TempDir, name: &str, bytes: Option<Vec<u8>>) -> std::path::PathBuf {
    let path = dir.path().join(name);
    let writer = ProfileWriter::create(&path).unwrap();
    if let Some(bytes) = bytes {
        let wire = path.with_extension("observations");
        std::fs::write(&wire, bytes).unwrap();
        Observation::read(&wire)
            .unwrap()
            .store(writer.connection())
            .unwrap();
    }
    writer
        .finish(&RunMeta {
            capture_mode: "run",
            target: "x86_64-unknown-linux-gnu",
            cmdline: "[]",
            build_id: "",
            image_digest: "",
            symbol_tier: "offsets_only",
            clock: "CLOCK_MONOTONIC",
            primary_event: "cycles",
            primary_unit: "cycles",
            freq_hz: 99,
            fallback_reason: "",
            start_ns: 0,
            duration_ns: 500,
            samples_lost: 0,
        })
        .unwrap();
    path
}

fn rows(path: &Path, sql: &str) -> serde_json::Value {
    query(
        path,
        Query::Sql {
            statement: sql,
            timeout: std::time::Duration::from_secs(2),
        },
        20,
    )
    .unwrap()
    .result["rows"]
        .clone()
}

#[test]
fn disabled_and_quiet_captures_are_distinct_from_missing_workers() {
    let dir = tempfile::tempdir().unwrap();
    let disabled = profile(&dir, "cpu.hprof", None);
    let mut s = Stream::new(1024);
    s.on_this_thread(28, || {});
    s.on_this_thread(32, || {});
    let mut bytes = s.finish();
    let quiet = profile(&dir, "quiet.hprof", Some(bytes.clone()));
    let disabled_quality = crate::capture_quality(&disabled).unwrap();
    assert_eq!(disabled_quality["cpu_enabled"], 1);
    assert_eq!(disabled_quality["tasks_enabled"], 0);
    assert_eq!(disabled_quality["joins_enabled"], 0);
    let quality = crate::capture_quality(&quiet).unwrap();
    assert_eq!(quality["tasks_enabled"], 1);
    assert_eq!(quality["memory_enabled"], 0);
    assert_eq!(quality["runtime_workers_expected"], 2);
    assert_eq!(quality["runtime_workers_retired"], 2);
    assert_eq!(
        rows(
            &quiet,
            "SELECT sequence,tid,lost FROM worker_coverage ORDER BY sequence"
        ),
        json!([[0, 28, 0], [1, 32, 0]])
    );
    assert_eq!(rows(&quiet, "SELECT * FROM loss_ledger"), json!([]));

    let size = HEADER_BYTES + 3 * 8;
    bytes.drain(8..8 + size);
    let missing = profile(&dir, "missing.hprof", Some(bytes));
    let quality = crate::capture_quality(&missing).unwrap();
    assert_eq!(quality["runtime_trace_complete"], 1);
    assert_eq!(quality["runtime_workers_retired"], 1);
    assert_eq!(quality["warnings"], json!(["missing_worker_footers"]));
    assert_eq!(
        rows(&missing, "SELECT cause,count FROM loss_ledger"),
        json!([["missing_worker", 1]])
    );
}

#[test]
fn writer_loss_is_local_to_its_category_and_window_including_the_retirement_tail() {
    let mut s = Stream::new(256);
    for (i, start) in [(1, 10), (2, 40), (3, 70), (4, 100)] {
        s.record(7, start, Kind::State, &[1, i, 2, 4, 0]);
        if i != 4 {
            s.record(15, start + 6, Kind::Wake, &[1, i, 2, 0, 0, 0]);
            s.record(7, start + 8, Kind::State, &[1, i, 0, 0, 0]);
        }
    }
    for (tid, at, kind) in [
        (21, 14, Kind::Alloc),
        (22, 46, Kind::Wake),
        (23, 76, Kind::Mark),
    ] {
        s.record(tid, at, kind, &[0; 40]);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = profile(&dir, "windows.hprof", Some(s.finish()));
    assert_eq!(
        rows(
            &path,
            "SELECT start_ns,boundary FROM task_wait_episode ORDER BY start_ns"
        ),
        json!([
            [10, "timer"],
            [40, "event_loss"],
            [70, "timer"],
            [100, "open_wait"]
        ])
    );
    assert_eq!(
        rows(
            &path,
            "SELECT sequence,tid,lost_tasks,lost_joins,lost_memory,unlocated FROM worker_coverage WHERE lost>0 ORDER BY sequence"
        ),
        json!([
            [2, 21, 0, 0, 1, 0],
            [3, 22, 1, 0, 0, 0],
            [4, 23, 0, 1, 0, 0]
        ])
    );
    let losses = query(&path, Query::Losses, 20).unwrap();
    assert_eq!(losses.quality["runtime_events_lost"], 3);
    assert!(
        losses.quality["warnings"]
            .as_array()
            .unwrap()
            .contains(&json!("open_waits"))
    );
}
