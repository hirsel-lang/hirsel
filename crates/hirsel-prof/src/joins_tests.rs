use hirsel_observation_format::{
    Edge, Entity, GapCause, HEADER_BYTES, Kind, MarkReason, Stage, UnitCause, UnitState,
};
use hirsel_rt_kernel::prof::testing::Stream;
use rusqlite::types::ValueRef;

use crate::observation::Observation;
use crate::profile::ProfileWriter;

const MARK_BYTES: usize = HEADER_BYTES + 7 * 8;

struct Capture {
    _dir: tempfile::TempDir,
    profile: ProfileWriter,
}

impl Capture {
    fn import(stream: Stream) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("runtime.observations");
        std::fs::write(&path, stream.finish()).unwrap();
        let profile = ProfileWriter::create(&dir.path().join("run.hprof")).unwrap();
        Observation::read(&path)
            .unwrap()
            .store(profile.connection())
            .unwrap();
        Self { _dir: dir, profile }
    }

    fn rows(&self, sql: &str) -> Vec<String> {
        let db = self.profile.connection();
        let mut statement = db.prepare(sql).unwrap();
        let columns = statement.column_count();
        statement
            .query_map([], |row| {
                (0..columns)
                    .map(|i| {
                        Ok(match row.get_ref(i)? {
                            ValueRef::Null => "-".to_owned(),
                            ValueRef::Integer(v) => v.to_string(),
                            ValueRef::Real(v) => format!("{v}"),
                            ValueRef::Text(v) => String::from_utf8_lossy(v).into_owned(),
                            ValueRef::Blob(_) => "blob".to_owned(),
                        })
                    })
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map(|cells| cells.join("|"))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }
}

#[test]
fn c_abi_prof_join_markers_accept_valid_and_ignore_unknown_codes() {
    use hirsel_rt_kernel::prof_join::{
        Counter, hirsel_core_prof_count, hirsel_core_prof_link, hirsel_core_prof_mark,
        hirsel_core_prof_unit_state,
    };
    let mut stream = Stream::new(64 * 1024);
    stream.on_this_thread(3, || {
        let group = Entity::Group as u64;
        for edge in [Edge::Begin, Edge::End] {
            hirsel_core_prof_mark(
                Stage::Store as u64,
                edge as u64,
                group,
                41,
                2,
                96,
                MarkReason::Commit as u64,
            );
        }
        hirsel_core_prof_link(Entity::Request as u64, 17, group, 41);
        hirsel_core_prof_unit_state(29, UnitState::Blocked as u64, UnitCause::Wake as u64, 4);
        hirsel_core_prof_count(Counter::Syncs as u64, Entity::Sync as u64, 53, 7);

        hirsel_core_prof_mark(Stage::Store as u64, 999, group, 42, 0, 0, 0);
        hirsel_core_prof_link(999, 18, group, 42);
        hirsel_core_prof_unit_state(30, 999, UnitCause::Wake as u64, 0);
        hirsel_core_prof_count(999, Entity::Sync as u64, 54, 0);
    });
    let capture = Capture::import(stream);
    assert_eq!(
        capture.rows("SELECT stage, entity_kind, entity_id, width, bytes, reason, boundary FROM stage_interval"),
        ["store|group|41|2|96|commit|-"],
    );
    assert_eq!(
        capture
            .rows("SELECT member_kind, member_id, container_kind, container_id FROM entity_link"),
        ["request|17|group|41"],
    );
    assert_eq!(
        capture.rows("SELECT unit_id, tid, state, cause, pending FROM unit_state_slice"),
        ["29|3|blocked|wake|4"],
    );
    assert_eq!(
        capture.rows("SELECT counter, entity_kind, entity_id, value FROM runtime_counter"),
        ["syncs|sync|53|7"],
    );
}

fn mark(s: &mut Stream, tid: u32, ts: u64, stage: Stage, edge: Edge, (entity, id): (Entity, u64)) {
    marked(s, tid, ts, stage, edge, (entity, id), 1, MarkReason::None);
}

#[expect(clippy::too_many_arguments, reason = "one record's fields")]
fn marked(
    s: &mut Stream,
    tid: u32,
    ts: u64,
    stage: Stage,
    edge: Edge,
    (entity, id): (Entity, u64),
    width: u64,
    reason: MarkReason,
) {
    let words = [
        stage as u64,
        edge as u64,
        entity as u64,
        id,
        width,
        0,
        reason as u64,
    ];
    s.record(tid, ts, Kind::Mark, &words);
}

fn interval(
    s: &mut Stream,
    tids: (u32, u32),
    span: (u64, u64),
    stage: Stage,
    entity: (Entity, u64),
) {
    mark(s, tids.0, span.0, stage, Edge::Begin, entity);
    mark(s, tids.1, span.1, stage, Edge::End, entity);
}

fn link(s: &mut Stream, ts: u64, member: (Entity, u64), container: (Entity, u64)) {
    let words = [member.0 as u64, member.1, container.0 as u64, container.1];
    s.record(1, ts, Kind::Link, &words);
}

fn unit(
    s: &mut Stream,
    tid: u32,
    ts: u64,
    unit: u64,
    state: UnitState,
    cause: UnitCause,
    pending: u64,
) {
    s.record(
        tid,
        ts,
        Kind::UnitState,
        &[unit, state as u64, cause as u64, pending],
    );
}

fn request(id: u64) -> (Entity, u64) {
    (Entity::Request, id)
}

#[test]
fn a_unit_and_its_interval_follow_the_work_across_workers() {
    let mut s = Stream::new(64 * 1024);
    unit(&mut s, 1, 100, 7, UnitState::Running, UnitCause::None, 0);
    unit(&mut s, 1, 130, 7, UnitState::Blocked, UnitCause::Wake, 0);
    unit(&mut s, 3, 200, 7, UnitState::Runnable, UnitCause::None, 0);
    unit(&mut s, 2, 210, 7, UnitState::Running, UnitCause::None, 0);
    unit(&mut s, 2, 260, 7, UnitState::Ended, UnitCause::None, 0);
    interval(
        &mut s,
        (1, 2),
        (100, 250),
        Stage::HeadRun,
        (Entity::Unit, 7),
    );
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows(
            "SELECT state, cause, slices, ns, open_slices FROM unit_state_breakdown ORDER BY state"
        ),
        [
            "blocked|wake|1|70|0",
            "runnable|-|1|10|0",
            "running|-|2|80|0"
        ],
    );
    assert_eq!(
        capture.rows("SELECT begin_tid, end_tid, duration_ns, boundary FROM stage_interval"),
        ["1|2|150|-"],
    );
}

/// A Unit's cumulative `(ns, entries)` in one state as of `ts`.
fn unit_time(
    s: &mut Stream,
    (tid, ts): (u32, u64),
    unit: u64,
    (state, cause): (UnitState, UnitCause),
    (ns, entries): (u64, u64),
) {
    s.record(
        tid,
        ts,
        Kind::UnitTime,
        &[unit, state as u64, cause as u64, ns, entries],
    );
}

const RUNNING: (UnitState, UnitCause) = (UnitState::Running, UnitCause::None);
const RUNNABLE: (UnitState, UnitCause) = (UnitState::Runnable, UnitCause::None);

/// Totals are cumulative: the later worker's record replaces the earlier
/// one, so the 30 ns already reported on worker 1 is not counted twice.
#[test]
fn unit_time_keeps_the_latest_total_across_workers() {
    let mut s = Stream::new(64 * 1024);
    let wake = (UnitState::Blocked, UnitCause::Wake);
    unit_time(&mut s, (1, 130), 7, RUNNING, (30, 1));
    unit_time(&mut s, (1, 130), 7, wake, (0, 1));
    unit_time(&mut s, (2, 260), 7, RUNNING, (80, 2));
    unit_time(&mut s, (2, 260), 7, RUNNABLE, (10, 1));
    unit_time(&mut s, (2, 260), 7, wake, (70, 1));
    let ended = (UnitState::Ended, UnitCause::None);
    unit_time(&mut s, (2, 260), 7, ended, (0, 1));
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows(
            "SELECT state, cause, entries, ns, share, ended FROM unit_time_breakdown ORDER BY state"
        ),
        [
            "blocked|wake|1|70|0.4375|1",
            "runnable|-|1|10|0.0625|1",
            "running|-|2|80|0.5|1"
        ],
    );
    assert!(capture.rows("SELECT source FROM loss_ledger").is_empty());
}

/// Unit 3 never ends: it keeps its last reported totals, and the time after
/// its last record is unknown, so the ledger names it open from that record.
#[test]
fn a_unit_live_at_the_end_keeps_its_last_totals_and_is_ledgered_open() {
    let mut s = Stream::new(64 * 1024);
    let timer = (UnitState::Blocked, UnitCause::Timer);
    unit_time(&mut s, (1, 200), 3, RUNNING, (50, 1));
    unit_time(&mut s, (1, 200), 3, timer, (100, 1));
    unit_time(&mut s, (2, 300), 4, RUNNING, (5, 1));
    let ended = (UnitState::Ended, UnitCause::None);
    unit_time(&mut s, (2, 300), 4, ended, (0, 1));
    unit_time(&mut s, (2, 400), 3, RUNNING, (60, 2));
    unit_time(&mut s, (2, 400), 3, timer, (100, 1));
    unit_time(&mut s, (2, 400), 3, RUNNABLE, (40, 2));
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows(
            "SELECT unit_id, state, cause, entries, ns, ended FROM unit_time_breakdown ORDER BY unit_id, state"
        ),
        [
            "3|blocked|timer|1|100|0",
            "3|runnable|-|2|40|0",
            "3|running|-|2|60|0",
            "4|running|-|1|5|1"
        ],
    );
    assert_eq!(
        capture.rows("SELECT source, cause, tid, count, first_ns, last_ns FROM loss_ledger"),
        ["unit_time|open|-|1|400|400"]
    );
}

/// One sync makes 40 requests in two journal groups durable. Each request's
/// latency includes the whole sync; the stage budget counts it once.
#[test]
fn one_sync_releasing_many_requests_is_one_wait_in_the_budget() {
    let mut s = Stream::new(64 * 1024);
    for id in 1..=40 {
        interval(&mut s, (1, 1), (id, 400), Stage::Request, request(id));
        link(
            &mut s,
            id,
            request(id),
            (Entity::Group, if id <= 20 { 5 } else { 6 }),
        );
    }
    interval(&mut s, (2, 2), (50, 150), Stage::Store, (Entity::Group, 5));
    interval(&mut s, (2, 2), (60, 160), Stage::Store, (Entity::Group, 6));
    link(&mut s, 160, (Entity::Group, 5), (Entity::Sync, 9));
    link(&mut s, 160, (Entity::Group, 6), (Entity::Sync, 9));
    marked(
        &mut s,
        3,
        200,
        Stage::LogSync,
        Edge::Begin,
        (Entity::Sync, 9),
        0,
        MarkReason::None,
    );
    marked(
        &mut s,
        3,
        300,
        Stage::LogSync,
        Edge::End,
        (Entity::Sync, 9),
        40,
        MarkReason::Commit,
    );
    link(&mut s, 300, (Entity::Sync, 9), (Entity::DurablePrefix, 3));
    interval(
        &mut s,
        (3, 1),
        (300, 310),
        Stage::DurableRelease,
        (Entity::DurablePrefix, 3),
    );
    s.record(3, 300, Kind::Counter, &[10, Entity::Sync as u64, 9, 1]);
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT rank, stage, busy_ns, intervals, items, per_item_ns FROM stage_limit"),
        [
            "1|store|110|2|2|55",
            "2|log_sync|100|1|40|2.5",
            "3|durable_release|10|1|1|10",
        ],
    );
    assert_eq!(
        capture.rows(
            "SELECT stage, sum(duration_ns), count(DISTINCT request_id) FROM request_stage_span
             WHERE stage = 'log_sync'"
        ),
        ["log_sync|4000|40"],
    );
    assert_eq!(
        capture.rows(
            "SELECT stage, start_ns, end_ns FROM request_stage_span WHERE request_id = 21 ORDER BY start_ns"
        ),
        [
            "unattributed|21|60",
            "store|60|160",
            "unattributed|160|200",
            "log_sync|200|300",
            "durable_release|300|310",
            "unattributed|310|400",
        ],
    );
    // Nearest-rank p99 of 40 latencies is the slowest one, request 1.
    assert_eq!(
        capture.rows("SELECT rank, stage, ns, requests FROM tail_stage"),
        [
            "1|unattributed|189|1",
            "2|log_sync|100|1",
            "3|store|100|1",
            "4|durable_release|10|1",
        ],
    );
    assert_eq!(
        capture.rows("SELECT counter, total, per_request FROM counter_rate"),
        ["syncs|1|0.025"],
    );
}

/// The gap between the log issue and a late sync has no interval: it stays
/// unattributed rather than being charged to either neighbour.
#[test]
fn a_delayed_sync_leaves_its_wait_unattributed() {
    let mut s = Stream::new(64 * 1024);
    interval(&mut s, (1, 1), (90, 460), Stage::Request, request(1));
    link(&mut s, 90, request(1), (Entity::Group, 5));
    interval(&mut s, (2, 2), (100, 110), Stage::Seal, (Entity::Group, 5));
    interval(
        &mut s,
        (2, 2),
        (110, 120),
        Stage::LogIssue,
        (Entity::Group, 5),
    );
    link(&mut s, 120, (Entity::Group, 5), (Entity::Sync, 2));
    interval(
        &mut s,
        (3, 3),
        (400, 450),
        Stage::LogSync,
        (Entity::Sync, 2),
    );
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT stage, duration_ns FROM request_stage_span ORDER BY start_ns"),
        [
            "unattributed|10",
            "seal|10",
            "log_issue|10",
            "unattributed|280",
            "log_sync|50",
            "unattributed|10"
        ],
    );
}

#[test]
fn work_arriving_for_a_blocked_unit_without_a_wake_is_pending_time() {
    let mut s = Stream::new(64 * 1024);
    unit(&mut s, 1, 100, 3, UnitState::Blocked, UnitCause::Wake, 0);
    unit(&mut s, 2, 150, 3, UnitState::Blocked, UnitCause::Wake, 1);
    unit(&mut s, 2, 400, 3, UnitState::Runnable, UnitCause::None, 1);
    unit(&mut s, 1, 410, 3, UnitState::Running, UnitCause::None, 0);
    unit(&mut s, 1, 420, 3, UnitState::Idle, UnitCause::None, 0);
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT state, slices, ns, pending_ns, open_slices FROM unit_state_breakdown ORDER BY state"),
        ["blocked|2|300|250|0", "idle|1|-|0|1", "runnable|1|10|10|0", "running|1|10|0|0"],
    );
    assert_eq!(
        capture.rows("SELECT source, cause, tid, count FROM loss_ledger"),
        ["unit|open|1|1"]
    );
}

/// Output for a reply runs on another worker past the reply's request. The
/// request is charged only its overlap; the stage keeps the whole interval.
#[test]
fn async_output_is_clipped_to_its_request() {
    let mut s = Stream::new(64 * 1024);
    interval(&mut s, (1, 1), (0, 100), Stage::Request, request(1));
    link(&mut s, 0, (Entity::Reply, 8), request(1));
    interval(&mut s, (2, 2), (80, 180), Stage::Output, (Entity::Reply, 8));
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT stage, start_ns, end_ns FROM request_stage_span ORDER BY start_ns"),
        ["unattributed|0|80", "output|80|100"],
    );
    assert_eq!(
        capture.rows("SELECT stage, busy_ns FROM stage_busy WHERE stage = 'output'"),
        ["output|100"]
    );
}

#[test]
fn a_rolled_back_group_and_its_retry_stay_separate_intervals() {
    let mut s = Stream::new(64 * 1024);
    interval(&mut s, (1, 1), (0, 300), Stage::Request, request(1));
    link(&mut s, 0, request(1), (Entity::Group, 5));
    link(&mut s, 100, request(1), (Entity::Group, 6));
    mark(&mut s, 2, 10, Stage::Store, Edge::Begin, (Entity::Group, 5));
    marked(
        &mut s,
        2,
        100,
        Stage::Store,
        Edge::End,
        (Entity::Group, 5),
        1,
        MarkReason::Rollback,
    );
    mark(
        &mut s,
        2,
        120,
        Stage::Store,
        Edge::Begin,
        (Entity::Group, 6),
    );
    marked(
        &mut s,
        2,
        200,
        Stage::Store,
        Edge::End,
        (Entity::Group, 6),
        1,
        MarkReason::Commit,
    );
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows(
            "SELECT p.stage, p.duration_ns, i.entity_id, i.reason FROM request_stage_span p
             LEFT JOIN stage_interval i ON i.id = p.interval_id ORDER BY p.start_ns"
        ),
        [
            "unattributed|10|-|-",
            "store|90|5|rollback",
            "unattributed|20|-|-",
            "store|80|6|commit",
            "unattributed|100|-|-",
        ],
    );
}

include!("joins_evidence_tests.rs");

fn finish_profile(path: &std::path::Path, stream: Stream) {
    let raw = path.with_extension("observations");
    std::fs::write(&raw, stream.finish()).unwrap();
    let writer = ProfileWriter::create(path).unwrap();
    Observation::read(&raw)
        .unwrap()
        .store(writer.connection())
        .unwrap();
    writer
        .finish(&crate::RunMeta {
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
            duration_ns: 1_000,
            samples_lost: 0,
        })
        .unwrap();
}

#[test]
fn stage_duration_unit_summary_and_cli_queries_expose_profile_views_and_gaps() {
    let mut s = Stream::new(4 * MARK_BYTES);
    for id in 1..=2 {
        interval(&mut s, (1, 1), (id * 10, 200), Stage::Request, request(id));
        link(&mut s, id * 10, request(id), (Entity::Group, 5));
    }
    s.drain();
    marked(
        &mut s,
        2,
        50,
        Stage::LogSync,
        Edge::Begin,
        (Entity::Sync, 9),
        0,
        MarkReason::None,
    );
    marked(
        &mut s,
        2,
        150,
        Stage::LogSync,
        Edge::End,
        (Entity::Sync, 9),
        20,
        MarkReason::Commit,
    );
    link(&mut s, 50, (Entity::Group, 5), (Entity::Sync, 9));
    mark(&mut s, 2, 160, Stage::Cut, Edge::Begin, (Entity::Batch, 3));
    s.record(2, 150, Kind::Counter, &[10, Entity::Sync as u64, 9, 1]);
    let wake = (UnitState::Blocked, UnitCause::Wake);
    let timer = (UnitState::Blocked, UnitCause::Timer);
    let vacate = (UnitState::Blocked, UnitCause::Vacate);
    let ended = (UnitState::Ended, UnitCause::None);
    unit_time(&mut s, (5, 130), 7, RUNNING, (20, 1));
    unit_time(&mut s, (3, 260), 7, RUNNING, (80, 2));
    unit_time(&mut s, (3, 260), 7, RUNNABLE, (10, 1));
    unit_time(&mut s, (3, 260), 7, wake, (40, 1));
    unit_time(&mut s, (3, 260), 7, timer, (20, 1));
    unit_time(&mut s, (3, 260), 7, vacate, (10, 1));
    unit_time(&mut s, (3, 260), 7, ended, (0, 1));
    unit_time(&mut s, (5, 270), 9, RUNNING, (30, 1));
    unit_time(&mut s, (5, 270), 9, wake, (15, 1));
    unit(&mut s, 1, 100, 7, UnitState::Running, UnitCause::None, 0);
    unit(&mut s, 1, 120, 7, UnitState::Blocked, UnitCause::Wake, 0);
    unit(&mut s, 1, 140, 7, UnitState::Blocked, UnitCause::Wake, 2);
    unit(&mut s, 1, 190, 7, UnitState::Runnable, UnitCause::None, 2);
    unit(&mut s, 1, 200, 7, UnitState::Idle, UnitCause::None, 0);
    for ts in 1..=10 {
        mark(
            &mut s,
            4,
            300 + ts * 10,
            Stage::Serve,
            Edge::Point,
            request(100 + ts),
        );
    }
    s.drain();
    mark(&mut s, 4, 500, Stage::Serve, Edge::Point, request(200));

    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("views.hprof");
    finish_profile(&profile, s);

    let stages = crate::query(&profile, crate::Query::Stages, 20).unwrap();
    assert_eq!(stages.quality["verdict"], "degraded");
    let warnings = stages.quality["warnings"].as_array().unwrap();
    for expected in [
        "lost_runtime_events",
        "incomplete_stage_intervals",
        "open_unit_slices",
        "open_unit_times",
    ] {
        assert!(
            warnings.contains(&serde_json::json!(expected)),
            "missing warning {expected} in {warnings:?}"
        );
    }
    assert!(stages.quality["loss_ledger_entries"].as_u64().unwrap() >= 4);
    assert!(stages.quality["loss_ledger_total"].as_u64().unwrap() >= 5);

    let durations = stages.result["durations"]["rows"].as_array().unwrap();
    let sync_row = durations
        .iter()
        .find(|row| row[0] == "log_sync" && row[1] == "sync")
        .expect("log_sync duration row");
    assert_eq!(sync_row[2], 1);
    assert_eq!(sync_row[3], 20);
    assert_eq!(sync_row[5], 100);
    assert_eq!(sync_row[11], 5.0);
    assert_eq!(sync_row[12], 100.0);
    assert_eq!(sync_row[13], 0);

    let cut_row = durations
        .iter()
        .find(|row| row[0] == "cut" && row[1] == "batch")
        .expect("open-only cut stage still surfaced in stage_duration");
    assert_eq!(cut_row[2], 0);
    assert_eq!(cut_row[13], 1);

    let units = crate::query(&profile, crate::Query::Units, 20).unwrap();
    assert_eq!(
        units.result["units"]["rows"],
        serde_json::json!([
            [7, 6, 160, 80, 10, 70, 40, 20, 10, 1],
            [9, 2, 45, 30, 0, 15, 15, 0, 0, 0],
        ])
    );
    assert_eq!(
        units.result["breakdown"]["rows"],
        serde_json::json!([
            [7, "running", null, 2, 80, 0.5, 1],
            [7, "blocked", "wake", 1, 40, 0.25, 1],
            [7, "blocked", "timer", 1, 20, 0.125, 1],
            [7, "blocked", "vacate", 1, 10, 0.0625, 1],
            [7, "runnable", null, 1, 10, 0.0625, 1],
            [9, "running", null, 1, 30, 30.0 / 45.0, 0],
            [9, "blocked", "wake", 1, 15, 15.0 / 45.0, 0],
        ])
    );
    assert_eq!(
        units.result["state_slices"]["rows"],
        serde_json::json!([
            [7, "blocked", "wake", 2, 70, 50, 0],
            [7, "running", null, 1, 20, 0, 0],
            [7, "runnable", null, 1, 10, 10, 0],
            [7, "idle", null, 1, null, 0, 1],
        ])
    );

    let losses = crate::query(&profile, crate::Query::Losses, 20).unwrap();
    assert!(
        !losses.result["ledger"]["rows"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!losses.result["gaps"]["rows"].as_array().unwrap().is_empty());

    let summary = crate::query(&profile, crate::Query::Summary, 5).unwrap();
    assert!(summary.result["stages"].is_object());
    assert!(summary.result["units"].is_object());
    assert!(summary.result["losses"].is_object());

    let schema = crate::query(&profile, crate::Query::Schema, 100).unwrap();
    let names: Vec<&str> = schema.result["tables"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for required in [
        "stage_interval",
        "entity_link",
        "unit_state_slice",
        "unit_time",
        "runtime_counter",
        "runtime_gap",
        "stage_limit",
        "stage_duration",
        "unit_time_breakdown",
        "unit_state_breakdown",
        "unit_state_summary",
        "counter_rate",
        "loss_ledger",
    ] {
        assert!(names.contains(&required), "schema missing {required}");
    }
}

#[test]
fn prof_units_and_unit_state_summary_surface_coalesced_unit_time() {
    let wake = (UnitState::Blocked, UnitCause::Wake);
    let timer = (UnitState::Blocked, UnitCause::Timer);
    let vacate = (UnitState::Blocked, UnitCause::Vacate);
    let ended = (UnitState::Ended, UnitCause::None);

    let mut healthy_stream = Stream::new(64 * 1024);
    unit_time(&mut healthy_stream, (1, 100), 11, RUNNING, (25, 1));
    unit_time(&mut healthy_stream, (2, 220), 11, RUNNING, (90, 3));
    unit_time(&mut healthy_stream, (2, 220), 11, RUNNABLE, (15, 2));
    unit_time(&mut healthy_stream, (2, 220), 11, wake, (35, 1));
    unit_time(&mut healthy_stream, (2, 220), 11, timer, (40, 1));
    unit_time(&mut healthy_stream, (2, 220), 11, vacate, (20, 1));
    unit_time(&mut healthy_stream, (2, 220), 11, ended, (0, 1));

    let dir = tempfile::tempdir().unwrap();
    let healthy_profile = dir.path().join("unit-time-healthy.hprof");
    finish_profile(&healthy_profile, healthy_stream);

    let units = crate::query(&healthy_profile, crate::Query::Units, 20).unwrap();
    assert_eq!(units.quality["verdict"], "healthy");
    assert_eq!(units.quality["warnings"], serde_json::json!([]));
    assert_eq!(
        units.result["units"]["columns"],
        serde_json::json!([
            "unit_id",
            "entries",
            "total_ns",
            "running_ns",
            "runnable_ns",
            "blocked_ns",
            "blocked_wake_ns",
            "blocked_timer_ns",
            "blocked_vacate_ns",
            "ended",
        ])
    );
    assert_eq!(
        units.result["units"]["rows"],
        serde_json::json!([[11, 8, 200, 90, 15, 95, 35, 40, 20, 1]])
    );
    assert_eq!(units.result["state_slices"]["rows"], serde_json::json!([]));

    let summary = crate::query(&healthy_profile, crate::Query::Summary, 5).unwrap();
    assert_eq!(
        summary.result["units"]["units"]["rows"],
        serde_json::json!([[11, 8, 200, 90, 15, 95, 35, 40, 20, 1]])
    );

    let sql = crate::query(
        &healthy_profile,
        crate::Query::Sql {
            statement: "SELECT unit_id, entries, total_ns, running_ns, runnable_ns, blocked_ns, blocked_wake_ns, blocked_timer_ns, blocked_vacate_ns, ended FROM unit_state_summary",
            timeout: std::time::Duration::from_secs(5),
        },
        20,
    )
    .unwrap();
    assert_eq!(
        sql.result["rows"],
        serde_json::json!([[11, 8, 200, 90, 15, 95, 35, 40, 20, 1]])
    );

    let mut open_stream = Stream::new(64 * 1024);
    unit_time(&mut open_stream, (1, 150), 12, RUNNING, (40, 2));
    unit_time(&mut open_stream, (1, 150), 12, timer, (60, 1));
    let open_profile = dir.path().join("unit-time-open.hprof");
    finish_profile(&open_profile, open_stream);

    let open_units = crate::query(&open_profile, crate::Query::Units, 20).unwrap();
    assert_eq!(open_units.quality["verdict"], "degraded");
    assert_eq!(
        open_units.quality["warnings"],
        serde_json::json!(["open_unit_times"])
    );
    assert_eq!(
        open_units.result["units"]["rows"],
        serde_json::json!([[12, 3, 100, 40, 0, 60, 0, 60, 0, 0]])
    );
    assert_eq!(
        open_units.result["losses"]["rows"],
        serde_json::json!([["unit_time", "open", null, 1, 150, 150]])
    );
}

#[test]
fn truncated_stream_is_surfaced_in_loss_ledger_and_quality() {
    let mut s = Stream::new(64 * 1024);
    mark(&mut s, 1, 10, Stage::Serve, Edge::Point, request(1));
    let mut bytes = s.finish();
    bytes.truncate(bytes.len() - HEADER_BYTES - 3 * 8);
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("truncated.observations");
    std::fs::write(&raw, bytes).unwrap();
    let profile = dir.path().join("truncated.hprof");
    let writer = ProfileWriter::create(&profile).unwrap();
    Observation::read(&raw)
        .unwrap()
        .store(writer.connection())
        .unwrap();
    writer
        .finish(&crate::RunMeta {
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
            duration_ns: 100,
            samples_lost: 0,
        })
        .unwrap();

    let losses = crate::query(&profile, crate::Query::Losses, 20).unwrap();
    assert_eq!(losses.quality["verdict"], "degraded");
    assert!(
        losses.quality["warnings"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("incomplete_runtime_trace"))
    );
    let rows = losses.result["ledger"]["rows"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|row| row[0] == "stream" && row[1] == "truncated" && row[3] == 1),
        "expected stream|truncated row in {rows:?}"
    );
}

#[path = "joins_wait_tests.rs"]
mod waits;

#[test]
fn equal_finish_times_keep_edge_order_and_exact_unsigned_ownership() {
    let mut s = Stream::new(64 * 1024);
    let at = i64::MAX as u64;
    let a = request(u64::MAX);
    let b = request(at + 1);
    mark(&mut s, 1, at - 10, Stage::Request, Edge::Begin, a);
    mark(&mut s, 1, at - 5, Stage::Request, Edge::Begin, b);
    mark(&mut s, 1, at + 7, Stage::Request, Edge::End, b);
    mark(&mut s, 1, at + 7, Stage::Request, Edge::End, a);
    let unit = (Entity::Unit, 8);
    let batch = (Entity::Batch, 2);
    link(&mut s, at + 1, unit, a);
    link(&mut s, at + 1, unit, batch);
    link(&mut s, at + 1, batch, unit);
    interval(&mut s, (1, 1), (at - 12, at + 9), Stage::Store, batch);
    interval(&mut s, (1, 1), (at - 11, at + 10), Stage::HeadRun, unit);
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT request_id,stage,duration_ns FROM request_stage_span ORDER BY id"),
        [
            "9223372036854775808|unattributed|12",
            "18446744073709551615|head_run|17"
        ]
    );
}
