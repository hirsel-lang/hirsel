use super::*;
use crate::profile::{Profile, ProfileWriter, RunMeta};
use hirsel_observation_format::{
    Edge, Entity, GapCause, Kind, MarkReason, PAYLOAD_BYTES, RECORD_BYTES, Stage,
};
use hirsel_rt_kernel::prof::testing::Stream;

#[test]
fn record_limit_round_trips_and_refuses_overflow() {
    let dir = tempfile::tempdir().unwrap();
    let exact_payload = vec![0x5a; PAYLOAD_BYTES];
    let exact_path = dir.path().join("exact.observations");
    std::fs::write(
        &exact_path,
        hirsel_rt_kernel::prof::testing::mapping_stream(RECORD_BYTES * 2, &[&exact_payload]),
    )
    .unwrap();
    let exact = Observation::read(&exact_path).unwrap();
    assert!(exact.complete);
    let exact_records = exact.collect_records().unwrap();
    assert_eq!(exact_records.len(), 1);
    match &exact_records[0].kind {
        RecordKind::Mapping(bytes) => assert_eq!(bytes, &exact_payload),
        _ => panic!("the exact record is its mapping payload"),
    }

    let wrapped_path = dir.path().join("wrapped.observations");
    let payloads: Vec<_> = (0..5).map(|i| vec![i; PAYLOAD_BYTES]).collect();
    std::fs::write(
        &wrapped_path,
        hirsel_rt_kernel::prof::testing::mapping_stream(
            RECORD_BYTES,
            &payloads.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        ),
    )
    .unwrap();
    let wrapped = Observation::read(&wrapped_path).unwrap();
    assert!(wrapped.complete);
    let records = wrapped.collect_records().unwrap();
    assert_eq!(records.len(), payloads.len());
    for (record, expected) in records.iter().zip(payloads) {
        assert!(matches!(&record.kind, RecordKind::Mapping(bytes) if *bytes == expected));
    }

    let over_payload = vec![0x5a; PAYLOAD_BYTES + 1];
    let over_path = dir.path().join("over.observations");
    std::fs::write(
        &over_path,
        hirsel_rt_kernel::prof::testing::mapping_stream(RECORD_BYTES * 2, &[&over_payload]),
    )
    .unwrap();
    let over = Observation::read(&over_path).unwrap();
    assert!(over.complete);
    let over_records = over.collect_records().unwrap();
    assert_eq!(over_records.len(), 1);
    assert!(matches!(
        over_records[0].kind,
        RecordKind::Join(crate::joins::JoinRecord::Gap {
            cause: GapCause::Omitted,
            count: 1,
            ..
        })
    ));
}

#[test]
fn spilled_chunked_assembly_matches_single_run_and_bounds_buffer() {
    let mut stream = Stream::new(64 * 1024);
    for worker in 1u32..=4 {
        let task = u64::from(worker);
        stream.record(worker, 10, Kind::Task, &[1, task, 0, 0]);
    }
    for round in (0u64..80).rev() {
        let ts = 100 + round * 10;
        let worker = (round % 4) as u32 + 1;
        let task = u64::from(worker);
        stream.record(worker, ts, Kind::State, &[1, task, 2, 1, round + 1]);
        stream.record(worker, ts + 3, Kind::Wake, &[1, task, 2, 0, 0, round + 1]);
        stream.record(worker, ts + 4, Kind::State, &[1, task, 0, 0, 0]);
        stream.record(
            worker,
            ts + 5,
            Kind::DispatchBegin,
            &[1, task, u64::from(worker)],
        );
        stream.record(
            worker,
            ts + 8,
            Kind::DispatchEnd,
            &[1, task, u64::from(worker)],
        );
        stream.record(
            worker,
            ts,
            Kind::Mark,
            &[
                Stage::LogSync as u64,
                Edge::Begin as u64,
                Entity::Sync as u64,
                round + 1,
                0,
                0,
                MarkReason::None as u64,
            ],
        );
        stream.record(
            worker,
            ts + 7,
            Kind::Mark,
            &[
                Stage::LogSync as u64,
                Edge::End as u64,
                Entity::Sync as u64,
                round + 1,
                1,
                64,
                MarkReason::Commit as u64,
            ],
        );
    }
    for tie_id in 1u64..=12 {
        stream.record(
            1,
            5_000,
            Kind::Counter,
            &[10, Entity::Sync as u64, tie_id, tie_id],
        );
    }
    for worker in 1u32..=4 {
        let task = u64::from(worker);
        stream.record(worker, 6_000, Kind::State, &[1, task, 4, 0, 0]);
    }

    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("multi.observations");
    std::fs::write(&raw, stream.finish()).unwrap();

    let single = Observation::read_with_budget(&raw, 16 * 1024 * 1024, 64).unwrap();
    let (single_spills, single_peak) = single.spill_stats();
    assert_eq!(single_spills, 0);
    assert!(single_peak > 4 * 1024);

    let budget = 2 * 1024;
    let spilled = Observation::read_with_budget(&raw, budget, 4).unwrap();
    let (spilled_runs, spilled_peak) = spilled.spill_stats();
    assert!(
        spilled_runs >= 8,
        "expected multi-run spilling and compaction, got {spilled_runs} runs"
    );
    assert!(
        spilled_peak <= budget,
        "peak run buffer {spilled_peak} exceeded budget {budget}"
    );

    let assemble = |name: &str, obs: &Observation| {
        let path = dir.path().join(name);
        let writer = ProfileWriter::create(&path).unwrap();
        obs.store(writer.connection()).unwrap();
        writer
            .finish(&RunMeta {
                capture_mode: crate::CaptureMode::Run,
                target: "x86_64-unknown-linux-gnu",
                cmdline: "[\"fixture\"]",
                build_id: "",
                image_digest: "",
                symbol_tier: "offsets_only",
                clock: "CLOCK_MONOTONIC",
                primary_event: "cycles",
                primary_unit: "cycles",
                freq_hz: 997,
                fallback_reason: "",
                start_ns: 0,
                duration_ns: 6_000,
                samples_lost: 0,
            })
            .unwrap();
        path
    };

    let single_path = assemble("single.hprof", &single);
    let spilled_path = assemble("spilled.hprof", &spilled);

    let single_db = Profile::open(&single_path).unwrap();
    let spilled_db = Profile::open(&spilled_path).unwrap();
    let dump = |db: &Connection, sql: &str| -> Vec<String> {
        let mut stmt = db.prepare(sql).unwrap();
        let cols = stmt.column_count();
        stmt.query_map([], |row| {
            (0..cols)
                .map(|i| Ok(format!("{:?}", row.get_ref(i)?)))
                .collect::<rusqlite::Result<Vec<_>>>()
                .map(|cells| cells.join("|"))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    };

    for sql in [
        "SELECT key, value FROM run_meta ORDER BY key",
        "SELECT id, unit_id, runtime_id, start_ns, end_ns FROM task ORDER BY id",
        "SELECT id, task_id, tid, worker_id, state, wait_reason, object_id, start_ns, end_ns FROM task_slice ORDER BY id",
        "SELECT id, src_kind, src_id, dst_task_id, object_id, ts_ns FROM causal_edge ORDER BY id",
        "SELECT id, stage, entity_kind, entity_id, start_ns, end_ns, duration_ns, boundary FROM stage_interval ORDER BY id",
        "SELECT id, tid, ts_ns, counter, entity_kind, entity_id, value FROM runtime_counter ORDER BY id",
        "SELECT stage, busy_ns, intervals, items, bytes FROM stage_busy ORDER BY stage",
    ] {
        assert_eq!(
            dump(single_db.connection(), sql),
            dump(spilled_db.connection(), sql),
            "parity mismatch for {sql}"
        );
    }

    let tie_order = dump(
        spilled_db.connection(),
        "SELECT entity_id FROM runtime_counter ORDER BY id",
    );
    let expected_ties: Vec<String> = (1..=12).map(|id| format!("Integer({id})")).collect();
    assert_eq!(tie_order, expected_ties);
}

#[test]
fn bounded_streaming_assembly_handles_large_out_of_order_stream_within_budget() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("large.observations");
    let hprof = dir.path().join("large.hprof");

    let workers = 8u32;
    let rounds = 10_000u64;
    let mut stream = Stream::new(64 * 1024);
    for worker in 1..=workers {
        stream.record(worker, 10, Kind::Task, &[1, u64::from(worker), 0, 0]);
    }
    for round in (0..rounds).rev() {
        if round % 200 == 0 {
            stream.drain();
        }
        let ts = 100 + round * 10;
        let worker = (round % u64::from(workers)) as u32 + 1;
        let task = u64::from(worker);
        stream.record(worker, ts, Kind::State, &[1, task, 2, 1, round + 1]);
        stream.record(worker, ts + 2, Kind::Wake, &[1, task, 2, 0, 0, round + 1]);
        stream.record(worker, ts + 3, Kind::State, &[1, task, 0, 0, 0]);
        stream.record(
            worker,
            ts + 4,
            Kind::DispatchBegin,
            &[1, task, u64::from(worker)],
        );
        stream.record(
            worker,
            ts + 8,
            Kind::DispatchEnd,
            &[1, task, u64::from(worker)],
        );
    }
    for worker in 1..=workers {
        stream.record(
            worker,
            200_000,
            Kind::State,
            &[1, u64::from(worker), 4, 0, 0],
        );
    }
    std::fs::write(&raw, stream.finish()).unwrap();

    let budget = 256 * 1024;
    let observations = Observation::read_with_budget(&raw, budget, 8).unwrap();
    let (spilled_runs, peak_buffer) = observations.spill_stats();
    assert!(
        spilled_runs >= 10,
        "expected >= 10 spilled runs, got {spilled_runs}"
    );
    assert!(
        peak_buffer <= budget,
        "peak run buffer {peak_buffer} exceeded budget {budget}"
    );

    let writer = ProfileWriter::create(&hprof).unwrap();
    observations.store(writer.connection()).unwrap();
    writer
        .finish(&RunMeta {
            capture_mode: crate::CaptureMode::Run,
            target: "x86_64-unknown-linux-gnu",
            cmdline: "[\"synthetic\"]",
            build_id: "",
            image_digest: "",
            symbol_tier: "offsets_only",
            clock: "CLOCK_MONOTONIC",
            primary_event: "cycles",
            primary_unit: "cycles",
            freq_hz: 997,
            fallback_reason: "",
            start_ns: 0,
            duration_ns: 200_000,
            samples_lost: 0,
        })
        .unwrap();

    let profile = Profile::open(&hprof).unwrap();
    let db = profile.connection();
    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 9);
    let slices: i64 = db
        .query_row("SELECT count(*) FROM task_slice", [], |row| row.get(0))
        .unwrap();
    let wakes: i64 = db
        .query_row("SELECT count(*) FROM causal_edge", [], |row| row.get(0))
        .unwrap();
    assert_eq!(slices, (rounds * 3) as i64);
    assert_eq!(wakes, rounds as i64);
    let tail = crate::query(&hprof, crate::Query::Tail, 10).unwrap();
    assert_eq!(tail.quality["verdict"], "healthy");
    assert_eq!(tail.result["completed"], workers);
}

#[test]
fn samples_take_the_task_of_the_covering_running_slice_on_their_thread() {
    // Task 7 runs on thread 1, waits, then migrates to thread 2 and is
    // dispatched there again without the dispatch ever closing. Task 8 runs
    // on thread 1 while task 7 runs on thread 2.
    let mut stream = Stream::new(64 * 1024);
    stream.record(1, 10, Kind::Task, &[1, 7, 0, 0]);
    stream.record(1, 10, Kind::Task, &[1, 8, 0, 0]);
    stream.record(1, 100, Kind::DispatchBegin, &[1, 7, 1]);
    stream.record(1, 200, Kind::DispatchEnd, &[1, 7, 1]);
    stream.record(1, 200, Kind::State, &[1, 7, 2, 1, 0]);
    stream.record(2, 300, Kind::DispatchBegin, &[1, 7, 2]);
    stream.record(1, 300, Kind::DispatchBegin, &[1, 8, 1]);
    stream.record(1, 350, Kind::DispatchEnd, &[1, 8, 1]);
    stream.record(2, 400, Kind::DispatchEnd, &[1, 7, 2]);
    stream.record(2, 500, Kind::DispatchBegin, &[1, 7, 2]);

    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("migrate.observations");
    std::fs::write(&raw, stream.finish()).unwrap();
    let writer = ProfileWriter::create(&dir.path().join("migrate.hprof")).unwrap();
    let db = writer.connection();
    db.execute_batch(
        "INSERT INTO thread VALUES (1,1,1,'w1',0,NULL), (2,1,2,'w2',0,NULL);
         INSERT INTO function VALUES (1,NULL,'f','f','hirsel');
         INSERT INTO frame VALUES (1,NULL,NULL,1,NULL,NULL,NULL,0);
         INSERT INTO callsite VALUES (1,NULL,1,0);",
    )
    .unwrap();
    let samples = [
        (100, 1, Some(7)),
        (150, 1, Some(7)),
        (250, 1, None),
        (320, 1, Some(8)),
        (320, 2, Some(7)),
        (400, 2, None),
        (550, 2, None),
    ];
    for (ts, thread, _) in samples {
        db.execute(
            "INSERT INTO cpu_sample(ts_ns,thread_id,callsite_id,raw_pc_hex,event,period,stack_root,unwind_status)
             VALUES (?1,?2,1,'0x1','cycles',1,'fiber','fiber_root')",
            (ts, thread),
        )
        .unwrap();
    }
    Observation::read(&raw).unwrap().store(db).unwrap();

    let found = db
        .prepare(
            "SELECT s.ts_ns, s.thread_id, k.runtime_id FROM cpu_sample s
             LEFT JOIN task k ON k.id = s.task_id ORDER BY s.id",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<Vec<(i64, i64, Option<i64>)>>>()
        .unwrap();
    assert_eq!(found, samples);
    // Two recorded dispatches cover one sample. Neither can claim it.
    db.execute_batch(
        "INSERT INTO task_slice(task_id,tid,state,start_ns,end_ns)
         SELECT id,1,'running',140,170 FROM task WHERE runtime_id=8;
         UPDATE cpu_sample SET task_id=NULL WHERE ts_ns=150;",
    )
    .unwrap();
    attribute_host_samples(db).unwrap();
    assert!(
        db.query_row(
            "SELECT task_id IS NULL FROM cpu_sample WHERE ts_ns=150",
            [],
            |r| r.get::<_, bool>(0)
        )
        .unwrap()
    );
}
