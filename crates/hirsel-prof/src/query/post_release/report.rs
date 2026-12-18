use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::super::unsigned;

const REQUEST_COLUMNS: [&str; 24] = [
    "request_id",
    "status",
    "reply_id",
    "reply_width",
    "socket_write_chunks",
    "arrival_status",
    "arrival_ns",
    "socket_read_ns",
    "front_admit_ns",
    "arrival_serve_ns",
    "arrival_residual_ns",
    "queue_ns",
    "service_ns",
    "durable_release_ns",
    "in_request_residual_ns",
    "request_ns",
    "post_release_serve_ns",
    "post_release_output_queue_ns",
    "post_release_socket_write_ns",
    "post_release_write_wait_ns",
    "post_release_residual_ns",
    "post_release_ns",
    "head_to_sent_ns",
    "total_server_ns",
];

#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct DisjointTotalsNs {
    pub queue_ns: u64,
    pub service_ns: u64,
    pub durable_release_ns: u64,
    pub in_request_residual_ns: u64,
    pub request_ns: u64,
    pub post_release_serve_ns: u64,
    pub post_release_output_queue_ns: u64,
    pub post_release_socket_write_ns: u64,
    pub post_release_write_wait_ns: u64,
    pub post_release_residual_ns: u64,
    pub post_release_ns: u64,
    pub head_to_sent_ns: u64,
}

#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ArrivalTotalsNs {
    pub socket_read_ns: u64,
    pub front_admit_ns: u64,
    pub serve_ns: u64,
    pub residual_ns: u64,
    pub arrival_ns: u64,
    pub request_ns: u64,
    pub post_release_ns: u64,
    pub total_server_ns: u64,
}

#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq)]
pub struct LatencySummaryNs {
    pub p50_ns: Option<u64>,
    pub p95_ns: Option<u64>,
    pub p99_ns: Option<u64>,
    pub max_ns: Option<u64>,
    pub mean_ns: Option<f64>,
}

#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplyUnitSummary {
    pub observed_replies: u64,
    pub batched_replies: u64,
    pub batched_requests: u64,
    pub coalesced_write_replies: u64,
    pub partial_write_replies: u64,
    pub partial_write_requests: u64,
    pub socket_write_chunks: u64,
    pub unique_output_busy_ns: u64,
    pub unique_socket_write_busy_ns: u64,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RequestPostReleaseRow {
    pub request_id: u64,
    pub status: String,
    pub reply_id: Option<u64>,
    pub reply_width: Option<u64>,
    pub socket_write_chunks: Option<u64>,
    #[serde(deserialize_with = "arrival_status")]
    pub arrival_status: ArrivalStatus,
    pub arrival_ns: Option<u64>,
    pub socket_read_ns: Option<u64>,
    pub front_admit_ns: Option<u64>,
    pub arrival_serve_ns: Option<u64>,
    pub arrival_residual_ns: Option<u64>,
    pub queue_ns: Option<u64>,
    pub service_ns: Option<u64>,
    pub durable_release_ns: Option<u64>,
    pub in_request_residual_ns: Option<u64>,
    pub request_ns: Option<u64>,
    pub post_release_serve_ns: Option<u64>,
    pub post_release_output_queue_ns: Option<u64>,
    pub post_release_socket_write_ns: Option<u64>,
    pub post_release_write_wait_ns: Option<u64>,
    pub post_release_residual_ns: Option<u64>,
    pub post_release_ns: Option<u64>,
    pub head_to_sent_ns: Option<u64>,
    pub total_server_ns: Option<u64>,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq)]
pub struct PostReleaseReport {
    pub window_ns: Option<(u64, u64)>,
    pub requests_total: u64,
    pub observed_sent: u64,
    pub unknown_requests: u64,
    pub unknown_by_reason: BTreeMap<String, u64>,
    pub observed_with_arrival: u64,
    pub observed_socket_read: u64,
    pub observed_front_admit: u64,
    pub observed_arrival_serve: u64,
    pub arrival_unobserved: u64,
    pub arrival_unknown: u64,
    pub totals_ns: DisjointTotalsNs,
    pub arrival_totals_ns: ArrivalTotalsNs,
    pub post_release_latency_ns: LatencySummaryNs,
    pub head_to_sent_latency_ns: LatencySummaryNs,
    pub reply_units: ReplyUnitSummary,
    pub limit: usize,
    pub truncated: bool,
    pub requests: Vec<RequestPostReleaseRow>,
}

type ArrivalStatus = &'static str;

fn arrival_status<'de, D: serde::Deserializer<'de>>(input: D) -> Result<&'static str, D::Error> {
    match <u8 as serde::Deserialize>::deserialize(input)? {
        0 => Ok("unknown"),
        1 => Ok("unobserved"),
        2 => Ok("observed"),
        _ => Err(serde::de::Error::custom("invalid arrival coverage")),
    }
}

impl PostReleaseReport {
    pub fn to_json(&self) -> Value {
        let mut unknown_map = Map::new();
        for (reason, &count) in &self.unknown_by_reason {
            unknown_map.insert(reason.clone(), unsigned(count));
        }
        let rows: Vec<Value> = self
            .requests
            .iter()
            .map(|row| {
                json!([
                    unsigned(row.request_id),
                    row.status,
                    row.reply_id.map(unsigned),
                    row.reply_width.map(unsigned),
                    row.socket_write_chunks.map(unsigned),
                    row.arrival_status,
                    row.arrival_ns.map(unsigned),
                    row.socket_read_ns.map(unsigned),
                    row.front_admit_ns.map(unsigned),
                    row.arrival_serve_ns.map(unsigned),
                    row.arrival_residual_ns.map(unsigned),
                    row.queue_ns.map(unsigned),
                    row.service_ns.map(unsigned),
                    row.durable_release_ns.map(unsigned),
                    row.in_request_residual_ns.map(unsigned),
                    row.request_ns.map(unsigned),
                    row.post_release_serve_ns.map(unsigned),
                    row.post_release_output_queue_ns.map(unsigned),
                    row.post_release_socket_write_ns.map(unsigned),
                    row.post_release_write_wait_ns.map(unsigned),
                    row.post_release_residual_ns.map(unsigned),
                    row.post_release_ns.map(unsigned),
                    row.head_to_sent_ns.map(unsigned),
                    row.total_server_ns.map(unsigned),
                ])
            })
            .collect();
        json!({
            "window_ns": self.window_ns.map(|(lo, hi)| json!([unsigned(lo), unsigned(hi)])),
            "requests_total": unsigned(self.requests_total),
            "observed_sent": unsigned(self.observed_sent),
            "unknown_requests": unsigned(self.unknown_requests),
            "unknown_by_reason": unknown_map,
            "observed_with_arrival": unsigned(self.observed_with_arrival),
            "observed_socket_read": unsigned(self.observed_socket_read),
            "observed_front_admit": unsigned(self.observed_front_admit),
            "observed_arrival_serve": unsigned(self.observed_arrival_serve),
            "arrival_unobserved": unsigned(self.arrival_unobserved),
            "arrival_unknown": unsigned(self.arrival_unknown),
            "totals_ns": {
                "queue_ns": unsigned(self.totals_ns.queue_ns),
                "service_ns": unsigned(self.totals_ns.service_ns),
                "durable_release_ns": unsigned(self.totals_ns.durable_release_ns),
                "in_request_residual_ns": unsigned(self.totals_ns.in_request_residual_ns),
                "request_ns": unsigned(self.totals_ns.request_ns),
                "post_release_serve_ns": unsigned(self.totals_ns.post_release_serve_ns),
                "post_release_output_queue_ns": unsigned(self.totals_ns.post_release_output_queue_ns),
                "post_release_socket_write_ns": unsigned(self.totals_ns.post_release_socket_write_ns),
                "post_release_write_wait_ns": unsigned(self.totals_ns.post_release_write_wait_ns),
                "post_release_residual_ns": unsigned(self.totals_ns.post_release_residual_ns),
                "post_release_ns": unsigned(self.totals_ns.post_release_ns),
                "head_to_sent_ns": unsigned(self.totals_ns.head_to_sent_ns),
            },
            "arrival_totals_ns": {
                "socket_read_ns": unsigned(self.arrival_totals_ns.socket_read_ns),
                "front_admit_ns": unsigned(self.arrival_totals_ns.front_admit_ns),
                "serve_ns": unsigned(self.arrival_totals_ns.serve_ns),
                "residual_ns": unsigned(self.arrival_totals_ns.residual_ns),
                "arrival_ns": unsigned(self.arrival_totals_ns.arrival_ns),
                "request_ns": unsigned(self.arrival_totals_ns.request_ns),
                "post_release_ns": unsigned(self.arrival_totals_ns.post_release_ns),
                "total_server_ns": unsigned(self.arrival_totals_ns.total_server_ns),
            },
            "latency_ns": {
                "post_release": latency_json(&self.post_release_latency_ns),
                "head_to_sent": latency_json(&self.head_to_sent_latency_ns),
            },
            "reply_units": {
                "observed_replies": unsigned(self.reply_units.observed_replies),
                "batched_replies": unsigned(self.reply_units.batched_replies),
                "batched_requests": unsigned(self.reply_units.batched_requests),
                "coalesced_write_replies": unsigned(self.reply_units.coalesced_write_replies),
                "partial_write_replies": unsigned(self.reply_units.partial_write_replies),
                "partial_write_requests": unsigned(self.reply_units.partial_write_requests),
                "socket_write_chunks": unsigned(self.reply_units.socket_write_chunks),
                "unique_output_busy_ns": unsigned(self.reply_units.unique_output_busy_ns),
                "unique_socket_write_busy_ns": unsigned(self.reply_units.unique_socket_write_busy_ns),
            },
            "requests": {
                "columns": REQUEST_COLUMNS,
                "rows": rows,
                "limit": unsigned(self.limit as u64),
                "returned_rows": unsigned(self.requests.len() as u64),
                "truncated": self.truncated,
            },
        })
    }
}

fn latency_json(summary: &LatencySummaryNs) -> Value {
    json!({
        "p50_ns": summary.p50_ns.map(unsigned),
        "p95_ns": summary.p95_ns.map(unsigned),
        "p99_ns": summary.p99_ns.map(unsigned),
        "max_ns": summary.max_ns.map(unsigned),
        "mean_ns": summary.mean_ns,
    })
}
