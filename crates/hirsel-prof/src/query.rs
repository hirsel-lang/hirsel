use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Map, Value, json};

use crate::profile::{Result, Unsigned};

const JS_EXACT_U64: u64 = 1 << 53;

pub(crate) fn unsigned(value: u64) -> Value {
    if value > JS_EXACT_U64 {
        Value::String(value.to_string())
    } else {
        Value::from(value)
    }
}

fn value(reference: ValueRef<'_>) -> Result<Value> {
    Ok(match reference {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) if n >= 0 => unsigned(n as u64),
        ValueRef::Integer(n) if n.unsigned_abs() > JS_EXACT_U64 => Value::String(n.to_string()),
        ValueRef::Integer(n) => Value::from(n),
        ValueRef::Real(n) if n.is_finite() => Value::from(n),
        ValueRef::Real(n) => Value::String(n.to_string()),
        ValueRef::Text(text) => Value::String(std::str::from_utf8(text)?.to_owned()),
        ValueRef::Blob(bytes) => {
            use std::fmt::Write as _;
            let mut text = "0x".to_owned();
            for byte in bytes {
                write!(text, "{byte:02x}")?;
            }
            Value::String(text)
        }
    })
}

fn loss_ledger_quality(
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

pub(crate) fn quality(db: &Connection) -> Result<Value> {
    let mut rows = db.prepare("SELECT key,value FROM run_meta ORDER BY key")?;
    let mut rows = rows.query([])?;
    let mut header = Map::new();
    while let Some(row) = rows.next()? {
        header.insert(row.get(0)?, value(row.get_ref(1)?)?);
    }
    let count = |key: &str| -> Result<u64> {
        match header.get(key) {
            Some(Value::String(s)) => Ok(s.parse()?),
            Some(v) => v
                .as_u64()
                .ok_or_else(|| format!("invalid profile counter {key}").into()),
            None => Err(format!("profile is missing counter {key}").into()),
        }
    };
    let total = count("samples_total")?;
    let lost = count("samples_lost")?;
    let unresolved = count("unresolved_samples")?;
    let host = count("host_root_samples")?;
    const TRUNCATION_LIMIT_RECIPROCAL: u64 = 200; // 0.5% of received CPU samples
    let truncated = count("stacks_truncated")?;
    let mut warnings = Vec::new();
    for (warn, label) in [
        (lost != 0, "lost_samples"),
        (
            truncated > total / TRUNCATION_LIMIT_RECIPROCAL,
            "truncated_stacks",
        ),
        (count("unwind_failed")? != 0, "unwind_failures"),
        (unresolved != 0, "unresolved_symbols"),
    ] {
        if warn {
            warnings.push(label);
        }
    }
    if header.get("runtime_events_lost").is_some() && count("runtime_events_lost")? != 0 {
        warnings.push("lost_runtime_events");
    }
    match header.get("cpu_status").and_then(Value::as_str) {
        Some("unavailable") => warnings.push("cpu_sampling_unavailable"),
        Some("partial") => warnings.push("incomplete_cpu_sampling"),
        Some("empty") => warnings.push("no_cpu_samples"),
        _ => {}
    }
    if header.contains_key("cpu_samples_evicted") && count("cpu_samples_evicted")? != 0 {
        warnings.push("evicted_cpu_samples");
    }
    match header.get("kernel_capture").and_then(Value::as_str) {
        Some("unavailable") => warnings.push("kernel_samples_unavailable"),
        Some("enabled") if count("kernel_samples")? == 0 => warnings.push("no_kernel_samples"),
        _ => {}
    }
    if header.get("runtime_trace_complete").is_some() && count("runtime_trace_complete")? == 0 {
        warnings.push("incomplete_runtime_trace");
    }
    if header.get("runtime_unpaired_events").is_some() && count("runtime_unpaired_events")? != 0 {
        warnings.push("unpaired_runtime_events");
    }
    for (field, warning) in [
        ("runtime_workers_pooled", "pooled_writer_detail"),
        ("trigger_tracking_gaps", "incomplete_trigger_tracking"),
    ] {
        if header.contains_key(field) && count(field)? != 0 {
            warnings.push(warning);
        }
    }
    let loss_ledger_summary = loss_ledger_quality(db, &mut warnings)?;
    let has_runtime = header.get("runtime_events").is_some() && count("runtime_events")? != 0;
    if header.contains_key("mem_mode") {
        for (key, label) in [
            ("mem_state_lost", "lost_memory_state"),
            ("mem_unmatched", "unmatched_memory_events"),
            ("mem_stacks_truncated", "truncated_memory_stacks"),
            ("mem_unwind_failed", "memory_unwind_failures"),
        ] {
            if count(key)? != 0 {
                warnings.push(label);
            }
        }
        let exact = count("mem_callsites_exact")? != 0;
        if !exact && header["mem_mode"] == "exact" {
            warnings.push("inexact_memory_callsites");
        }
        header.insert("mem_callsites_exact".into(), json!(exact));
    }
    if let Some((entries, total_loss)) = loss_ledger_summary {
        header.insert("loss_ledger_entries".into(), unsigned(entries));
        header.insert("loss_ledger_total".into(), unsigned(total_loss));
    }
    if let Some(raw) = header.get("perf_buffers") {
        let buffers: Value = serde_json::from_str(raw.as_str().ok_or("invalid perf buffers")?)?;
        if lost != 0 {
            header.insert("perf_loss_advice".into(), json!(
                "Loss counts kernel records, which can include metadata. Try fewer --pmu events or a lower host.prof.cpu_hz. Check available memory and the perf locked-memory allowance. Smaller host.prof.stack_bytes can truncate stacks. Check stacks_truncated and unwind_failed."
            ));
        }
        header.insert("perf_buffers".into(), buffers);
    }
    let received_and_lost = total as f64 + lost as f64;
    let lost_fraction = (received_and_lost > 0.0).then(|| lost as f64 / received_and_lost);
    if header.contains_key("runtime_events_retained") {
        header.entry("retained_first_ns").or_insert(Value::Null);
        header.entry("retained_last_ns").or_insert(Value::Null);
    }
    header.entry("sidecar_sha256").or_insert(Value::Null);
    header.insert("lost_fraction".into(), json!(lost_fraction));
    header.insert(
        "unresolved_fraction".into(),
        fraction(unresolved, total, 1.0),
    );
    header.insert("unresolved_pct".into(), fraction(unresolved, total, 100.0));
    header.insert("host_stack_share".into(), fraction(host, total, 1.0));
    header.insert(
        "verdict".into(),
        json!(if total == 0 && !has_runtime && warnings.is_empty() {
            "empty"
        } else if warnings.is_empty() {
            "healthy"
        } else {
            "degraded"
        }),
    );
    header.insert("warnings".into(), json!(warnings));
    Ok(Value::Object(header))
}

fn fraction(numerator: u64, denominator: u64, multiplier: f64) -> Value {
    if denominator == 0 {
        Value::Null
    } else {
        json!(numerator as f64 / denominator as f64 * multiplier)
    }
}
