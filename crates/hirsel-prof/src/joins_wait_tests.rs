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
