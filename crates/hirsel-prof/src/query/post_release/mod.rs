mod report;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use rusqlite::Connection;
use serde_json::Value;

pub use report::{
    ArrivalTotalsNs, DisjointTotalsNs, LatencySummaryNs, PostReleaseReport, ReplyUnitSummary,
    RequestPostReleaseRow,
};

use crate::profile::{Profile, Result, Timestamp, Unsigned};

struct StageRow {
    id: i64,
    stage: String,
    entity_id: u64,
    start_ns: Option<u64>,
    end_ns: Option<u64>,
    reason: Option<String>,
    boundary: Option<String>,
}

#[derive(Default)]
struct InRequestSpans {
    queue_ns: u64,
    service_ns: u64,
    durable_release_ns: u64,
    in_request_residual_ns: u64,
    spans: u64,
}

impl InRequestSpans {
    fn total(&self) -> Result<u64> {
        checked_sum(&[
            self.queue_ns,
            self.service_ns,
            self.durable_release_ns,
            self.in_request_residual_ns,
        ])
    }
}

struct PostReleaseSplit {
    serve_ns: u64,
    output_queue_ns: u64,
    socket_write_ns: u64,
    write_wait_ns: u64,
    residual_ns: u64,
    chunk_ids: Vec<i64>,
}

#[derive(Default)]
struct ArrivalSplit {
    socket_read_ns: Option<u64>,
    front_admit_ns: Option<u64>,
    serve_ns: Option<u64>,
    residual_ns: u64,
    total_ns: u64,
}

fn checked_add(acc: &mut u64, delta: u64) -> Result<()> {
    *acc = acc
        .checked_add(delta)
        .ok_or("post-release latency sum exceeds u64")?;
    Ok(())
}

fn checked_sum(values: &[u64]) -> Result<u64> {
    let mut total = 0u64;
    for &value in values {
        checked_add(&mut total, value)?;
    }
    Ok(total)
}

pub fn post_release(
    path: &Path,
    window_ns: Option<(u64, u64)>,
    limit: usize,
) -> Result<PostReleaseReport> {
    if limit == 0 {
        return Err("--limit must be positive".into());
    }
    let profile = Profile::open(path)?;
    analyze(profile.connection(), window_ns, limit)
}

pub(crate) fn query_json(
    db: &Connection,
    window_ns: Option<(u64, u64)>,
    limit: usize,
) -> Result<Value> {
    Ok(analyze(db, window_ns, limit)?.to_json())
}

fn coverage_complete(db: &Connection) -> Result<bool> {
    let trace_complete: i64 = db.query_row(
        "SELECT coalesce((SELECT value FROM run_meta WHERE key = 'runtime_trace_complete'), 0)",
        [],
        |r| r.get(0),
    )?;
    let has_workers_expected: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM run_meta WHERE key = 'runtime_workers_expected')",
        [],
        |r| r.get(0),
    )?;
    let has_stream_or_footer_loss: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM loss_ledger WHERE source IN ('stream', 'footer'))",
        [],
        |r| r.get(0),
    )?;
    Ok(trace_complete == 1 && has_workers_expected && !has_stream_or_footer_loss)
}

fn load_gaps(db: &Connection, category: &str) -> Result<Vec<(u64, u64)>> {
    let mut stmt = db.prepare(
        "SELECT first_ns, last_ns FROM runtime_gap WHERE category = ?1 ORDER BY first_ns, last_ns",
    )?;
    let mut rows = stmt.query([category])?;
    let mut gaps = Vec::new();
    while let Some(row) = rows.next()? {
        let Timestamp(first) = row.get(0)?;
        let Timestamp(last) = row.get(1)?;
        gaps.push((first, last));
    }
    Ok(gaps)
}

fn load_stage_rows(db: &Connection, sql: &str) -> Result<Vec<StageRow>> {
    let mut stmt = db.prepare(sql)?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(StageRow {
            id: row.get(0)?,
            stage: row.get(1)?,
            entity_id: row.get::<_, Unsigned>(2)?.0,
            start_ns: row.get::<_, Option<Timestamp>>(3)?.map(|Timestamp(v)| v),
            end_ns: row.get::<_, Option<Timestamp>>(4)?.map(|Timestamp(v)| v),
            reason: row.get(5)?,
            boundary: row.get(6)?,
        });
    }
    Ok(out)
}

fn load_links(db: &Connection, member_kind: &str) -> Result<HashMap<u64, Vec<u64>>> {
    let mut stmt = db.prepare(
        "SELECT member_id, container_id FROM entity_link
         WHERE member_kind = ?1 AND container_kind = 'reply'
         ORDER BY member_id, container_id",
    )?;
    let mut rows = stmt.query([member_kind])?;
    let mut map: HashMap<u64, Vec<u64>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let Unsigned(member) = row.get(0)?;
        let Unsigned(container) = row.get(1)?;
        map.entry(member).or_default().push(container);
    }
    Ok(map)
}

fn load_in_request_spans(
    db: &Connection,
    cohort: &HashMap<u64, u64>,
) -> Result<HashMap<u64, InRequestSpans>> {
    let mut stmt = db.prepare("SELECT request_id, stage, duration_ns FROM request_stage_span")?;
    let mut rows = stmt.query([])?;
    let mut out: HashMap<u64, InRequestSpans> = HashMap::new();
    while let Some(row) = rows.next()? {
        let Unsigned(request_id) = row.get(0)?;
        if !cohort.contains_key(&request_id) {
            continue;
        }
        let stage: String = row.get(1)?;
        let Unsigned(duration) = row.get(2)?;
        let entry = out.entry(request_id).or_default();
        entry.spans += 1;
        match stage.as_str() {
            "head_queue" => checked_add(&mut entry.queue_ns, duration)?,
            "head_run" | "store" | "cut" | "cut_wait" | "serve" => {
                checked_add(&mut entry.service_ns, duration)?
            }
            "seal_wait" | "seal" | "log_issue" | "log_sync" | "release_wait"
            | "durable_release" => checked_add(&mut entry.durable_release_ns, duration)?,
            _ => checked_add(&mut entry.in_request_residual_ns, duration)?,
        }
    }
    Ok(out)
}

fn in_window(row: &StageRow, window_ns: Option<(u64, u64)>) -> bool {
    let Some((lo, hi)) = window_ns else {
        return true;
    };
    let Some(anchor) = row.start_ns.or(row.end_ns) else {
        return false;
    };
    anchor >= lo && anchor < hi
}

fn transitive_reply_entities(
    root: u64,
    reply_containers: &HashMap<u64, Vec<u64>>,
) -> (Vec<u64>, bool) {
    let mut entities = vec![root];
    let mut seen = BTreeSet::new();
    seen.insert(root);
    let mut index = 0;
    while index < entities.len() {
        let current = entities[index];
        if let Some(containers) = reply_containers.get(&current) {
            for &container in containers {
                if seen.insert(container) {
                    entities.push(container);
                }
            }
        }
        index += 1;
    }
    let coalesced = entities.len() > 1;
    (entities, coalesced)
}

fn overlaps_interval(start: u64, end: u64, lo: u64, hi: u64) -> bool {
    (start < hi && end > lo) || (start == end && start >= lo && end <= hi)
}

fn boundary_may_overlap(row: &StageRow, lo: u64, hi: u64) -> bool {
    row.start_ns.is_none_or(|start| start <= hi) && row.end_ns.is_none_or(|end| end >= lo)
}

fn partition_post_release(
    lo: u64,
    hi: u64,
    output: (u64, u64),
    socket_writes: &[(i64, u64, u64)],
    serves: &[(u64, u64)],
) -> Result<PostReleaseSplit> {
    let chunk_ids: Vec<i64> = socket_writes.iter().map(|&(id, _, _)| id).collect();
    let mut write_spans: Vec<(u64, u64)> = socket_writes
        .iter()
        .map(|&(_, s, e)| (s.max(lo), e.min(hi)))
        .collect();
    write_spans.sort_unstable();
    let write_wait_bounds = if write_spans.len() >= 2 {
        let first_end = write_spans.iter().map(|&(_, e)| e).min().unwrap_or(hi);
        let last_start = write_spans.iter().map(|&(s, _)| s).max().unwrap_or(lo);
        (first_end < last_start).then_some((first_end, last_start))
    } else {
        None
    };
    let mut points = vec![lo, hi];
    let (out_lo, out_hi) = (output.0.max(lo), output.1.min(hi));
    if out_lo < out_hi {
        points.push(out_lo);
        points.push(out_hi);
    }
    for &(s, e) in &write_spans {
        if s < e {
            points.push(s);
            points.push(e);
        }
    }
    for &(s, e) in serves {
        let (cs, ce) = (s.max(lo), e.min(hi));
        if cs < ce {
            points.push(cs);
            points.push(ce);
        }
    }
    if let Some((wait_lo, wait_hi)) = write_wait_bounds {
        points.push(wait_lo);
        points.push(wait_hi);
    }
    points.sort_unstable();
    points.dedup();
    let mut split = PostReleaseSplit {
        serve_ns: 0,
        output_queue_ns: 0,
        socket_write_ns: 0,
        write_wait_ns: 0,
        residual_ns: 0,
        chunk_ids,
    };
    for pair in points.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let len = end - start;
        if write_spans.iter().any(|&(s, e)| s <= start && end <= e) {
            checked_add(&mut split.socket_write_ns, len)?;
        } else if serves
            .iter()
            .any(|&(s, e)| s.max(lo) <= start && end <= e.min(hi))
        {
            checked_add(&mut split.serve_ns, len)?;
        } else if out_lo <= start && end <= out_hi {
            if let Some((wait_lo, wait_hi)) = write_wait_bounds
                && start >= wait_lo
                && end <= wait_hi
            {
                checked_add(&mut split.write_wait_ns, len)?;
            } else {
                checked_add(&mut split.output_queue_ns, len)?;
            }
        } else {
            checked_add(&mut split.residual_ns, len)?;
        }
    }
    let total = checked_sum(&[
        split.serve_ns,
        split.output_queue_ns,
        split.socket_write_ns,
        split.write_wait_ns,
        split.residual_ns,
    ])?;
    if total != hi - lo {
        return Err("post-release disjoint accounting invariant violated".into());
    }
    Ok(split)
}

fn evaluate_arrival(
    req_start: u64,
    pre_rows: &[&StageRow],
    mark_gaps: &[(u64, u64)],
) -> Result<(&'static str, Option<ArrivalSplit>)> {
    let mut split = ArrivalSplit::default();
    let mut relevant = Vec::new();
    for &row in pre_rows {
        if row.boundary.is_some() {
            if row.start_ns.is_none_or(|start| start <= req_start) {
                return Ok(("unknown", None));
            }
            continue;
        }
        let (Some(start), Some(end)) = (row.start_ns, row.end_ns) else {
            return Ok(("unknown", None));
        };
        if start < req_start {
            match row.stage.as_str() {
                "socket_read" => split.socket_read_ns = Some(0),
                "front_admit" => split.front_admit_ns = Some(0),
                "serve" => split.serve_ns = Some(0),
                _ => continue,
            }
            relevant.push((row.stage.as_str(), start, end));
        }
    }
    if relevant.is_empty() {
        return Ok(("unobserved", None));
    }
    let Some(admit_start) = relevant.iter().map(|&(_, s, _)| s).min() else {
        return Ok(("unobserved", None));
    };
    if mark_gaps
        .iter()
        .any(|&(first, last)| first <= req_start && last >= admit_start)
    {
        return Ok(("unknown", None));
    }
    let lo = admit_start;
    let hi = req_start;
    let mut points = vec![lo, hi];
    for &(_, s, e) in &relevant {
        let (cs, ce) = (s.max(lo), e.min(hi));
        if cs < ce {
            points.push(cs);
            points.push(ce);
        }
    }
    points.sort_unstable();
    points.dedup();
    split.total_ns = hi - lo;
    for pair in points.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let len = end - start;
        let owner = relevant
            .iter()
            .filter(|&&(_, s, e)| s.max(lo) <= start && end <= e.min(hi))
            .max_by_key(|&&(stage, s, e)| (s, std::cmp::Reverse(e), stage))
            .map(|&(stage, _, _)| stage);
        match owner {
            Some("socket_read") => checked_add(split.socket_read_ns.get_or_insert(0), len)?,
            Some("front_admit") => checked_add(split.front_admit_ns.get_or_insert(0), len)?,
            Some("serve") => checked_add(split.serve_ns.get_or_insert(0), len)?,
            _ => checked_add(&mut split.residual_ns, len)?,
        }
    }
    let sum = checked_sum(&[
        split.socket_read_ns.unwrap_or_default(),
        split.front_admit_ns.unwrap_or_default(),
        split.serve_ns.unwrap_or_default(),
        split.residual_ns,
    ])?;
    if sum != split.total_ns {
        return Err("arrival disjoint accounting invariant violated".into());
    }
    Ok(("observed", Some(split)))
}

fn union_busy_ns(spans: &mut [(u64, u64)]) -> Result<u64> {
    spans.sort_unstable();
    let mut busy = 0u64;
    let mut current: Option<(u64, u64)> = None;
    for &(start, end) in spans.iter() {
        match &mut current {
            Some((_, hi)) if start <= *hi => *hi = (*hi).max(end),
            _ => {
                if let Some((lo, hi)) = current.replace((start, end)) {
                    checked_add(&mut busy, hi - lo)?;
                }
            }
        }
    }
    if let Some((lo, hi)) = current {
        checked_add(&mut busy, hi - lo)?;
    }
    Ok(busy)
}

fn summarize_latency(samples: &mut [u64], total_population: u64) -> LatencySummaryNs {
    if samples.is_empty() {
        return LatencySummaryNs::default();
    }
    samples.sort_unstable();
    let observed = samples.len() as u64;
    let percentile = |p: u64| -> Option<u64> {
        let rank = (p * total_population + 99) / 100;
        (rank >= 1 && rank <= observed).then(|| samples[(rank - 1) as usize])
    };
    let sum: u128 = samples.iter().map(|&v| u128::from(v)).sum();
    LatencySummaryNs {
        p50_ns: percentile(50),
        p95_ns: percentile(95),
        p99_ns: percentile(99),
        max_ns: samples.last().copied(),
        mean_ns: Some(sum as f64 / observed as f64),
    }
}

fn request_boundary_reason(boundary: &str) -> &'static str {
    match boundary {
        "open" => "request_open",
        "reopened" => "request_reopened",
        "missing_begin" => "request_missing_begin",
        "gap" => "request_gap",
        _ => "request_boundary",
    }
}

fn output_boundary_reason(boundary: &str) -> &'static str {
    match boundary {
        "open" => "output_open",
        "reopened" => "output_reopened",
        "missing_begin" => "output_missing_begin",
        "gap" => "output_gap",
        _ => "output_boundary",
    }
}

fn unknown_row(
    request_id: u64,
    reason: &str,
    reply_id: Option<u64>,
    in_req: Option<&InRequestSpans>,
    request_ns: Option<u64>,
) -> RequestPostReleaseRow {
    RequestPostReleaseRow {
        request_id,
        status: reason.to_owned(),
        reply_id,
        reply_width: None,
        socket_write_chunks: None,
        arrival_status: "unknown",
        arrival_ns: None,
        socket_read_ns: None,
        front_admit_ns: None,
        arrival_serve_ns: None,
        arrival_residual_ns: None,
        queue_ns: in_req.map(|s| s.queue_ns),
        service_ns: in_req.map(|s| s.service_ns),
        durable_release_ns: in_req.map(|s| s.durable_release_ns),
        in_request_residual_ns: in_req.map(|s| s.in_request_residual_ns),
        request_ns,
        post_release_serve_ns: None,
        post_release_output_queue_ns: None,
        post_release_socket_write_ns: None,
        post_release_write_wait_ns: None,
        post_release_residual_ns: None,
        post_release_ns: None,
        head_to_sent_ns: None,
        total_server_ns: None,
    }
}

pub(crate) fn analyze(
    db: &Connection,
    window_ns: Option<(u64, u64)>,
    limit: usize,
) -> Result<PostReleaseReport> {
    let all_requests = load_stage_rows(
        db,
        "SELECT id, stage, entity_id, start_ns, end_ns, reason, boundary
         FROM stage_interval
         WHERE stage = 'request' AND entity_kind = 'request'
         ORDER BY entity_id, id",
    )?;
    let mut request_uses: HashMap<u64, u64> = HashMap::new();
    for row in &all_requests {
        *request_uses.entry(row.entity_id).or_default() += 1;
    }
    let cohort_rows: Vec<&StageRow> = all_requests
        .iter()
        .filter(|row| in_window(row, window_ns))
        .collect();
    let mut cohort_ids: HashMap<u64, u64> = HashMap::new();
    for row in &cohort_rows {
        *cohort_ids.entry(row.entity_id).or_default() += 1;
    }
    let coverage_ok = coverage_complete(db)?;
    let link_gaps = load_gaps(db, "link")?;
    let mark_gaps = load_gaps(db, "mark")?;
    let req_to_replies = load_links(db, "request")?;
    let mut reply_linked_width: HashMap<u64, u64> = HashMap::new();
    for replies in req_to_replies.values() {
        for &reply_id in replies {
            *reply_linked_width.entry(reply_id).or_default() += 1;
        }
    }
    let reply_to_containers = load_links(db, "reply")?;
    let in_request_spans = load_in_request_spans(db, &cohort_ids)?;
    let request_extra_rows = load_stage_rows(
        db,
        "SELECT id, stage, entity_id, start_ns, end_ns, reason, boundary
         FROM stage_interval
         WHERE entity_kind = 'request' AND stage IN ('socket_read', 'front_admit', 'serve')
         ORDER BY entity_id, start_ns, id",
    )?;
    let mut request_extras: HashMap<u64, Vec<&StageRow>> = HashMap::new();
    for row in &request_extra_rows {
        request_extras.entry(row.entity_id).or_default().push(row);
    }
    let reply_stage_rows = load_stage_rows(
        db,
        "SELECT id, stage, entity_id, start_ns, end_ns, reason, boundary
         FROM stage_interval
         WHERE entity_kind = 'reply' AND stage IN ('output', 'socket_write', 'serve')
         ORDER BY entity_id, start_ns, id",
    )?;
    let mut reply_outputs: HashMap<u64, Vec<&StageRow>> = HashMap::new();
    let mut reply_post_stages: HashMap<u64, Vec<&StageRow>> = HashMap::new();
    let mut socket_write_by_id: HashMap<i64, (u64, u64)> = HashMap::new();
    for row in &reply_stage_rows {
        if row.stage == "output" {
            reply_outputs.entry(row.entity_id).or_default().push(row);
        } else {
            reply_post_stages
                .entry(row.entity_id)
                .or_default()
                .push(row);
            if row.stage == "socket_write"
                && row.boundary.is_none()
                && let (Some(start), Some(end)) = (row.start_ns, row.end_ns)
            {
                socket_write_by_id.insert(row.id, (start, end));
            }
        }
    }

    let mut observed_sent = 0u64;
    let mut unknown_requests = 0u64;
    let mut unknown_by_reason: BTreeMap<String, u64> = BTreeMap::new();
    let mut observed_with_arrival = 0u64;
    let mut observed_socket_read = 0;
    let mut observed_front_admit = 0;
    let mut observed_arrival_serve = 0;
    let mut arrival_unobserved = 0u64;
    let mut arrival_unknown = 0u64;
    let mut totals_ns = DisjointTotalsNs::default();
    let mut arrival_totals_ns = ArrivalTotalsNs::default();
    let mut post_release_samples = Vec::new();
    let mut head_to_sent_samples = Vec::new();
    let mut sample_rows = Vec::new();
    let mut truncated = false;
    let mut observed_reply_request_counts: HashMap<u64, u64> = HashMap::new();
    let mut observed_output_spans: HashMap<i64, (u64, u64)> = HashMap::new();
    let mut observed_write_spans: HashMap<i64, (u64, u64)> = HashMap::new();
    let mut coalesced_replies: BTreeSet<u64> = BTreeSet::new();
    let mut partial_write_replies: BTreeSet<u64> = BTreeSet::new();
    let mut partial_write_requests = 0u64;

    let mut push_row = |row: RequestPostReleaseRow| {
        if sample_rows.len() < limit {
            sample_rows.push(row);
        } else {
            truncated = true;
        }
    };

    let zero_spans = InRequestSpans::default();
    for req in &cohort_rows {
        let uses = request_uses.get(&req.entity_id).copied().unwrap_or(0);
        let valid_in_req =
            req.boundary.is_none() && uses == 1 && req.start_ns.is_some() && req.end_ns.is_some();
        let req_dur = if valid_in_req {
            Some(req.end_ns.unwrap_or(0) - req.start_ns.unwrap_or(0))
        } else {
            None
        };
        let in_req = if valid_in_req {
            match in_request_spans.get(&req.entity_id) {
                Some(spans)
                    if spans.total().ok() == req_dur && (spans.spans > 0 || req_dur == Some(0)) =>
                {
                    Some(spans)
                }
                None if req_dur == Some(0) => Some(&zero_spans),
                _ => None,
            }
        } else {
            None
        };
        let mut fail = |reason: &str, reply_id: Option<u64>| {
            unknown_requests += 1;
            *unknown_by_reason.entry(reason.to_owned()).or_default() += 1;
            push_row(unknown_row(
                req.entity_id,
                reason,
                reply_id,
                in_req,
                req_dur,
            ));
        };

        if !coverage_ok {
            fail("unknown_coverage", None);
            continue;
        }
        if let Some(boundary) = req.boundary.as_deref() {
            fail(request_boundary_reason(boundary), None);
            continue;
        }
        if uses > 1 {
            fail("reused_request_id", None);
            continue;
        }
        match req.reason.as_deref() {
            Some("abandoned") => {
                fail("request_abandoned", None);
                continue;
            }
            Some("refused") => {
                fail("request_refused", None);
                continue;
            }
            Some("rollback") => {
                fail("request_rollback", None);
                continue;
            }
            _ => {}
        }
        let (Some(req_start), Some(req_end)) = (req.start_ns, req.end_ns) else {
            fail("request_boundary", None);
            continue;
        };
        let direct_replies = req_to_replies
            .get(&req.entity_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if direct_replies.is_empty() {
            fail(
                if link_gaps.is_empty() {
                    "missing_reply_link"
                } else {
                    "possible_missing_link"
                },
                None,
            );
            continue;
        }
        if direct_replies.len() > 1 {
            fail("ambiguous_reply_link", None);
            continue;
        }
        let reply_id = direct_replies[0];
        let outputs = reply_outputs
            .get(&reply_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if outputs.is_empty() {
            fail(
                if mark_gaps.iter().any(|&(_, last)| last >= req_end) {
                    "possible_missing_output_mark"
                } else {
                    "missing_output"
                },
                Some(reply_id),
            );
            continue;
        }
        if outputs.len() > 1 {
            fail("reused_reply_id", Some(reply_id));
            continue;
        }
        let out = outputs[0];
        if let Some(boundary) = out.boundary.as_deref() {
            fail(output_boundary_reason(boundary), Some(reply_id));
            continue;
        }
        match out.reason.as_deref() {
            Some("commit") => {}
            Some("abandoned") => {
                fail("reply_abandoned", Some(reply_id));
                continue;
            }
            Some("refused") => {
                fail("reply_refused", Some(reply_id));
                continue;
            }
            Some("rollback") => {
                fail("reply_rollback", Some(reply_id));
                continue;
            }
            _ => {
                fail("output_not_committed", Some(reply_id));
                continue;
            }
        }
        let (Some(out_start), Some(out_end)) = (out.start_ns, out.end_ns) else {
            fail("output_boundary", Some(reply_id));
            continue;
        };
        if out_end < req_end {
            fail("timestamp_inversion", Some(reply_id));
            continue;
        }
        if link_gaps.iter().any(|&(first, _)| first <= out_end) {
            fail("possible_missing_link", Some(reply_id));
            continue;
        }
        if mark_gaps
            .iter()
            .any(|&(first, last)| first <= out_end && last >= req_end)
        {
            fail("post_release_mark_gap", Some(reply_id));
            continue;
        }
        let Some(spans) = in_req else {
            fail("missing_request_spans", Some(reply_id));
            continue;
        };

        let (reply_entities, coalesced) = transitive_reply_entities(reply_id, &reply_to_containers);
        let mut socket_writes = Vec::new();
        let mut post_serves = Vec::new();
        let mut incomplete_post = None;
        for &entity in &reply_entities {
            for &row in reply_post_stages
                .get(&entity)
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                if row.boundary.is_some() {
                    if boundary_may_overlap(row, req_end, out_end) {
                        incomplete_post = Some("incomplete_post_release_interval");
                        break;
                    }
                    continue;
                }
                let (Some(s), Some(e)) = (row.start_ns, row.end_ns) else {
                    incomplete_post = Some("incomplete_post_release_interval");
                    break;
                };
                if !overlaps_interval(s, e, req_end, out_end) {
                    continue;
                }
                if row.stage == "socket_write" {
                    if matches!(row.reason.as_deref(), Some("abandoned" | "refused")) {
                        incomplete_post = Some("socket_write_failed");
                        break;
                    }
                    socket_writes.push((row.id, s, e));
                } else if row.stage == "serve" {
                    post_serves.push((s, e));
                }
            }
            if incomplete_post.is_some() {
                break;
            }
        }
        if incomplete_post.is_none() {
            for &row in request_extras
                .get(&req.entity_id)
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                if row.stage != "serve" {
                    continue;
                }
                if row.boundary.is_some() {
                    if row.start_ns.is_some_and(|s| s >= req_end && s <= out_end)
                        || (row.start_ns.is_none()
                            && row.end_ns.is_some_and(|e| e >= req_end && e <= out_end))
                    {
                        incomplete_post = Some("incomplete_post_release_interval");
                        break;
                    }
                    continue;
                }
                if let (Some(s), Some(e)) = (row.start_ns, row.end_ns)
                    && overlaps_interval(s, e, req_end, out_end)
                {
                    post_serves.push((s, e));
                }
            }
        }
        if let Some(reason) = incomplete_post {
            fail(reason, Some(reply_id));
            continue;
        }

        let post_split = partition_post_release(
            req_end,
            out_end,
            (out_start, out_end),
            &socket_writes,
            &post_serves,
        )?;
        let request_ns = req_end - req_start;
        let post_release_ns = out_end - req_end;
        let head_to_sent_ns = out_end - req_start;
        let pre_rows = request_extras
            .get(&req.entity_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let (arrival_status, arrival_split) = evaluate_arrival(req_start, pre_rows, &mark_gaps)?;
        let total_server_ns = match &arrival_split {
            Some(arrival) => {
                observed_with_arrival += 1;
                if let Some(ns) = arrival.socket_read_ns {
                    observed_socket_read += 1;
                    checked_add(&mut arrival_totals_ns.socket_read_ns, ns)?;
                }
                if let Some(ns) = arrival.front_admit_ns {
                    observed_front_admit += 1;
                    checked_add(&mut arrival_totals_ns.front_admit_ns, ns)?;
                }
                if let Some(ns) = arrival.serve_ns {
                    observed_arrival_serve += 1;
                    checked_add(&mut arrival_totals_ns.serve_ns, ns)?;
                }
                checked_add(&mut arrival_totals_ns.residual_ns, arrival.residual_ns)?;
                checked_add(&mut arrival_totals_ns.arrival_ns, arrival.total_ns)?;
                checked_add(&mut arrival_totals_ns.request_ns, request_ns)?;
                checked_add(&mut arrival_totals_ns.post_release_ns, post_release_ns)?;
                let full = checked_sum(&[arrival.total_ns, request_ns, post_release_ns])?;
                checked_add(&mut arrival_totals_ns.total_server_ns, full)?;
                Some(full)
            }
            None => {
                if arrival_status == "unobserved" {
                    arrival_unobserved += 1;
                } else {
                    arrival_unknown += 1;
                }
                None
            }
        };

        observed_sent += 1;
        checked_add(&mut totals_ns.queue_ns, spans.queue_ns)?;
        checked_add(&mut totals_ns.service_ns, spans.service_ns)?;
        checked_add(&mut totals_ns.durable_release_ns, spans.durable_release_ns)?;
        checked_add(
            &mut totals_ns.in_request_residual_ns,
            spans.in_request_residual_ns,
        )?;
        checked_add(&mut totals_ns.request_ns, request_ns)?;
        checked_add(&mut totals_ns.post_release_serve_ns, post_split.serve_ns)?;
        checked_add(
            &mut totals_ns.post_release_output_queue_ns,
            post_split.output_queue_ns,
        )?;
        checked_add(
            &mut totals_ns.post_release_socket_write_ns,
            post_split.socket_write_ns,
        )?;
        checked_add(
            &mut totals_ns.post_release_write_wait_ns,
            post_split.write_wait_ns,
        )?;
        checked_add(
            &mut totals_ns.post_release_residual_ns,
            post_split.residual_ns,
        )?;
        checked_add(&mut totals_ns.post_release_ns, post_release_ns)?;
        checked_add(&mut totals_ns.head_to_sent_ns, head_to_sent_ns)?;

        post_release_samples.push(post_release_ns);
        head_to_sent_samples.push(head_to_sent_ns);
        *observed_reply_request_counts.entry(reply_id).or_default() += 1;
        observed_output_spans.insert(out.id, (out_start, out_end));
        if coalesced {
            coalesced_replies.insert(reply_id);
        }
        let chunk_count = post_split.chunk_ids.len() as u64;
        if chunk_count >= 2 {
            partial_write_replies.insert(reply_id);
            partial_write_requests += 1;
        }
        for chunk_id in post_split.chunk_ids {
            if let Some(&span) = socket_write_by_id.get(&chunk_id) {
                observed_write_spans.insert(chunk_id, span);
            }
        }
        push_row(RequestPostReleaseRow {
            request_id: req.entity_id,
            status: "observed".to_owned(),
            reply_id: Some(reply_id),
            reply_width: reply_linked_width.get(&reply_id).copied(),
            socket_write_chunks: Some(chunk_count),
            arrival_status,
            arrival_ns: arrival_split.as_ref().map(|a| a.total_ns),
            socket_read_ns: arrival_split.as_ref().and_then(|a| a.socket_read_ns),
            front_admit_ns: arrival_split.as_ref().and_then(|a| a.front_admit_ns),
            arrival_serve_ns: arrival_split.as_ref().and_then(|a| a.serve_ns),
            arrival_residual_ns: arrival_split.as_ref().map(|a| a.residual_ns),
            queue_ns: Some(spans.queue_ns),
            service_ns: Some(spans.service_ns),
            durable_release_ns: Some(spans.durable_release_ns),
            in_request_residual_ns: Some(spans.in_request_residual_ns),
            request_ns: Some(request_ns),
            post_release_serve_ns: Some(post_split.serve_ns),
            post_release_output_queue_ns: Some(post_split.output_queue_ns),
            post_release_socket_write_ns: Some(post_split.socket_write_ns),
            post_release_write_wait_ns: Some(post_split.write_wait_ns),
            post_release_residual_ns: Some(post_split.residual_ns),
            post_release_ns: Some(post_release_ns),
            head_to_sent_ns: Some(head_to_sent_ns),
            total_server_ns,
        });
    }

    let requests_total = cohort_rows.len() as u64;
    let mut batched_replies = 0u64;
    let mut batched_requests = 0u64;
    for (&reply_id, &observed_count) in &observed_reply_request_counts {
        if reply_linked_width.get(&reply_id).copied().unwrap_or(0) >= 2 {
            batched_replies += 1;
            batched_requests += observed_count;
        }
    }
    let mut out_spans: Vec<(u64, u64)> = observed_output_spans.into_values().collect();
    let mut write_spans: Vec<(u64, u64)> = observed_write_spans.into_values().collect();
    let reply_units = ReplyUnitSummary {
        observed_replies: observed_reply_request_counts.len() as u64,
        batched_replies,
        batched_requests,
        coalesced_write_replies: coalesced_replies.len() as u64,
        partial_write_replies: partial_write_replies.len() as u64,
        partial_write_requests,
        socket_write_chunks: write_spans.len() as u64,
        unique_output_busy_ns: union_busy_ns(&mut out_spans)?,
        unique_socket_write_busy_ns: union_busy_ns(&mut write_spans)?,
    };

    Ok(PostReleaseReport {
        window_ns,
        requests_total,
        observed_sent,
        unknown_requests,
        unknown_by_reason,
        observed_with_arrival,
        observed_socket_read,
        observed_front_admit,
        observed_arrival_serve,
        arrival_unobserved,
        arrival_unknown,
        totals_ns,
        arrival_totals_ns,
        post_release_latency_ns: summarize_latency(&mut post_release_samples, requests_total),
        head_to_sent_latency_ns: summarize_latency(&mut head_to_sent_samples, requests_total),
        reply_units,
        limit,
        truncated,
        requests: sample_rows,
    })
}

#[cfg(test)]
mod tests;
