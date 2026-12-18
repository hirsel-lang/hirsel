/// Two chunks of two marks each: with the drain idle, the fifth and sixth
/// marks are dropped. The ledger stores that gap with its times before the
/// next stored record. After one drain the tenth mark is dropped again and
/// the writer retires before it can store that gap. The drain writes it.
/// Batch 99 spans the lost window, so its duration is unknown.
#[test]
fn ring_overflow_is_ledgered_with_its_times() {
    let mut s = Stream::new(2 * MARK_BYTES);
    for ts in 1..=10 {
        if ts == 7 {
            s.drain();
        }
        let (edge, entity) = match ts {
            1 => (Edge::Begin, (Entity::Batch, 99)),
            7 => (Edge::End, (Entity::Batch, 99)),
            _ => (Edge::Point, request(ts)),
        };
        mark(&mut s, 4, ts * 10, Stage::Serve, edge, entity);
    }
    let capture = Capture::import(s);
    assert_eq!(
        capture
            .rows("SELECT tid, cause, count, first_ns, last_ns FROM runtime_gap ORDER BY first_ns"),
        [
            format!("4|{}|2|50|60", GapCause::Lost.name()),
            "4|lost|1|100|100".to_owned()
        ],
    );
    assert_eq!(
        capture.rows(
            "SELECT group_concat(entity_id) FROM (SELECT entity_id FROM stage_interval ORDER BY id)"
        ),
        ["99,2,3,4,8,9"],
    );
    assert_eq!(
        capture.rows(
            "SELECT start_ns, end_ns, duration_ns, boundary FROM stage_interval WHERE entity_id = 99"
        ),
        ["10|70|-|gap"],
    );
    assert_eq!(
        capture.rows("SELECT source, cause, count FROM loss_ledger ORDER BY source, cause"),
        ["interval|gap|1", "writer|lost|3"],
    );
}

/// Records emitted while the worker's writer is in use, as from an
/// allocation hook inside it, are dropped and ledgered as omitted ahead of
/// the next stored record instead of aborting the worker.
#[test]
fn records_emitted_while_the_writer_is_in_use_are_ledgered() {
    use hirsel_rt_kernel::prof::{Callback, Phase, testing::while_writing};
    use hirsel_rt_kernel::prof_join::{Counter, count};
    let sync = |value| count(Counter::Syncs, (Entity::Sync, 1), value);
    let mut s = Stream::new(64 * 1024);
    s.on_this_thread(4, || {
        sync(23);
        while_writing(|| {
            sync(29);
            drop(Callback::begin(7, Phase::Wait));
            sync(31);
        });
        sync(37);
    });
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows(
            "SELECT group_concat(value) FROM (SELECT value FROM runtime_counter ORDER BY id)"
        ),
        ["23,37"],
    );
    assert_eq!(
        capture.rows("SELECT source, cause, tid, count FROM loss_ledger"),
        ["writer|omitted|4|3"],
    );
}

#[test]
fn partial_intervals_have_no_duration_and_are_ledgered() {
    let mut s = Stream::new(64 * 1024);
    mark(&mut s, 1, 10, Stage::Cut, Edge::End, (Entity::Batch, 1));
    mark(&mut s, 1, 20, Stage::Cut, Edge::Begin, (Entity::Batch, 2));
    mark(&mut s, 1, 30, Stage::Cut, Edge::Begin, (Entity::Batch, 2));
    mark(&mut s, 1, 40, Stage::Cut, Edge::End, (Entity::Batch, 2));
    mark(&mut s, 1, 50, Stage::Cut, Edge::Begin, (Entity::Batch, 3));
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT entity_id, start_ns, end_ns, duration_ns, boundary FROM stage_interval ORDER BY id"),
        ["1|-|10|-|missing_begin", "2|20|-|-|reopened", "2|30|40|10|-", "3|50|-|-|open"],
    );
    assert_eq!(
        capture.rows("SELECT busy_ns, intervals FROM stage_busy"),
        ["10|1"]
    );
    assert_eq!(
        capture.rows("SELECT cause, count FROM loss_ledger ORDER BY cause"),
        ["missing_begin|1", "open|1", "reopened|1"],
    );
}

/// An end stamped before its begin on another worker cannot form an
/// interval. A migrated interval in order keeps both workers.
#[test]
fn clock_skew_never_forms_a_negative_interval() {
    let mut s = Stream::new(64 * 1024);
    mark(
        &mut s,
        1,
        200,
        Stage::HeadRun,
        Edge::Begin,
        (Entity::Unit, 1),
    );
    mark(&mut s, 2, 150, Stage::HeadRun, Edge::End, (Entity::Unit, 1));
    interval(
        &mut s,
        (1, 2),
        (300, 320),
        Stage::HeadRun,
        (Entity::Unit, 2),
    );
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows(
            "SELECT entity_id, begin_tid, end_tid, duration_ns, boundary FROM stage_interval ORDER BY id"
        ),
        ["1|-|2|-|missing_begin", "1|1|-|-|open", "2|1|2|20|-"],
    );
    assert_eq!(capture.rows("SELECT busy_ns FROM stage_busy"), ["20"]);
}

#[test]
fn join_records_refuse_codes_outside_their_vocabulary() {
    for (kind, words, message) in [
        (
            Kind::Mark,
            vec![23, 0, 1, 1, 1, 0, 0],
            "invalid observed stage 23",
        ),
        (Kind::Link, vec![9, 1, 1, 1], "invalid observed entity 9"),
        (
            Kind::UnitState,
            vec![1, 6, 0, 0],
            "invalid observed unit state 6",
        ),
        (
            Kind::UnitTime,
            vec![1, UnitState::Idle as u64, 0, 0, 0],
            "invalid observed unit time state idle",
        ),
        (
            Kind::Gap,
            vec![4, 1, 0, 0, 1],
            "invalid observed gap cause 4",
        ),
        (
            Kind::Counter,
            vec![1, 1, 1],
            "invalid runtime observation payload for kind 27",
        ),
    ] {
        let mut s = Stream::new(64 * 1024);
        s.record(1, 1, kind, &words);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("runtime.observations");
        std::fs::write(&path, s.finish()).unwrap();
        let error = Observation::read(&path).err().map(|e| e.to_string());
        assert_eq!(error.as_deref(), Some(message));
    }
}

#[test]
fn crossed_gaps_touch_closed_edges_but_leave_points_observed() {
    let mut s = Stream::new(2 * MARK_BYTES);
    for (i, start, end) in [(1, 1, 10), (2, 8, 42), (3, 40, 50), (4, 41, 52)] {
        interval(&mut s, (1, 1), (start, end), Stage::HeadRun, request(i));
        s.drain();
    }
    mark(&mut s, 1, 20, Stage::HeadRun, Edge::Point, request(5));
    for (tid, lo, hi) in [(2, 20, 40), (3, 10, 30)] {
        for t in [1, 2, 3, 4, lo, hi] {
            mark(&mut s, tid, t, Stage::Serve, Edge::Point, request(t));
        }
    }
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT first_ns,last_ns,count FROM runtime_gap ORDER BY tid"),
        ["20|40|2", "10|30|2"]
    );
    assert_eq!(capture.rows("SELECT entity_id,duration_ns,boundary FROM stage_interval WHERE stage='head_run' ORDER BY entity_id"),
        ["1|-|gap", "2|-|gap", "3|-|gap", "4|11|-", "5|0|-"]);
    assert_eq!(
        capture.rows("SELECT busy_ns,intervals FROM stage_busy WHERE stage='head_run'"),
        ["11|2"]
    );
}
