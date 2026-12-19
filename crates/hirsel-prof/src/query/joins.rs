use rusqlite::Connection;
use serde_json::{Value, json};

use super::{bounded_limit, select_result, unsigned};
use crate::profile::{Result, Unsigned};

pub(super) fn loss_ledger_quality(
    db: &Connection,
    warnings: &mut Vec<&'static str>,
) -> Result<Option<(u64, u64)>> {
    let mut stmt =
        db.prepare("SELECT source, cause, count FROM loss_ledger ORDER BY source, cause")?;
    let mut entries = 0u64;
    let mut total_loss = 0u64;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let source: String = row.get(0)?;
        let cause: String = row.get(1)?;
        let n = row.get::<_, Unsigned>(2)?.0;
        entries += 1;
        total_loss = total_loss.saturating_add(n);
        let label = match (source.as_str(), cause.as_str()) {
            ("writer", "lost") => Some("lost_runtime_events"),
            ("writer", "evicted") => Some("evicted_runtime_events"),
            ("writer", "omitted") => Some("omitted_runtime_events"),
            ("interval", _) => Some("incomplete_stage_intervals"),
            ("unit", "open") => Some("open_unit_slices"),
            ("unit_time", "open") => Some("open_unit_times"),
            ("footer", "unlocated") => Some("unlocated_runtime_loss"),
            ("stream", "missing_worker") => Some("missing_worker_footers"),
            ("wait", "open") => Some("open_waits"),
            ("stream", "truncated") => Some("incomplete_runtime_trace"),
            _ => None,
        };
        if let Some(label) = label
            && !warnings.contains(&label)
        {
            warnings.push(label);
        }
    }
    Ok((entries != 0).then_some((entries, total_loss)))
}

fn request_latency_summary(db: &Connection) -> Result<(Value, bool)> {
    let (Unsigned(requests), Unsigned(boundary), p50, p95, p99) = db.query_row(
        "WITH req AS (
             SELECT id, duration_ns, boundary FROM stage_interval
             WHERE stage = 'request' AND entity_kind = 'request'
         ),
         counts AS (
             SELECT count(*) FILTER (WHERE boundary IS NULL) AS closed,
                    count(*) FILTER (WHERE boundary IS NOT NULL) AS censored
             FROM req
         ),
         ordered AS (
             SELECT duration_ns,
                    row_number() OVER (ORDER BY duration_ns, id) AS rank,
                    count(*) OVER () AS n
             FROM req WHERE boundary IS NULL
         )
         SELECT counts.closed,
                counts.censored,
                CASE WHEN counts.closed > 0
                      AND (50 * (counts.closed + counts.censored) + 99) / 100 <= counts.closed
                     THEN (SELECT duration_ns FROM ordered WHERE rank = (50 * n + 99) / 100) END,
                CASE WHEN counts.closed > 0
                      AND (95 * (counts.closed + counts.censored) + 99) / 100 <= counts.closed
                     THEN (SELECT duration_ns FROM ordered WHERE rank = (95 * n + 99) / 100) END,
                CASE WHEN counts.closed > 0
                      AND (99 * (counts.closed + counts.censored) + 99) / 100 <= counts.closed
                     THEN (SELECT duration_ns FROM ordered WHERE rank = (99 * n + 99) / 100) END
         FROM counts",
        [],
        |row| {
            Ok((
                row.get::<_, Unsigned>(0)?,
                row.get::<_, Unsigned>(1)?,
                row.get::<_, Option<Unsigned>>(2)?,
                row.get::<_, Option<Unsigned>>(3)?,
                row.get::<_, Option<Unsigned>>(4)?,
            ))
        },
    )?;
    let p99_available = p99.is_some();
    Ok((
        json!({
            "requests": unsigned(requests),
            "boundary_requests": unsigned(boundary),
            "p50_ns": p50.map(|Unsigned(v)| unsigned(v)),
            "p95_ns": p95.map(|Unsigned(v)| unsigned(v)),
            "p99_ns": p99.map(|Unsigned(v)| unsigned(v)),
        }),
        p99_available,
    ))
}

pub(super) fn stages(db: &Connection, quality: &Value, limit: usize) -> Result<Value> {
    let limit_sql = bounded_limit(limit)?;
    let (request_latency, p99_available) = request_latency_summary(db)?;
    let limits = select_result(
        db,
        "SELECT rank, stage, busy_ns, intervals, items, bytes, occupancy, per_item_ns, per_interval_ns
         FROM stage_limit
         ORDER BY rank LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let durations = select_result(
        db,
        "SELECT stage, entity_kind, intervals, items, bytes, total_ns,
                min_ns, p50_ns, p95_ns, p99_ns, max_ns,
                per_item_ns, per_interval_ns, boundary_intervals
         FROM stage_duration
         ORDER BY total_ns DESC, stage, entity_kind LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let tail = if p99_available {
        select_result(
            db,
            "SELECT rank, stage, ns, share, requests
             FROM tail_stage
             ORDER BY rank LIMIT ?1",
            [limit_sql],
            limit,
        )?
    } else {
        json!({
            "columns": ["rank", "stage", "ns", "share", "requests"],
            "rows": [],
            "limit": unsigned(limit as u64),
            "returned_rows": 0,
            "truncated": false,
        })
    };
    let counters = select_result(
        db,
        "SELECT counter, total, per_s, per_request
         FROM counter_rate
         ORDER BY total DESC, counter LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let loss_ledger = select_result(
        db,
        "SELECT source, cause, tid, count, first_ns, last_ns
         FROM loss_ledger
         ORDER BY source, cause, tid LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    Ok(json!({
        "join_window_ns": quality.get("join_window_ns").cloned().unwrap_or(Value::Null),
        "request_latency": request_latency,
        "limits": limits,
        "durations": durations,
        "tail_stages": tail,
        "counters": counters,
        "losses": loss_ledger,
    }))
}

pub(super) fn units(db: &Connection, limit: usize) -> Result<Value> {
    let limit_sql = bounded_limit(limit)?;
    let summary = select_result(
        db,
        "SELECT unit_id, entries, total_ns, running_ns, runnable_ns, blocked_ns,
                blocked_wake_ns, blocked_timer_ns, blocked_vacate_ns, ended
         FROM unit_state_summary
         ORDER BY total_ns DESC, unit_id LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let breakdown = select_result(
        db,
        "SELECT unit_id, state, cause, entries, ns, share, ended
         FROM unit_time_breakdown
         ORDER BY unit_id, ns DESC, state, cause LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let state_slices = select_result(
        db,
        "SELECT unit_id, state, cause, slices, ns, pending_ns, open_slices
         FROM unit_state_breakdown
         ORDER BY unit_id, ns DESC, state, cause LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let loss_ledger = select_result(
        db,
        "SELECT source, cause, tid, count, first_ns, last_ns
         FROM loss_ledger
         ORDER BY source, cause, tid LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    Ok(json!({
        "units": summary,
        "breakdown": breakdown,
        "state_slices": state_slices,
        "losses": loss_ledger,
    }))
}

pub(super) fn losses(db: &Connection, limit: usize) -> Result<Value> {
    let limit_sql = bounded_limit(limit)?;
    let ledger = select_result(
        db,
        "SELECT source, cause, tid, count, first_ns, last_ns
         FROM loss_ledger
         ORDER BY source, cause, tid LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let gaps = select_result(
        db,
        "SELECT id, tid, cause, count, first_ns, last_ns, sequence, category
         FROM runtime_gap
         ORDER BY first_ns, id LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    let footers = select_result(
        db,
        "SELECT stream_id, ordinal, tid, lost, memory_emitted
         FROM runtime_loss_footer
         WHERE lost != 0
         ORDER BY stream_id, ordinal LIMIT ?1",
        [limit_sql],
        limit,
    )?;
    Ok(json!({
        "ledger": ledger,
        "gaps": gaps,
        "footers": footers,
        "workers": select_result(
            db,
            "SELECT * FROM worker_coverage ORDER BY sequence LIMIT ?1",
            [limit_sql],
            limit,
        )?,
    }))
}
