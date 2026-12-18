use super::*;

/// The Store and Runner key each wait on an entity the request reaches: its
/// batch's seal wait and cut wait, and its sync's release wait. Another
/// commit's cut is joined only through the cut wait, never by overlap.
#[test]
fn waits_between_stages_join_through_the_request_entities() {
    let mut s = Stream::new(64 * 1024);
    interval(&mut s, (1, 1), (100, 600), Stage::Request, request(1));
    mark(
        &mut s,
        1,
        105,
        Stage::SealWait,
        Edge::Begin,
        (Entity::Batch, 3),
    );
    interval(&mut s, (1, 1), (110, 150), Stage::HeadRun, request(1));
    link(&mut s, 110, request(1), (Entity::Batch, 3));
    interval(&mut s, (1, 1), (200, 300), Stage::Cut, (Entity::Batch, 4));
    interval(
        &mut s,
        (1, 1),
        (200, 300),
        Stage::CutWait,
        (Entity::Batch, 3),
    );
    interval(&mut s, (1, 1), (400, 410), Stage::Seal, (Entity::Group, 9));
    link(&mut s, 410, (Entity::Batch, 3), (Entity::Group, 9));
    mark(
        &mut s,
        1,
        410,
        Stage::SealWait,
        Edge::End,
        (Entity::Batch, 3),
    );
    interval(
        &mut s,
        (1, 2),
        (410, 420),
        Stage::LogIssue,
        (Entity::Group, 9),
    );
    link(&mut s, 420, (Entity::Group, 9), (Entity::Sync, 9));
    interval(
        &mut s,
        (2, 2),
        (420, 450),
        Stage::LogSync,
        (Entity::Sync, 9),
    );
    link(&mut s, 455, (Entity::Sync, 9), (Entity::DurablePrefix, 9));
    interval(
        &mut s,
        (2, 1),
        (455, 500),
        Stage::ReleaseWait,
        (Entity::Sync, 9),
    );
    interval(
        &mut s,
        (1, 1),
        (520, 530),
        Stage::DurableRelease,
        (Entity::DurablePrefix, 9),
    );
    let capture = Capture::import(s);
    assert_eq!(
        capture.rows("SELECT stage, start_ns, end_ns FROM request_stage_span ORDER BY start_ns"),
        [
            "unattributed|100|105",
            "seal_wait|105|110",
            "head_run|110|150",
            "seal_wait|150|200",
            "cut_wait|200|300",
            "seal_wait|300|400",
            "seal|400|410",
            "log_issue|410|420",
            "log_sync|420|450",
            "unattributed|450|455",
            "release_wait|455|500",
            "unattributed|500|520",
            "durable_release|520|530",
            "unattributed|530|600",
        ],
    );
}

#[test]
fn linked_waits_keep_all_latest_ends_and_charge_shared_work_once() {
    use crate::{Query, query};
    use serde_json::json;

    let dir = tempfile::tempdir().unwrap();
    for order in [[6, 7, 8], [8, 7, 6]] {
        let path = dir.path().join(format!("wait-{}.hprof", order[0]));
        let mut s = Stream::new(2048);
        for id in [11, 12] {
            interval(&mut s, (1, 2), (id, 260), Stage::Request, request(id));
            link(&mut s, 20, request(id), (Entity::Group, 3));
        }
        let shared = (Entity::Sync, 4);
        link(&mut s, 21, (Entity::Group, 3), shared);
        link(&mut s, 22, request(11), shared);
        interval(&mut s, (2, 3), (30, 80), Stage::ReleaseWait, shared);
        s.record(2, 40, Kind::Counter, &[8, Entity::Sync as u64, 4, 17]);
        s.record(3, 60, Kind::Counter, &[5, Entity::Sync as u64, 4, 512]);
        for id in order {
            let sync = (Entity::Sync, id);
            link(&mut s, 95, request(11), sync);
            let end = if id == 6 { 201 } else { 221 };
            interval(&mut s, (2, 3), (100 + id, end), Stage::ReleaseWait, sync);
        }
        mark(&mut s, 2, 263, Stage::Request, Edge::Begin, request(13));
        interval(&mut s, (1, 1), (270, 320), Stage::Request, request(14));
        link(&mut s, 271, request(14), (Entity::Batch, 92));
        mark(
            &mut s,
            2,
            275,
            Stage::SealWait,
            Edge::Begin,
            (Entity::Batch, 92),
        );
        interval(&mut s, (1, 1), (330, 400), Stage::Request, request(15));
        s.record(7, 45, Kind::Alloc, &[0; 257]);
        s.record(8, 350, Kind::Link, &[0; 257]);
        interval(&mut s, (1, 1), (410, 475), Stage::Request, request(16));
        finish_profile(&path, s);
        let report = query(&path, Query::Stages, 50).unwrap();
        assert_eq!(report.quality["verdict"], "degraded");
        assert_eq!(report.quality["runtime_memory_lost"], 1);
        assert_eq!(report.quality["runtime_joins_lost"], 1);
        let sql = |statement| {
            query(
                &path,
                Query::Sql {
                    statement,
                    timeout: std::time::Duration::from_secs(5),
                },
                50,
            )
            .unwrap()
            .result
        };
        let waits = sql(include_str!("linked_waits.sql"));
        assert_eq!(report.result["linked_waits"], waits);
        let mut rows = waits["rows"].as_array().unwrap().clone();
        for row in &mut rows {
            row.as_array_mut().unwrap().remove(2);
        }
        assert_eq!(
            rows,
            json!([
                [11, "observed", "release_wait", null, 50, 141, 2],
                [11, "observed", "release_wait", null, 95, 20, 2],
                [11, "observed", "release_wait", null, 114, 0, 2],
                [11, "observed", "release_wait", null, 113, 0, 2],
                [12, "observed", "release_wait", null, 50, 0, 1],
                [13, "open", null, null, null, null, null],
                [
                    14,
                    "incomplete_dependency",
                    "seal_wait",
                    "open",
                    null,
                    null,
                    null
                ],
                [15, "possible_missing_link", null, null, null, null, null],
                [16, "possible_missing_link", null, null, null, null, null],
            ])
            .as_array()
            .unwrap()
            .clone()
        );
        let costs = sql(include_str!("resource_cost.sql"));
        assert_eq!(report.result["interval_costs"], costs);
        let shared = costs["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r[3] == 4)
            .unwrap();
        assert_eq!(
            &shared.as_array().unwrap()[4..8],
            &[json!(50), json!(0), json!(2), json!(100)]
        );
        assert_eq!(
            report.result["resource_totals"]["rows"],
            json!([
                ["attributed_wait_ns", "release_wait", 5, 215],
                ["counter", "allocs", 1, 17],
                ["counter", "bytes", 1, 512],
                ["wall_ns", "release_wait", 4, 372]
            ])
        );
        assert_eq!(
            sql(
                "SELECT entity_id,duration_ns FROM stage_interval WHERE entity_id>=13 AND stage='request' ORDER BY entity_id"
            )["rows"],
            json!([[13, null], [14, 50], [15, 70], [16, 65]])
        );
    }
}

#[test]
fn closing_order_and_tied_owners_survive_late_duplicate_links() {
    let mut s = Stream::new(64 * 1024);
    let batch = (Entity::Batch, 9);
    interval(&mut s, (1, 1), (10, 70), Stage::Request, request(1));
    interval(&mut s, (1, 1), (20, 50), Stage::Request, request(2));
    interval(&mut s, (1, 1), (25, 45), Stage::SealWait, batch);
    interval(&mut s, (1, 1), (25, 45), Stage::CutWait, batch);
    interval(&mut s, (1, 1), (30, 40), Stage::HeadRun, request(2));
    link(&mut s, 80, request(2), batch);
    link(&mut s, 90, request(2), batch);
    let capture = Capture::import(s);
    assert_eq!(capture.rows("SELECT ts_ns FROM entity_link"), ["80"]);
    assert_eq!(
        capture.rows("SELECT request_id,stage,start_ns,end_ns FROM request_stage_span ORDER BY id"),
        [
            "2|unattributed|20|25",
            "2|cut_wait|25|30",
            "2|head_run|30|40",
            "2|cut_wait|40|45",
            "2|unattributed|45|50",
            "1|unattributed|10|70",
        ]
    );
}
