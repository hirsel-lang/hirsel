mod report;

use hirsel_core_ids::encoding::{encode_fixed, read_fixed, write_fixed_vec};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::Connection;
use serde_json::Value;

pub use report::{
    ArrivalTotalsNs, DisjointTotalsNs, LatencySummaryNs, PostReleaseReport, ReplyUnitSummary,
    RequestPostReleaseRow,
};

use crate::profile::{Profile, Result, Timestamp, Unsigned};

#[derive(serde::Serialize)]
struct StageRow {
    id: i64,
    stage: String,
    entity_id: u64,
    start_ns: Option<u64>,
    end_ns: Option<u64>,
    reason: Option<String>,
    boundary: Option<String>,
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

fn in_window(row: &StageRow, window_ns: Option<(u64, u64)>) -> bool {
    let Some((lo, hi)) = window_ns else {
        return true;
    };
    let Some(anchor) = row.start_ns.or(row.end_ns) else {
        return false;
    };
    anchor >= lo && anchor < hi
}

fn links(db: &Connection, member_kind: &str) -> Result<Vec<(u64, u64)>> {
    let mut stmt = db.prepare(
        "SELECT member_id, container_id FROM entity_link
         WHERE member_kind = ?1 AND container_kind = 'reply'
         ORDER BY member_id, container_id",
    )?;
    let rows = stmt.query_map([member_kind], |row| {
        Ok((row.get::<_, Unsigned>(0)?.0, row.get::<_, Unsigned>(1)?.0))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
    let mut cohort = HashSet::new();
    let mut requests = Vec::new();
    for req in all_requests {
        if in_window(&req, window_ns) {
            let uses = request_uses[&req.entity_id];
            cohort.insert(req.entity_id);
            requests.push((uses, req));
        }
    }
    let mut input = encode_fixed(&(
        window_ns,
        limit,
        coverage_complete(db)?,
        load_gaps(db, "link")?,
        load_gaps(db, "mark")?,
    ))?;
    for kind in ["request", "reply"] {
        write_fixed_vec(&mut input, &links(db, kind)?)?;
    }
    let mut stmt = db.prepare("SELECT request_id, stage, duration_ns FROM request_stage_span")?;
    let mut rows = stmt.query([])?;
    let mut spans = Vec::new();
    while let Some(row) = rows.next()? {
        let Unsigned(id) = row.get(0)?;
        if cohort.contains(&id) {
            spans.push((id, row.get::<_, String>(1)?, row.get::<_, Unsigned>(2)?.0));
        }
    }
    write_fixed_vec(&mut input, &spans)?;
    drop(spans);
    drop(cohort);
    drop(request_uses);
    write_fixed_vec(
        &mut input,
        &load_stage_rows(
            db,
            "SELECT id, stage, entity_id, start_ns, end_ns, reason, boundary
         FROM stage_interval
         WHERE entity_kind = 'request' AND stage IN ('socket_read', 'front_admit', 'serve')
         ORDER BY entity_id, start_ns, id",
        )?,
    )?;
    write_fixed_vec(
        &mut input,
        &load_stage_rows(
            db,
            "SELECT id, stage, entity_id, start_ns, end_ns, reason, boundary
         FROM stage_interval
         WHERE entity_kind = 'reply' AND stage IN ('output', 'socket_write', 'serve')
         ORDER BY entity_id, start_ns, id",
        )?,
    )?;
    write_fixed_vec(&mut input, &requests)?;
    drop(requests);
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.post-release.v1",
        include_bytes!(concat!("../../../post-release.", "ir")),
        include_bytes!(concat!("../../../post-release.", "digest")),
        input,
    )?;
    Ok(read_fixed::<std::result::Result<PostReleaseReport, String>>(&bytes)??)
}

#[cfg(test)]
mod tests;
