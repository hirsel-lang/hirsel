use hirsel_observation_format::{Edge, Entity, HEADER_BYTES, Kind, MarkReason, Stage};
use hirsel_rt_kernel::prof::testing::Stream;
use serde_json::json;

use crate::observation::Observation;
use crate::profile::{ProfileWriter, RunMeta};
use crate::{Query, post_release, query};

const MARK_BYTES: usize = HEADER_BYTES + 7 * 8;

struct Fixture(Stream);

impl Fixture {
    fn new(chunk_bytes: usize) -> Self {
        Self(Stream::new(chunk_bytes))
    }

    fn mark(&mut self, tid: u32, ts: u64, stage: Stage, edge: Edge, entity: (Entity, u64)) {
        self.marked(tid, ts, stage, edge, entity, 0, MarkReason::None);
    }

    #[expect(clippy::too_many_arguments, reason = "one test mark record")]
    fn marked(
        &mut self,
        tid: u32,
        ts: u64,
        stage: Stage,
        edge: Edge,
        entity: (Entity, u64),
        bytes: u64,
        reason: MarkReason,
    ) {
        let words = [
            stage as u64,
            edge as u64,
            entity.0 as u64,
            entity.1,
            1,
            bytes,
            reason as u64,
        ];
        self.0.record(tid, ts, Kind::Mark, &words);
    }

    fn span(&mut self, tid: u32, lo: u64, hi: u64, stage: Stage, entity: (Entity, u64)) {
        self.span_reason(tid, lo, hi, stage, entity, 0, MarkReason::None);
    }

    #[expect(clippy::too_many_arguments, reason = "one test interval")]
    fn span_reason(
        &mut self,
        tid: u32,
        lo: u64,
        hi: u64,
        stage: Stage,
        entity: (Entity, u64),
        bytes: u64,
        reason: MarkReason,
    ) {
        self.marked(tid, lo, stage, Edge::Begin, entity, 0, MarkReason::None);
        self.marked(tid, hi, stage, Edge::End, entity, bytes, reason);
    }

    fn req(&mut self, id: u64, lo: u64, hi: u64) {
        self.span(1, lo, hi, Stage::Request, (Entity::Request, id));
    }

    fn out(&mut self, reply: u64, lo: u64, hi: u64, bytes: u64, reason: MarkReason) {
        self.span_reason(
            2,
            lo,
            hi,
            Stage::Output,
            (Entity::Reply, reply),
            bytes,
            reason,
        );
    }

    fn write(&mut self, reply: u64, lo: u64, hi: u64, bytes: u64, reason: MarkReason) {
        self.span_reason(
            3,
            lo,
            hi,
            Stage::SocketWrite,
            (Entity::Reply, reply),
            bytes,
            reason,
        );
    }

    fn link(&mut self, ts: u64, member: (Entity, u64), container: (Entity, u64)) {
        let words = [member.0 as u64, member.1, container.0 as u64, container.1];
        self.0.record(1, ts, Kind::Link, &words);
    }

    fn write_hprof(self, dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
        write_bytes(dir, name, self.0.finish())
    }
}

fn write_bytes(dir: &tempfile::TempDir, name: &str, bytes: Vec<u8>) -> std::path::PathBuf {
    let raw = dir.path().join(format!("{name}.observations"));
    let path = dir.path().join(format!("{name}.hprof"));
    std::fs::write(&raw, bytes).unwrap();
    let writer = ProfileWriter::create(&path).unwrap();
    Observation::read(&raw)
        .unwrap()
        .store(writer.connection())
        .unwrap();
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
            duration_ns: 10_000,
            samples_lost: 0,
        })
        .unwrap();
    path
}

fn assert_disjoint_invariants(report: &super::PostReleaseReport) {
    assert_eq!(
        report.observed_sent + report.unknown_requests,
        report.requests_total
    );
    assert_eq!(
        report.unknown_by_reason.values().sum::<u64>(),
        report.unknown_requests
    );
    assert_eq!(
        report.observed_with_arrival + report.arrival_unobserved + report.arrival_unknown,
        report.observed_sent
    );
    let t = &report.totals_ns;
    assert_eq!(
        t.queue_ns + t.service_ns + t.durable_release_ns + t.in_request_residual_ns,
        t.request_ns
    );
    assert_eq!(
        t.post_release_serve_ns
            + t.post_release_output_queue_ns
            + t.post_release_socket_write_ns
            + t.post_release_write_wait_ns
            + t.post_release_residual_ns,
        t.post_release_ns
    );
    assert_eq!(t.request_ns + t.post_release_ns, t.head_to_sent_ns);
    let a = &report.arrival_totals_ns;
    assert_eq!(
        a.socket_read_ns + a.front_admit_ns + a.serve_ns + a.residual_ns,
        a.arrival_ns
    );
    assert_eq!(
        a.arrival_ns + a.request_ns + a.post_release_ns,
        a.total_server_ns
    );
}

#[test]
fn one_to_one_request_through_final_sent_preserves_request_definition_and_disjoint_buckets() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(64 * 1024);
    let req = (Entity::Request, 1);
    let batch = (Entity::Batch, 10);
    let group = (Entity::Group, 20);
    let sync = (Entity::Sync, 30);
    let prefix = (Entity::DurablePrefix, 40);
    let reply = (Entity::Reply, 101);

    f.span(1, 80, 90, Stage::FrontAdmit, req);
    f.span(1, 90, 96, Stage::Serve, req);
    f.req(1, 100, 300);
    f.span(2, 100, 140, Stage::HeadQueue, req);
    f.span(2, 140, 165, Stage::HeadRun, req);
    f.link(140, req, batch);
    f.span_reason(2, 165, 190, Stage::Store, batch, 0, MarkReason::Commit);
    f.link(190, batch, group);
    f.span(2, 190, 200, Stage::Seal, group);
    f.link(200, group, sync);
    f.span_reason(3, 200, 270, Stage::LogSync, sync, 128, MarkReason::Commit);
    f.link(270, sync, prefix);
    f.span_reason(
        2,
        270,
        290,
        Stage::DurableRelease,
        prefix,
        0,
        MarkReason::Commit,
    );

    f.link(305, req, reply);
    f.span(4, 305, 315, Stage::Serve, reply);
    f.out(101, 315, 410, 96, MarkReason::Commit);
    f.write(101, 340, 395, 96, MarkReason::Commit);

    let path = f.write_hprof(&dir, "one-to-one");
    let report = post_release(&path, None, 20).unwrap();
    assert_disjoint_invariants(&report);

    assert_eq!(report.requests_total, 1);
    assert_eq!(report.observed_sent, 1);
    assert_eq!(report.unknown_requests, 0);
    assert_eq!(report.observed_with_arrival, 1);
    assert_eq!(report.totals_ns.queue_ns, 40);
    assert_eq!(report.totals_ns.service_ns, 50);
    assert_eq!(report.totals_ns.durable_release_ns, 100);
    assert_eq!(report.totals_ns.in_request_residual_ns, 10);
    assert_eq!(report.totals_ns.request_ns, 200);
    assert_eq!(report.totals_ns.post_release_serve_ns, 10);
    assert_eq!(report.totals_ns.post_release_output_queue_ns, 40);
    assert_eq!(report.totals_ns.post_release_socket_write_ns, 55);
    assert_eq!(report.totals_ns.post_release_write_wait_ns, 0);
    assert_eq!(report.totals_ns.post_release_residual_ns, 5);
    assert_eq!(report.totals_ns.post_release_ns, 110);
    assert_eq!(report.totals_ns.head_to_sent_ns, 310);
    assert_eq!(report.arrival_totals_ns.front_admit_ns, 10);
    assert_eq!(report.arrival_totals_ns.serve_ns, 6);
    assert_eq!(report.arrival_totals_ns.residual_ns, 4);
    assert_eq!(report.arrival_totals_ns.arrival_ns, 20);
    assert_eq!(report.arrival_totals_ns.total_server_ns, 330);
    assert_eq!(report.post_release_latency_ns.p99_ns, Some(110));
    assert_eq!(report.head_to_sent_latency_ns.p99_ns, Some(310));
    assert_eq!(report.reply_units.observed_replies, 1);
    assert_eq!(report.reply_units.batched_replies, 0);
    assert_eq!(report.reply_units.partial_write_replies, 0);
    assert_eq!(report.reply_units.unique_output_busy_ns, 95);
    assert_eq!(report.reply_units.unique_socket_write_busy_ns, 55);

    let stages = query(&path, Query::Stages, 20).unwrap();
    assert_eq!(stages.result["request_latency"]["requests"], 1);
    assert_eq!(stages.result["request_latency"]["p99_ns"], 200);
    assert_eq!(stages.result["post_release"], report.to_json());

    let spans = query(
        &path,
        Query::Sql {
            statement: "SELECT stage, duration_ns FROM request_stage_span ORDER BY start_ns",
            timeout: std::time::Duration::from_secs(5),
        },
        20,
    )
    .unwrap();
    assert_eq!(
        spans.result["rows"],
        json!([
            ["head_queue", 40],
            ["head_run", 25],
            ["store", 25],
            ["seal", 10],
            ["log_sync", 70],
            ["durable_release", 20],
            ["unattributed", 10],
        ])
    );
}

#[test]
fn arrival_costs_distinguish_missing_marks_from_zero_and_exclude_open_reads() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(64 * 1024);
    for id in 1..=4 {
        let req = (Entity::Request, id);
        let base = id * 100;
        match id {
            1 => {
                f.span(1, base, base + 5, Stage::SocketRead, req);
                f.span(1, base + 8, base + 10, Stage::SocketRead, req);
            }
            2 => f.mark(1, base, Stage::SocketRead, Edge::Point, req),
            3 => {}
            _ => f.mark(1, base, Stage::SocketRead, Edge::Begin, req),
        }
        f.span(1, base + 10, base + 20, Stage::FrontAdmit, req);
        f.span(1, base + 20, base + 25, Stage::Serve, req);
        f.req(id, base + 30, base + 50);
        f.link(base + 55, req, (Entity::Reply, id));
        f.out(id, base + 60, base + 70, 32, MarkReason::Commit);
    }
    let path = f.write_hprof(&dir, "arrival");
    let result = query(&path, Query::Stages, 4).unwrap().result;
    let post = &result["post_release"];
    assert_eq!(post["observed_sent"], 4);
    assert_eq!(post["arrival_unknown"], 1);
    let table = &post["requests"];
    let column = |name: &str| {
        let i = table["columns"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == name)
            .unwrap();
        table["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row[i].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        column("socket_read_ns"),
        [json!(7), json!(0), json!(null), json!(null)]
    );
    assert_eq!(
        column("front_admit_ns"),
        [json!(10), json!(10), json!(10), json!(null)]
    );
    assert_eq!(
        column("arrival_serve_ns"),
        [json!(5), json!(5), json!(5), json!(null)]
    );
    assert_eq!(
        column("arrival_residual_ns"),
        [json!(8), json!(15), json!(5), json!(null)]
    );
    assert_eq!(
        column("total_server_ns"),
        [json!(70), json!(70), json!(60), json!(null)]
    );
    let limited = query(&path, Query::Stages, 1).unwrap().result;
    let post = &limited["post_release"];
    assert_eq!(post["observed_socket_read"], 2);
    assert_eq!(post["observed_front_admit"], 3);
    assert_eq!(post["observed_arrival_serve"], 3);
    assert_eq!(post["arrival_totals_ns"]["socket_read_ns"], 7);
}

#[test]
fn batched_replies_and_front_coalesced_partial_writes_keep_exact_accounting() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(64 * 1024);

    f.req(1, 100, 200);
    f.link(110, (Entity::Request, 1), (Entity::Batch, 11));
    f.span_reason(
        1,
        110,
        140,
        Stage::Store,
        (Entity::Batch, 11),
        0,
        MarkReason::Commit,
    );

    f.req(2, 120, 210);
    f.link(150, (Entity::Request, 2), (Entity::Batch, 12));
    f.span_reason(
        1,
        150,
        180,
        Stage::Store,
        (Entity::Batch, 12),
        0,
        MarkReason::Commit,
    );

    f.link(215, (Entity::Request, 1), (Entity::Reply, 201));
    f.link(215, (Entity::Request, 2), (Entity::Reply, 201));
    f.out(201, 220, 320, 192, MarkReason::Commit);
    f.write(201, 250, 310, 192, MarkReason::Commit);

    // Requests 3 and 4 coalesce into Front write batch 9001; chunk 1 finishes 202,
    // chunk 2 finishes 203 after a backpressure wait.
    f.req(3, 350, 400);
    f.req(4, 355, 405);
    f.link(408, (Entity::Request, 3), (Entity::Reply, 202));
    f.link(409, (Entity::Request, 4), (Entity::Reply, 203));
    f.link(425, (Entity::Reply, 202), (Entity::Reply, 9001));
    f.link(425, (Entity::Reply, 203), (Entity::Reply, 9001));
    f.out(202, 410, 460, 100, MarkReason::Commit);
    f.out(203, 412, 540, 100, MarkReason::Commit);
    f.write(9001, 430, 460, 120, MarkReason::None);
    f.write(9001, 510, 540, 80, MarkReason::Commit);

    let path = f.write_hprof(&dir, "batched-and-coalesced");
    let report = post_release(&path, None, 20).unwrap();
    assert_disjoint_invariants(&report);

    let req1_spans = query(
        &path,
        Query::Sql {
            statement: "SELECT stage, duration_ns FROM request_stage_span WHERE request_id = 1 ORDER BY start_ns",
            timeout: std::time::Duration::from_secs(5),
        },
        20,
    )
    .unwrap();
    assert_eq!(
        req1_spans.result["rows"],
        json!([["unattributed", 10], ["store", 30], ["unattributed", 60]])
    );

    assert_eq!(report.requests_total, 4);
    assert_eq!(report.observed_sent, 4);
    assert_eq!(report.unknown_requests, 0);
    assert_eq!(report.arrival_unobserved, 4);

    let r1 = &report.requests[0];
    assert_eq!(r1.reply_width, Some(2));
    assert_eq!(r1.post_release_ns, Some(120));
    assert_eq!(r1.post_release_residual_ns, Some(20));
    assert_eq!(r1.post_release_output_queue_ns, Some(40));
    assert_eq!(r1.post_release_socket_write_ns, Some(60));

    let r2 = &report.requests[1];
    assert_eq!(r2.reply_width, Some(2));
    assert_eq!(r2.post_release_ns, Some(110));
    assert_eq!(r2.post_release_residual_ns, Some(10));

    let r3 = &report.requests[2];
    assert_eq!(r3.socket_write_chunks, Some(1));
    assert_eq!(r3.post_release_residual_ns, Some(10));
    assert_eq!(r3.post_release_output_queue_ns, Some(20));
    assert_eq!(r3.post_release_socket_write_ns, Some(30));
    assert_eq!(r3.post_release_write_wait_ns, Some(0));
    assert_eq!(r3.post_release_ns, Some(60));

    let r4 = &report.requests[3];
    assert_eq!(r4.socket_write_chunks, Some(2));
    assert_eq!(r4.post_release_residual_ns, Some(7));
    assert_eq!(r4.post_release_output_queue_ns, Some(18));
    assert_eq!(r4.post_release_socket_write_ns, Some(60));
    assert_eq!(r4.post_release_write_wait_ns, Some(50));
    assert_eq!(r4.post_release_ns, Some(135));

    assert_eq!(report.reply_units.observed_replies, 3);
    assert_eq!(report.reply_units.batched_replies, 1);
    assert_eq!(report.reply_units.batched_requests, 2);
    assert_eq!(report.reply_units.coalesced_write_replies, 2);
    assert_eq!(report.reply_units.partial_write_replies, 1);
    assert_eq!(report.reply_units.partial_write_requests, 1);
    assert_eq!(report.reply_units.socket_write_chunks, 3);
    assert_eq!(report.reply_units.unique_output_busy_ns, 230);
    assert_eq!(report.reply_units.unique_socket_write_busy_ns, 120);
}

#[test]
fn partial_writes_measure_to_actual_final_sent_across_multiple_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(64 * 1024);
    f.req(7, 100, 200);
    f.link(205, (Entity::Request, 7), (Entity::Reply, 70));
    f.out(70, 210, 335, 300, MarkReason::Commit);
    f.write(70, 220, 230, 100, MarkReason::None);
    f.write(70, 260, 275, 100, MarkReason::None);
    f.write(70, 310, 330, 100, MarkReason::Commit);

    let path = f.write_hprof(&dir, "partial-writes");
    let report = post_release(&path, None, 20).unwrap();
    assert_disjoint_invariants(&report);

    assert_eq!(report.observed_sent, 1);
    assert_eq!(report.reply_units.partial_write_replies, 1);
    assert_eq!(report.reply_units.partial_write_requests, 1);
    assert_eq!(report.reply_units.socket_write_chunks, 3);
    assert_eq!(report.totals_ns.post_release_residual_ns, 10);
    assert_eq!(report.totals_ns.post_release_output_queue_ns, 15);
    assert_eq!(report.totals_ns.post_release_socket_write_ns, 45);
    assert_eq!(report.totals_ns.post_release_write_wait_ns, 65);
    assert_eq!(report.totals_ns.post_release_ns, 135);
    assert_eq!(report.totals_ns.head_to_sent_ns, 235);
}

#[test]
fn missing_abandoned_incomplete_and_ambiguous_events_fail_closed_as_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(64 * 1024);

    // 1: clean observed control
    f.req(1, 100, 150);
    f.link(155, (Entity::Request, 1), (Entity::Reply, 1));
    f.out(1, 155, 190, 32, MarkReason::Commit);

    // 2: missing reply link
    f.req(2, 200, 250);

    // 3: reply link without output
    f.req(3, 300, 350);
    f.link(355, (Entity::Request, 3), (Entity::Reply, 3));

    // 4: open output
    f.req(4, 400, 450);
    f.link(455, (Entity::Request, 4), (Entity::Reply, 4));
    f.mark(2, 460, Stage::Output, Edge::Begin, (Entity::Reply, 4));

    // 5: output closed without commit reason
    f.req(5, 500, 550);
    f.link(555, (Entity::Request, 5), (Entity::Reply, 5));
    f.out(5, 560, 590, 32, MarkReason::None);

    // 6: reply abandoned
    f.req(6, 600, 650);
    f.link(655, (Entity::Request, 6), (Entity::Reply, 6));
    f.out(6, 660, 690, 0, MarkReason::Abandoned);

    // 7: reply refused
    f.req(7, 700, 750);
    f.link(755, (Entity::Request, 7), (Entity::Reply, 7));
    f.out(7, 760, 790, 0, MarkReason::Refused);

    // 8: ambiguous >1 direct reply links
    f.req(8, 800, 850);
    f.link(855, (Entity::Request, 8), (Entity::Reply, 80));
    f.link(856, (Entity::Request, 8), (Entity::Reply, 81));

    // 9: reused request_id
    f.req(9, 900, 920);
    f.req(9, 930, 950);

    // 10: reused reply_id
    f.req(10, 1000, 1050);
    f.link(1055, (Entity::Request, 10), (Entity::Reply, 10));
    f.out(10, 1055, 1070, 16, MarkReason::Commit);
    f.out(10, 1080, 1095, 16, MarkReason::Commit);

    // 11: open socket_write overlapping post-release
    f.req(11, 1100, 1150);
    f.link(1155, (Entity::Request, 11), (Entity::Reply, 11));
    f.out(11, 1155, 1190, 32, MarkReason::Commit);
    f.mark(
        3,
        1160,
        Stage::SocketWrite,
        Edge::Begin,
        (Entity::Reply, 11),
    );

    // 12: timestamp inversion (output ends before request end)
    f.req(12, 1200, 1250);
    f.link(1210, (Entity::Request, 12), (Entity::Reply, 12));
    f.out(12, 1210, 1240, 32, MarkReason::Commit);

    // 13: request abandoned before durable release
    f.span_reason(
        1,
        1300,
        1350,
        Stage::Request,
        (Entity::Request, 13),
        0,
        MarkReason::Abandoned,
    );

    // 14: open request
    f.mark(1, 1400, Stage::Request, Edge::Begin, (Entity::Request, 14));

    let path = f.write_hprof(&dir, "fail-closed");
    let report = post_release(&path, None, 50).unwrap();
    assert_disjoint_invariants(&report);

    assert_eq!(report.requests_total, 15);
    assert_eq!(report.observed_sent, 1);
    assert_eq!(report.unknown_requests, 14);
    assert_eq!(report.totals_ns.post_release_ns, 40);
    assert_eq!(report.post_release_latency_ns.p50_ns, None);
    assert_eq!(report.post_release_latency_ns.p95_ns, None);
    assert_eq!(report.post_release_latency_ns.p99_ns, None);
    for (reason, expected) in [
        ("missing_reply_link", 1),
        ("missing_output", 1),
        ("output_open", 1),
        ("output_not_committed", 1),
        ("reply_abandoned", 1),
        ("reply_refused", 1),
        ("ambiguous_reply_link", 1),
        ("reused_request_id", 2),
        ("reused_reply_id", 1),
        ("incomplete_post_release_interval", 1),
        ("timestamp_inversion", 1),
        ("request_abandoned", 1),
        ("request_open", 1),
    ] {
        assert_eq!(
            report.unknown_by_reason.get(reason),
            Some(&expected),
            "unexpected unknown count for {reason}"
        );
    }
}

#[test]
fn located_link_and_mark_gaps_and_truncated_stream_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(2048);

    // Request 1 finishes before any gap -> stays observed.
    f.req(1, 10, 50);
    f.link(52, (Entity::Request, 1), (Entity::Reply, 1));
    f.out(1, 55, 80, 32, MarkReason::Commit);

    // Request 2 spans a located mark gap during output -> fails closed.
    f.req(2, 100, 140);
    f.link(145, (Entity::Request, 2), (Entity::Reply, 2));
    f.mark(2, 150, Stage::Output, Edge::Begin, (Entity::Reply, 2));
    f.0.record(7, 165, Kind::Mark, &[0; 257]);
    f.marked(
        2,
        180,
        Stage::Output,
        Edge::End,
        (Entity::Reply, 2),
        32,
        MarkReason::Commit,
    );

    // Request 3 completes after a located link gap -> fails closed.
    f.0.record(8, 250, Kind::Link, &[0; 257]);
    f.req(3, 260, 300);
    f.link(305, (Entity::Request, 3), (Entity::Reply, 3));
    f.out(3, 310, 340, 32, MarkReason::Commit);

    let path = f.write_hprof(&dir, "gaps");
    let report = post_release(&path, None, 20).unwrap();
    assert_disjoint_invariants(&report);
    assert_eq!(report.observed_sent, 1);
    assert_eq!(report.unknown_requests, 2);
    assert_eq!(report.requests[0].status, "observed");
    assert_eq!(report.requests[1].status, "output_gap");
    assert_eq!(report.requests[2].status, "possible_missing_link");

    // Ring overflow creating a mark gap strictly between request.end and output.start.
    let mut ring = Fixture::new(2 * MARK_BYTES);
    ring.req(10, 10, 40);
    ring.0.drain();
    ring.link(45, (Entity::Request, 10), (Entity::Reply, 10));
    for ts in 1u64..=6 {
        ring.mark(
            4,
            50 + ts * 10,
            Stage::Serve,
            Edge::Point,
            (Entity::Request, 100 + ts),
        );
    }
    ring.0.drain();
    ring.out(10, 130, 150, 32, MarkReason::Commit);
    let ring_path = ring.write_hprof(&dir, "ring-gap");
    let ring_report = post_release(&ring_path, None, 20).unwrap();
    assert_disjoint_invariants(&ring_report);
    assert_eq!(ring_report.observed_sent, 0);
    assert_eq!(ring_report.requests[0].status, "post_release_mark_gap");

    // Truncated stream (missing END) fails closed with unknown_coverage.
    let mut trunc = Fixture::new(64 * 1024);
    trunc.req(20, 10, 40);
    trunc.link(45, (Entity::Request, 20), (Entity::Reply, 20));
    trunc.out(20, 45, 70, 32, MarkReason::Commit);
    let mut trunc_bytes = trunc.0.finish();
    trunc_bytes.truncate(trunc_bytes.len() - (HEADER_BYTES + 3 * 8));
    let trunc_path = write_bytes(&dir, "trunc", trunc_bytes);
    let trunc_report = post_release(&trunc_path, None, 20).unwrap();
    assert_disjoint_invariants(&trunc_report);
    assert_eq!(trunc_report.observed_sent, 0);
    assert_eq!(
        trunc_report.unknown_by_reason.get("unknown_coverage"),
        Some(&1)
    );
}

#[test]
fn steady_window_filtering_arrival_unknown_and_cyclic_reply_links_stay_exact() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = Fixture::new(64 * 1024);

    f.req(1, 50, 90);
    f.mark(1, 95, Stage::FrontAdmit, Edge::Begin, (Entity::Request, 2));
    f.req(2, 120, 170);
    f.link(175, (Entity::Request, 1), (Entity::Reply, 50));
    f.link(175, (Entity::Request, 2), (Entity::Reply, 50));
    f.link(176, (Entity::Reply, 50), (Entity::Reply, 51));
    f.link(176, (Entity::Reply, 51), (Entity::Reply, 50));
    f.out(50, 180, 240, 64, MarkReason::Commit);
    f.write(51, 200, 230, 64, MarkReason::Commit);

    let path = f.write_hprof(&dir, "window-and-cycle");
    let report = post_release(&path, Some((100, 200)), 20).unwrap();
    assert_disjoint_invariants(&report);

    assert_eq!(report.window_ns, Some((100, 200)));
    assert_eq!(report.requests_total, 1);
    assert_eq!(report.observed_sent, 1);
    assert_eq!(report.arrival_unknown, 1);
    assert_eq!(report.observed_with_arrival, 0);
    assert_eq!(report.reply_units.batched_replies, 1);
    assert_eq!(report.reply_units.batched_requests, 1);
    assert_eq!(report.reply_units.coalesced_write_replies, 1);
    let row = &report.requests[0];
    assert_eq!(row.request_id, 2);
    assert_eq!(row.reply_width, Some(2));
    assert_eq!(row.arrival_status, "unknown");
    assert_eq!(row.arrival_ns, None);
    assert_eq!(row.total_server_ns, None);
    assert_eq!(row.post_release_socket_write_ns, Some(30));
    assert_eq!(row.post_release_output_queue_ns, Some(30));
    assert_eq!(row.post_release_residual_ns, Some(10));
    assert_eq!(row.post_release_ns, Some(70));
    assert_eq!(row.head_to_sent_ns, Some(120));
}
