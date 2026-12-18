use super::*;
use crate::{Profile, ProfileWriter, Query, RunMeta, query};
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
            capture_mode: crate::CaptureMode::Run,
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
    let disabled_quality = Profile::open(&disabled).unwrap().quality().unwrap();
    assert_eq!(disabled_quality["cpu_enabled"], 1);
    assert_eq!(disabled_quality["tasks_enabled"], 0);
    assert_eq!(disabled_quality["joins_enabled"], 0);
    let quality = Profile::open(&quiet).unwrap().quality().unwrap();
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

    let size = HEADER_BYTES + 5 * 8;
    bytes.drain(8..8 + size);
    let missing = profile(&dir, "missing.hprof", Some(bytes));
    let quality = Profile::open(&missing).unwrap().quality().unwrap();
    assert_eq!(quality["runtime_trace_complete"], 1);
    assert_eq!(quality["runtime_workers_retired"], 1);
    assert_eq!(quality["runtime_workers_observed"], 1);
    assert!(quality.get("runtime_events_attempted").is_none());
    assert_eq!(quality["warnings"], json!(["missing_worker_footers"]));
    assert_eq!(
        rows(&missing, "SELECT cause,count FROM loss_ledger"),
        json!([["missing_worker", 1]])
    );
}

#[test]
fn writer_loss_is_local_to_its_category_and_window_including_the_retirement_tail() {
    let mut s = Stream::new(4 * (HEADER_BYTES + 5 * 8));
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

#[test]
fn same_endpoints_separate_membership_from_timing_across_writer_lifetimes() {
    use hirsel_observation_format::{Edge, Entity, GapCause, Stage};
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("cut");
    let mut wire = MAGIC.to_vec();
    let mut record = |ts: u64, tid: u32, sequence: u64, kind: Kind, words: &[u64]| {
        wire.extend(ts.to_le_bytes());
        wire.extend(tid.to_le_bytes());
        wire.extend((kind as u16).to_le_bytes());
        wire.extend((words.len() as u16).to_le_bytes());
        wire.extend(0u32.to_le_bytes());
        wire.extend(sequence.to_le_bytes());
        for word in words {
            wire.extend(word.to_le_bytes());
        }
    };
    record(
        900,
        0,
        u64::MAX,
        Kind::Snapshot,
        &[1, 0, 0, 0, 1 << 20, 900000, 0, 0, 0],
    );
    record(901, 12, 0, Kind::Gap, &[1, 1, 310, 310, Kind::Link as u64]);
    record(901, 12, 0, Kind::Loss, &[1, 0, 0, 1, 1]);
    for (ts, edge) in [(10, Edge::Begin), (810, Edge::End)] {
        record(
            ts,
            12,
            1,
            Kind::Mark,
            &[
                Stage::Request as u64,
                edge as u64,
                Entity::Request as u64,
                41,
                1,
                0,
                0,
            ],
        );
    }
    record(902, 12, 1, Kind::Loss, &[0, 0, 0, 2, 0]);
    record(903, 0, u64::MAX, Kind::End, &[2, 1, 0]);
    let gap = 8 + HEADER_BYTES + 9 * 8;
    let footer = gap + HEADER_BYTES + 5 * 8;
    let word =
        |offset: usize, i: usize| offset + HEADER_BYTES + i * 8..offset + HEADER_BYTES + i * 8 + 8;
    for (i, (cause, tag, status, elapsed)) in [
        (
            GapCause::Lost,
            Kind::Link,
            "possible_missing_link",
            Some(800),
        ),
        (
            GapCause::Omitted,
            Kind::Link,
            "possible_missing_link",
            Some(800),
        ),
        (
            GapCause::Evicted,
            Kind::Link,
            "possible_missing_link",
            Some(800),
        ),
        (GapCause::Evicted, Kind::Mark, "gap", None),
        (GapCause::Omitted, Kind::Alloc, "observed", Some(800)),
        (GapCause::Evicted, Kind::CpuSample, "observed", Some(800)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut bytes = wire.clone();
        let evicted = u64::from(cause == GapCause::Evicted);
        bytes[word(gap, 0)].copy_from_slice(&(cause as u64).to_le_bytes());
        bytes[word(gap, 4)].copy_from_slice(&(tag as u64).to_le_bytes());
        bytes[word(footer, 0)].copy_from_slice(&(1 - evicted).to_le_bytes());
        bytes[word(footer, 2)].copy_from_slice(&evicted.to_le_bytes());
        let path = profile(&dir, &format!("{i}.hprof"), Some(bytes));
        let report = query(&path, Query::Stages, 10).unwrap();
        assert_eq!(report.result["linked_waits"]["rows"][0][1], status);
        assert_eq!(
            rows(&path, "SELECT duration_ns FROM stage_interval"),
            json!([[elapsed]])
        );
        assert_eq!(
            rows(
                &path,
                "SELECT sequence,tid,retained,evicted,lost,unlocated FROM worker_coverage ORDER BY sequence"
            ),
            json!([[0, 12, 0, evicted, 1 - evicted, 0], [1, 12, 2, 0, 0, 0]])
        );
        assert_eq!(report.quality["retained_first_ns"], 10);
        assert_eq!(report.quality["retained_last_ns"], 810);
        assert_eq!(report.quality["runtime_events_attempted"], 3);
    }
    let mut absent = wire.clone();
    absent[word(footer, 0)].fill(0);
    absent[word(footer, 3)].fill(0);
    absent.drain(gap..footer);
    let path = profile(&dir, "absent.hprof", Some(absent));
    assert_eq!(
        query(&path, Query::Stages, 10).unwrap().result["linked_waits"]["rows"][0][1],
        "observed"
    );
    assert_eq!(
        rows(&path, "SELECT duration_ns FROM stage_interval"),
        json!([[800]])
    );
    for (where_, message) in [
        (word(footer, 3), "inconsistent runtime writer accounting"),
        (word(footer, 0), "inconsistent runtime writer accounting"),
    ] {
        let mut bad = wire.clone();
        bad[where_].fill(0);
        std::fs::write(&raw, bad).unwrap();
        assert_eq!(Observation::read(&raw).err().unwrap().to_string(), message);
    }
    let mut missing = wire.clone();
    missing.drain(footer..footer + HEADER_BYTES + 5 * 8);
    std::fs::write(&raw, missing).unwrap();
    assert_eq!(
        Observation::read(&raw).err().unwrap().to_string(),
        "inconsistent rolling snapshot coverage"
    );
    wire.pop();
    std::fs::write(&raw, wire).unwrap();
    assert_eq!(
        Observation::read(&raw).err().unwrap().to_string(),
        "interrupted rolling snapshot"
    );
    std::fs::write(&raw, b"HIRSOBS4").unwrap();
    assert_eq!(
        Observation::read(&raw).err().unwrap().to_string(),
        "unsupported runtime observation header, expected HIRSOBS5"
    );
}

use hirsel_rt_kernel::prof::testing::harness::{Rolling, Worker};

fn burst(h: &Worker) {
    for i in 0..10_000 {
        h.append(Kind::Counter, &[2, 2, 1, i]);
    }
}

#[test]
fn history_depth_scales_and_churn_reconciles_every_attempt() {
    assert!(Rolling::new((1 << 20) - 1, None).is_err());
    assert!(Rolling::new(1 << 20, Some(0)).is_err());
    let depth = |budget| {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rolling::new(budget, None).unwrap();
        let h = r.register(1);
        hirsel_guard::section(true);
        h.append(Kind::Mark, &[0; 8]);
        burst(&h);
        for _ in 0..100 {
            let other = r.register(1);
            other.append(Kind::Link, &[1, 10, 4, 11]);
        }
        r.snapshot(&mut std::io::sink()).unwrap();
        hirsel_guard::section(false);
        let mut bytes = Vec::new();
        r.snapshot(&mut bytes).unwrap();
        let path = profile(&dir, "churn.hprof", Some(bytes));
        let q = Profile::open(&path).unwrap().quality().unwrap();
        assert_eq!(q["runtime_events_attempted"], 10101);
        assert_eq!(q["runtime_events_omitted"], 1);
        assert_eq!(q["runtime_workers_active"], 1);
        assert_eq!(q["runtime_workers_retired"], 100);
        assert!(q["runtime_workers_pooled"].as_u64().unwrap() > 0);
        assert!(q["recorder_charged_bytes"].as_u64().unwrap() <= budget as u64);
        assert_eq!(
            rows(
                &path,
                "SELECT sum(attempted),sum(retained+evicted+lost),sum(unlocated) FROM worker_coverage"
            ),
            json!([[10101, 10101, 0]])
        );
        let retained = rows(
            &path,
            "SELECT retained FROM worker_coverage WHERE sequence=0",
        )[0][0]
            .as_u64()
            .unwrap();
        eprintln!(
            "budget {budget} bytes, charged {} bytes, retained {retained} of 10000 counters",
            q["recorder_charged_bytes"]
        );
        retained
    };
    assert!(depth(16 << 20) > 2 * depth(1 << 20));
}

#[test]
fn producer_progress_survives_reader_pressure_and_slow_output() {
    use std::{io::Write, thread};
    let mut r = Rolling::new(1 << 20, None).unwrap();
    let mut h = r.register(7);
    h = r.holding_first_slot(|| {
        thread::spawn(move || {
            burst(&h);
            h
        })
        .join()
        .unwrap()
    });
    burst(&h);
    struct Slow(Option<Worker>, Vec<u8>);
    impl Write for Slow {
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            let worker = self.0.take().unwrap();
            self.0 = Some(
                thread::spawn(move || {
                    burst(&worker);
                    worker
                })
                .join()
                .unwrap(),
            );
            self.1.extend_from_slice(b);
            Ok(b.len())
        }
    }
    let mut sink = Slow(Some(h), Vec::new());
    r.snapshot(&mut sink).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let first = profile(&dir, "before.hprof", Some(sink.1));
    let mut bytes = Vec::new();
    r.snapshot(&mut bytes).unwrap();
    let last = profile(&dir, "after.hprof", Some(bytes));
    let gap = "SELECT cause,category,count,first_ns,last_ns FROM runtime_gap WHERE cause='lost'";
    assert_eq!(rows(&first, gap), rows(&last, gap));
    assert_eq!(rows(&first, gap)[0][2], 10000);
    for (path, attempts) in [(&first, 20000), (&last, 30000)] {
        let q = Profile::open(path).unwrap().quality().unwrap();
        assert_eq!(q["runtime_events_attempted"], attempts);
        assert_eq!(q["runtime_events_lost"], 10000);
        assert_eq!(
            rows(
                path,
                "SELECT min(value),max(value),count(*)=count(DISTINCT value) FROM runtime_counter"
            )[0][2],
            1
        );
    }
}

#[test]
fn unrelated_tracking_preserves_an_open_request_and_completion_cancels() {
    use hirsel_observation_format::{Edge, Entity, Stage};
    use std::{
        sync::{Arc, Barrier},
        thread,
    };
    let r = Arc::new(Rolling::new(1 << 20, Some(800)).unwrap());
    let marker = |id, edge| {
        [
            Stage::Request as u64,
            edge as u64,
            Entity::Request as u64,
            id,
            1,
            0,
            0,
        ]
    };
    r.track(10, &marker(41, Edge::Begin));
    let barrier = Arc::new(Barrier::new(2));
    let workers = [42, 43].map(|id| {
        let other = r.clone();
        let gate = barrier.clone();
        thread::spawn(move || {
            gate.wait();
            for i in 0..10000 {
                other.track(20 + i, &marker(id, Edge::Begin));
                other.track(21 + i, &marker(id, Edge::End));
            }
        })
    });
    for worker in workers {
        worker.join().unwrap();
    }
    assert!(r.due(809).is_none());
    assert_eq!(r.due(810), Some((41, 10)));
    assert!(r.due(u64::MAX).is_none());
    r.track(11, &marker(41, Edge::Begin));
    r.track(810, &marker(41, Edge::End));
    assert!(r.due(811).is_none());
}

#[test]
fn wrapped_begin_keeps_trigger_evidence_and_no_fictitious_interval() {
    use hirsel_observation_format::{Edge, Entity, Stage};
    let dir = tempfile::tempdir().unwrap();
    let mut r = Rolling::new(1 << 20, Some(1)).unwrap();
    let h = r.register(11);
    h.append(
        Kind::Mark,
        &[
            Stage::Request as u64,
            Edge::Begin as u64,
            Entity::Request as u64,
            41,
            1,
            0,
            0,
        ],
    );
    burst(&h);
    let mut bytes = Vec::new();
    r.threshold_snapshot(&mut bytes).unwrap();
    let path = profile(&dir, "wrapped.hprof", Some(bytes));
    let q = Profile::open(&path).unwrap().quality().unwrap();
    assert_eq!(q["snapshot_trigger"], "threshold");
    assert_eq!(q["trigger_request"], 41);
    assert_eq!(
        rows(
            &path,
            "SELECT first_ns FROM runtime_gap WHERE category='mark' AND cause='evicted'"
        ),
        json!([[q["trigger_begin_ns"]]])
    );
    assert_eq!(rows(&path, "SELECT * FROM stage_interval"), json!([]));
}

#[test]
fn task_transition_eviction_crosses_workers_but_counter_eviction_does_not() {
    let dir = tempfile::tempdir().unwrap();
    for (name, transition) in [("tasks", true), ("counter", false)] {
        let mut r = Rolling::new(1 << 20, None).unwrap();
        let waiting = r.register(11);
        let busy = r.register(12);
        waiting.append(Kind::State, &[1, 1, 2, 4, 0]);
        if transition {
            busy.append(Kind::State, &[1, 1, 0, 0, 0]);
        }
        burst(&busy);
        waiting.append(Kind::Wake, &[1, 1, 2, 0, 0, 0]);
        waiting.append(Kind::State, &[1, 1, 0, 0, 0]);
        let mut bytes = Vec::new();
        r.snapshot(&mut bytes).unwrap();
        let path = profile(&dir, name, Some(bytes));
        assert_eq!(
            rows(
                &path,
                "SELECT boundary,end_ns IS NULL FROM task_wait_episode"
            ),
            if transition {
                json!([["evicted", 1]])
            } else {
                json!([["timer", 0]])
            }
        );
    }
}

#[test]
fn empty_census_and_interrupted_sink_keep_coverage_separate() {
    use std::io::{self, Write};
    struct Partial(bool);
    impl Write for Partial {
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            if std::mem::take(&mut self.0) {
                Ok(8)
            } else {
                Err(io::Error::other("sink full"))
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let mut r = Rolling::new(1 << 20, None).unwrap();
    let _idle = r.register(4);
    let mut bytes = Vec::new();
    r.snapshot(&mut bytes).unwrap();
    let path = profile(&dir, "empty.hprof", Some(bytes));
    let q = Profile::open(&path).unwrap().quality().unwrap();
    assert_eq!(q["runtime_trace_complete"], 1);
    assert_eq!(q["runtime_workers_observed"], 1);
    assert_eq!(q["runtime_workers_retired"], 0);
    assert_eq!(q["runtime_events_retained"], 0);
    assert_eq!(q["retained_first_ns"], json!(null));
    assert_eq!(q["retained_last_ns"], json!(null));
    let active = r.register(5);
    burst(&active);
    assert_eq!(
        r.snapshot(&mut Partial(true)).unwrap_err().to_string(),
        "sink full"
    );
    burst(&active);
    let mut bytes = Vec::new();
    r.snapshot(&mut bytes).unwrap();
    let path = profile(&dir, "recovered.hprof", Some(bytes));
    let q = Profile::open(&path).unwrap().quality().unwrap();
    assert_eq!(q["runtime_events_attempted"], 20_000);
    assert_eq!(q["runtime_workers_observed"], 2);
    assert_eq!(
        rows(
            &path,
            "SELECT tid,retained_first_ns IS NULL FROM worker_coverage ORDER BY sequence"
        ),
        json!([[4, 1], [5, 0]])
    );
}

fn transfers(path: &Path, count: u64) {
    use hirsel_observation_format::{Edge, Entity, Stage};
    use std::io::{BufWriter, Write};
    let mut out = BufWriter::new(File::create(path).unwrap());
    out.write_all(&MAGIC).unwrap();
    let mut record = |ts: u64, kind: Kind, words: &[u64]| {
        let end = kind == Kind::End;
        out.write_all(&ts.to_le_bytes()).unwrap();
        out.write_all(&(if end { 0u32 } else { 1 }).to_le_bytes())
            .unwrap();
        out.write_all(&(kind as u16).to_le_bytes()).unwrap();
        out.write_all(&(words.len() as u16).to_le_bytes()).unwrap();
        out.write_all(&0u32.to_le_bytes()).unwrap();
        out.write_all(&(if end { u64::MAX } else { 0 }).to_le_bytes())
            .unwrap();
        for word in words {
            out.write_all(&word.to_le_bytes()).unwrap();
        }
    };
    for i in 1..=count {
        let t = i * 16;
        let r = Entity::Request as u64;
        let b = Entity::Batch as u64;
        let s = Entity::Sync as u64;
        record(t, Kind::Task, &[1, i, 0, 0]);
        record(t, Kind::Link, &[r, i, b, i]);
        record(t + 1, Kind::Link, &[b, i, s, i]);
        for (stage, kind, start, stop) in [
            (Stage::Request, r, 0, 12),
            (Stage::HeadQueue, r, 0, 3),
            (Stage::HeadRun, r, 3, 5),
            (Stage::LogSync, s, 5, 9),
            (Stage::DurableRelease, s, 10, 12),
        ] {
            for (at, edge) in [(start, Edge::Begin), (stop, Edge::End)] {
                record(
                    t + at,
                    Kind::Mark,
                    &[stage as u64, edge as u64, kind, i, 1, 64, 1],
                );
            }
        }
        record(t + 13, Kind::State, &[1, i, 4, 0, 0]);
    }
    record(count * 16 + 14, Kind::Loss, &[0, 0, 0, 14 * count, 1]);
    record(count * 16 + 15, Kind::End, &[1, 1, 0]);
    out.flush().unwrap();
}

#[test]
fn completed_requests_do_not_accumulate_in_the_import_heap() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("input");
    let count = 8192;
    transfers(&raw, count);
    let stream = Observation::read_with_budget(&raw, 256 * 1024, 8).unwrap();
    let target = ProfileWriter::create(&dir.path().join("profile")).unwrap();
    let db = target.connection();
    let peak = crate::allocations::peak(|| stream.store(db).unwrap());
    let result: (u64, u64) = db
        .query_row(
            "SELECT count(DISTINCT request_id),sum(duration_ns) FROM request_stage_span",
            [],
            |row| Ok((row.get::<_, Unsigned>(0)?.0, row.get::<_, Unsigned>(1)?.0)),
        )
        .unwrap();
    assert_eq!(result, (count, count * 12));
    assert!(peak < 1 << 20, "import retained {peak} bytes");
}

#[test]
fn sorted_spills_preserve_closed_intervals_links_and_spans() {
    use rusqlite::types::ValueRef;
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("input");
    // Hash ordered column values, including row IDs and null boundaries.
    for (count, expected) in [
        (
            8192,
            "d264ec9dc6ebf8cd9d3e6e3e6a41dc77591e3db4c635be2720f6fbda305ea61d",
        ),
        (
            32768,
            "3135ccc2bcfb183b15c33309d127c7b81df71f9527ef8cb60c30defff7910706",
        ),
    ] {
        transfers(&raw, count);
        let path = dir.path().join(count.to_string());
        let target = ProfileWriter::create(&path).unwrap();
        Observation::read(&raw)
            .unwrap()
            .store(target.connection())
            .unwrap();
        target
            .finish(&RunMeta {
                capture_mode: crate::CaptureMode::Run,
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
                duration_ns: count * 16 + 16,
                samples_lost: 0,
            })
            .unwrap();
        let profile = Profile::open(&path).unwrap();
        let mut digest = Sha256::new();
        for table in [
            "stage_interval",
            "entity_link",
            "request_stage_span",
            "stage_busy",
            "task",
            "runtime_loss_footer",
            "runtime_gap",
            "run_meta",
        ] {
            let order = match table {
                "entity_link" => "1,2,3,4",
                "runtime_loss_footer" => "1,2",
                _ => "1",
            };
            let mut query = profile
                .connection()
                .prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))
                .unwrap();
            let columns = query.column_count();
            let mut rows = query.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                for i in 0..columns {
                    match row.get_ref(i).unwrap() {
                        ValueRef::Null => digest.update(b"-"),
                        ValueRef::Integer(n) => digest.update(n.to_string()),
                        ValueRef::Text(s) => digest.update(s),
                        other => panic!("unexpected field: {other:?}"),
                    }
                    digest.update([0]);
                }
            }
        }
        assert_eq!(hirsel_core_ids::hex::encode(&digest.finalize()), expected);
    }
}

#[test]
fn finite_workers_survive_stalled_drain_and_report_exhaustion() {
    use hirsel_observation_format::{Edge, Entity, RECORD_BYTES, Stage};
    let dir = tempfile::tempdir().unwrap();
    let mut s = Stream::new(RECORD_BYTES);
    // Two writers continue making progress while the sink misses several passes.
    let mut expected = 0;
    for (round, count) in [609, 7301, 4060, 295].into_iter().enumerate() {
        let tid = [2, 1, 2, 2][round];
        for i in 0..count {
            let id = (round as u64 + 1) * 10000 + i;
            let at = id * 4;
            for (offset, edge) in [(0, Edge::Begin), (2, Edge::End)] {
                s.record(
                    tid,
                    at + offset,
                    Kind::Mark,
                    &[
                        Stage::Request as u64,
                        edge as u64,
                        Entity::Request as u64,
                        id,
                        1,
                        0,
                        0,
                    ],
                );
            }
            s.record(tid, at + 3, Kind::State, &[1, id, 4, 0, 0]);
            expected += 1;
        }
        if round != 1 {
            s.drain();
        }
    }
    let path = profile(&dir, "burst.hprof", Some(s.finish()));
    let q = Profile::open(&path).unwrap().quality().unwrap();
    assert_eq!(q["runtime_events_lost"], 0);
    assert_eq!(q["runtime_events_attempted"], 3 * expected);
    assert_eq!(q["runtime_events_retained"], 3 * expected);
    assert_eq!(
        rows(
            &path,
            "SELECT count(*),sum(duration_ns) FROM stage_interval WHERE boundary IS NULL"
        ),
        json!([[expected, 2 * expected]])
    );
    assert_eq!(
        rows(&path, "SELECT count(*) FROM runtime_gap"),
        json!([[0]])
    );

    let mut stalled = Stream::new(RECORD_BYTES);
    for id in 1..=50000 {
        stalled.record(1, id, Kind::Mark, &[1, 0, 1, id, 1, 0, 0]);
    }
    let path = profile(&dir, "exhausted.hprof", Some(stalled.finish()));
    let q = Profile::open(&path).unwrap().quality().unwrap();
    let lost = q["runtime_events_lost"].as_u64().unwrap();
    assert!(lost > 0);
    assert_eq!(q["verdict"], "degraded");
    assert_eq!(q["runtime_joins_lost"], lost);
    assert_eq!(q["runtime_events_retained"].as_u64().unwrap() + lost, 50000);
    assert_eq!(
        rows(
            &path,
            "SELECT cause,category,sum(count),min(first_ns),max(last_ns) FROM runtime_gap GROUP BY cause,category"
        ),
        json!([["lost", "mark", lost, 50001 - lost, 50000]])
    );
}

#[test]
fn blocked_file_preserves_worker_order_and_sent_joins_until_real_overflow() {
    use hirsel_observation_format::{HEADER_BYTES, MAGIC, RECORD_BYTES};
    fn emit(stream: &mut Stream, tid: u32, n: &mut u64) {
        let i = *n;
        let id = u64::from(tid) * 1000000 + i / 9;
        let (kind, words): (_, &[u64]) = match i % 9 {
            0 => (Kind::Mark, &[1, 1, 1, id, 1, 0, 0]),
            1 => (Kind::State, &[1, id, 4, 0, 0]),
            2 => (Kind::Mark, &[1, 2, 1, id, 1, 0, 0]),
            3 => (Kind::Link, &[1, id, 8, id]),
            4 => (Kind::Mark, &[16, 1, 8, id, 1, 0, 0]),
            5 => (Kind::Wake, &[1, id, 2, 0, 0, id]),
            6 => (Kind::UnitState, &[id, 5, 0, 0]),
            7 => (Kind::Counter, &[1, 1, id, 1]),
            _ => (Kind::Mark, &[16, 2, 8, id, 1, 8, 1]),
        };
        stream.record(tid, i + 1, kind, words);
        *n += 1;
    }
    let mut stream = Stream::new(RECORD_BYTES);
    let mut expected = [0u64; 5];
    // Hold the file for each wave. A worker stops issuing in the middle
    // of the wave while its peers continue to publish.
    for counts in [
        [30277, 16002, 0, 0, 0],
        [0, 0, 780, 0, 0],
        [45630, 20096, 39162, 0, 29479],
        [32558, 12668, 38367, 17457, 14105],
        [0, 0, 0, 6928, 0],
    ] {
        stream.block_file(true);
        for tick in 0..64 {
            for (worker, &count) in counts.iter().enumerate() {
                if worker == 0 && (10..42).contains(&tick) {
                    continue;
                }
                let steps = if worker == 0 { 32 } else { 64 };
                let step = if worker == 0 && tick >= 42 {
                    tick - 32
                } else {
                    tick
                };
                let tid = worker as u32 + 1;
                for _ in count * step / steps..count * (step + 1) / steps {
                    emit(&mut stream, tid, &mut expected[worker]);
                }
            }
            stream.drain();
        }
        stream.block_file(false);
        stream.drain();
    }
    assert_eq!(expected.iter().sum::<u64>(), 303509);
    // Finish the final partial requests so every begin has a unique Sent.
    for (worker, n) in expected.iter_mut().enumerate() {
        let tid = worker as u32 + 1;
        while *n % 9 != 0 {
            emit(&mut stream, tid, n);
        }
    }
    let mut seen = [0u64; 5];
    let bytes = stream.finish();
    let mut wire = &bytes[MAGIC.len()..];
    while !wire.is_empty() {
        let kind = Kind::from_wire(u16::from_le_bytes(wire[12..14].try_into().unwrap())).unwrap();
        let words = u16::from_le_bytes(wire[14..16].try_into().unwrap()) as usize;
        assert_ne!(kind, Kind::Gap);
        if !matches!(kind, Kind::End | Kind::Loss) {
            let tid = u32::from_le_bytes(wire[8..12].try_into().unwrap()) as usize;
            seen[tid - 1] += 1;
            assert_eq!(
                u64::from_le_bytes(wire[..8].try_into().unwrap()),
                seen[tid - 1]
            );
        }
        wire = &wire[HEADER_BYTES + words * 8..];
    }
    assert_eq!(seen, expected);
    let dir = tempfile::tempdir().unwrap();
    let path = profile(&dir, "pending.hprof", Some(bytes));
    let q = Profile::open(&path).unwrap().quality().unwrap();
    assert_eq!(q["runtime_events_retained"], expected.iter().sum::<u64>());
    assert_eq!(q["runtime_events_lost"], 0);
    let sent = crate::post_release(&path, None, 10).unwrap();
    let complete = expected.iter().map(|n| n / 9).sum::<u64>();
    assert_eq!(sent.observed_sent, complete);
    assert_eq!(sent.unknown_requests, 0);
    assert_eq!(sent.totals_ns.head_to_sent_ns, 8 * complete);

    // Also stop the collector. No amount of file buffering frees a slot.
    let mut stalled = Stream::new(RECORD_BYTES);
    stalled.record(1, 1, Kind::Mark, &[1, 1, 1, 1, 1, 0, 0]);
    stalled.record(1, 2, Kind::Mark, &[1, 2, 1, 1, 1, 0, 0]);
    stalled.record(1, 3, Kind::Link, &[1, 1, 8, 1]);
    stalled.block_file(true);
    for i in 1..=50000 {
        stalled.record(2, 3 + i, Kind::Mark, &[7, 0, 1, i + 1, 1, 0, 0]);
    }
    stalled.drain();
    stalled.block_file(false);
    stalled.record(1, 50004, Kind::Mark, &[16, 1, 8, 1, 1, 0, 0]);
    stalled.record(1, 50005, Kind::Mark, &[16, 2, 8, 1, 1, 8, 1]);
    let path = profile(&dir, "overflow.hprof", Some(stalled.finish()));
    let retained = 34 * (RECORD_BYTES / (HEADER_BYTES + 7 * 8));
    assert_eq!(
        rows(
            &path,
            "SELECT retained,lost,lost_joins FROM worker_coverage WHERE tid=2"
        ),
        json!([[retained, 50000 - retained, 50000 - retained]])
    );
    let refused = crate::post_release(&path, None, 1).unwrap();
    assert_eq!(refused.observed_sent, 0);
    assert_eq!(refused.requests[0].status, "post_release_mark_gap");
}

#[test]
fn file_drain_recycles_its_last_block_and_propagates_write_failure() {
    use hirsel_rt_kernel::prof::testing::drain_file;
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("drained.observations");
    drain_file(std::fs::File::create(&raw).unwrap(), 26500).unwrap();
    let path = profile(&dir, "drained.hprof", Some(std::fs::read(&raw).unwrap()));
    assert_eq!(
        rows(&path, "SELECT attempted,retained,lost FROM worker_coverage"),
        json!([[26500, 26500, 0]])
    );
    assert!(drain_file(std::fs::File::open(&raw).unwrap(), 26500).is_err());
}
