//! Bounded offline selection. Absolute clock values and IDs are decimal strings
//! throughout, including values too large for SQLite INTEGER or JS Number.
use crate::profile::{Profile, Result, Timestamp, Unsigned};
use rusqlite::{Connection, OptionalExtension, types::ValueRef};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) struct Selection {
    pub(crate) start_ns: Option<u64>,
    pub(crate) end_ns: Option<u64>,
    pub(crate) incident: Option<String>,
    pub(crate) limit: usize,
}

const MAX_ROWS: usize = 4096;
const MAX_DEPTH: usize = 64;

fn number(db: &Connection, key: &str) -> Result<Option<u64>> {
    Ok(db
        .query_row("SELECT value FROM run_meta WHERE key=?", [key], |r| {
            r.get::<_, Unsigned>(0)
        })
        .optional()?
        .map(|n| n.0))
}

fn label(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT substr(value,1,65) FROM run_meta WHERE key=?",
            [key],
            |r| r.get(0),
        )
        .optional()?)
}

struct Window<'a> {
    db: &'a Connection,
    start: u64,
    end: u64,
    limit: usize,
    truncated: bool,
}

impl Window<'_> {
    // All statements are static projections. Never copy a producer payload,
    // command, source snippet, filename, thread name, address or raw metadata.
    fn rows(&mut self, sql: &str) -> Result<Vec<Value>> {
        let mut stmt = self.db.prepare(sql)?;
        let mut rows = stmt.query((
            Timestamp(self.start),
            Timestamp(self.end),
            self.limit as i64 + 1,
        ))?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            if result.len() == self.limit {
                self.truncated = true;
                break;
            }
            let mut item = json!({});
            for i in 0..row.as_ref().column_count() {
                let name = row.as_ref().column_name(i)?;
                item[name] = match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Text(s)
                        if matches!(
                            name,
                            "kind"
                                | "presentation"
                                | "state"
                                | "reason"
                                | "boundary"
                                | "cause"
                                | "category"
                                | "status"
                                | "origin"
                                | "link"
                        ) =>
                    {
                        if s.len() > 48 || !s.iter().all(|c| c.is_ascii_lowercase() || *c == b'_') {
                            return Err("invalid timeline vocabulary".into());
                        }
                        std::str::from_utf8(s)?.into()
                    }
                    _ => row.get::<_, Unsigned>(i)?.0.to_string().into(),
                };
            }
            result.push(item);
        }
        Ok(result)
    }

    fn stack(&mut self, leaf: i64) -> Result<Vec<String>> {
        let mut stack = Vec::new();
        let mut id = Some(leaf);
        let mut stmt=self.db.prepare("SELECT c.parent_id,f.id,substr(fn.name,1,129)
            FROM callsite c JOIN frame f ON c.frame_id=f.id LEFT JOIN function fn ON fn.id=f.function_id WHERE c.id=?")?;
        while let Some(node) = id {
            if stack.len() == MAX_DEPTH {
                self.truncated = true;
                break;
            }
            let (parent, frame, name): (Option<i64>, i64, Option<String>) =
                stmt.query_row([node], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if parent.is_some_and(|p| p >= node) {
                return Err("invalid callsite ancestry".into());
            }
            // A native symbol may have a path, argument list or source text.
            let symbol = name.filter(|s| {
                !s.is_empty()
                    && s.len() <= 128
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.$:<>-".contains(&b))
            });
            stack.push(symbol.unwrap_or_else(|| format!("frame#{frame}")));
            id = parent;
        }
        Ok(stack)
    }
}

fn event_id(row: &Value) -> Result<String> {
    let get = |key: &str| row[key].as_str().ok_or("missing producer identity");
    Ok(format!(
        "{}:{}:{}",
        get("source")?,
        get("window")?,
        get("sequence")?
    ))
}

pub fn timeline(path: &Path, select: &Selection) -> Result<Value> {
    if !(1..=MAX_ROWS).contains(&select.limit) {
        return Err("timeline limit must be 1..4096".into());
    }
    let profile = Profile::read(path, true)?;
    let db = profile.connection();
    let meta = |key: &str| number(db, key);
    let required =
        |key: &str| -> Result<u64> { meta(key)?.ok_or_else(|| format!("missing {key}").into()) };
    let text = |key: &str| -> Result<Value> { Ok(json!(meta(key)?.map(|v| v.to_string()))) };
    let clock = label(db, "clock")?.ok_or("missing profile clock")?;
    if !matches!(clock.as_str(), "CLOCK_MONOTONIC" | "CLOCK_UPTIME_RAW") {
        return Err("unsupported capture clock".into());
    }
    let mode = label(db, "capture_mode")?;
    let session = label(db, "producer_session")?;
    if session
        .as_ref()
        .is_some_and(|s| s.len() != 32 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        || session.is_some() != meta("producer_pid")?.is_some()
    {
        return Err("invalid producer identity".into());
    }
    let origin = required("start_ns")?;
    let finish = origin
        .checked_add(required("duration_ns")?)
        .ok_or("capture clock overflow")?;
    let end = select.end_ns.unwrap_or(finish.saturating_add(1));
    let start = select.start_ns.unwrap_or(origin);
    let mut window = Window {
        db,
        start,
        end,
        limit: select.limit,
        truncated: false,
    };
    let mut incidents = window.rows(
        "SELECT source,window,sequence,crossing_ns,detected_ns,finalized_ns,tail_complete,replaced
        FROM incident WHERE ?1 IS NOT NULL AND ?2 IS NOT NULL LIMIT ?3",
    )?;
    let mut incident = incidents.pop().unwrap_or(Value::Null);
    if !incidents.is_empty() || window.truncated {
        return Err("ambiguous incident identity".into());
    }
    if !incident.is_null() {
        let id = event_id(&incident)?;
        let session = session.as_deref().ok_or("incident without session")?;
        incident["id"] = format!("{session}:{id}").into();
        incident["event_id"] = id.into();
        let cut = required("snapshot_ns")?;
        let detected = incident["detected_ns"]
            .as_str()
            .ok_or("missing detection time")?
            .parse::<u64>()?;
        let finalized = incident["finalized_ns"]
            .as_str()
            .ok_or("missing finalization time")?
            .parse::<u64>()?;
        if detected > cut || cut > finalized || mode.as_deref() != Some("rolling") {
            return Err("invalid incident cut".into());
        }
        incident["cut_ns"] = cut.to_string().into();
        incident["overlaps"] = text("incident_overlaps")?;
        incident["failures"] = text("incident_failures")?;
        incident["tail_complete"] = (incident["tail_complete"] == "1").into();
        if select.end_ns.is_none() {
            window.end = finalized.saturating_add(1);
        }
        if select.start_ns.is_none() {
            let earliest = db
                .query_row("SELECT min(start_ns) FROM producer_event", [], |row| {
                    row.get::<_, Option<Timestamp>>(0)
                })?
                .ok_or("missing incident event")?
                .0;
            window.start = earliest.min(meta("retained_first_ns")?.unwrap_or(earliest));
        }
    }
    if select
        .incident
        .as_deref()
        .is_some_and(|id| Some(id) != incident["id"].as_str())
    {
        return Err("incident absent or replaced".into());
    }
    if window.start >= window.end {
        return Err("empty or inverted timeline window".into());
    }
    let mut events=window.rows("SELECT e.source,e.window,e.sequence,e.kind,e.start_ns,e.end_ns,e.tid,e.thread_start_ns,
        e.correlation,e.unit_id,e.runtime_id,e.expected_ns,e.submitted_ns,e.presentation,e.presented_ns,e.callback_ns,e.clipped,
        CASE WHEN e.unit_id IS NOT NULL THEN 'producer' END AS link,t.id AS task_id,
        i.singleton AS pinned FROM producer_event e
        LEFT JOIN incident i USING(source,window,sequence)
        LEFT JOIN task t ON t.unit_id=e.unit_id AND t.runtime_id=e.runtime_id
            AND t.start_ns IS NOT NULL AND t.start_ns<=e.start_ns AND (t.end_ns IS NULL OR t.end_ns>e.start_ns)
        WHERE i.singleton=1 OR (e.start_ns<?2 AND (
            e.end_ns>?1 OR (e.end_ns=e.start_ns AND e.start_ns>=?1) OR e.callback_ns>=?1
            OR ((e.end_ns IS NULL OR (e.submitted_ns IS NOT NULL AND e.presentation='pending'))
                AND ?1 <= (SELECT value FROM run_meta WHERE key='producer_observed_ns'))))
        ORDER BY pinned DESC,e.start_ns,e.source,e.window,e.sequence LIMIT ?3")?;
    for e in &mut events {
        e["id"] = event_id(e)?.into();
        let mut clipped = Vec::new();
        if e["clipped"] == "1" {
            clipped.push("producer");
        }
        for field in [
            "start_ns",
            "end_ns",
            "expected_ns",
            "submitted_ns",
            "presented_ns",
            "callback_ns",
        ] {
            if let Some(n) = e[field].as_str()
                && !(window.start..window.end).contains(&n.parse()?)
            {
                clipped.push(field);
            }
        }
        e["clipped"] = json!(clipped);
    }
    if !incident.is_null()
        && events
            .first()
            .is_none_or(|e| e["id"] != incident["event_id"])
    {
        return Err("missing trigger event".into());
    }
    let tasks=window.rows("SELECT id,parent_id,unit_id,runtime_id,start_ns,end_ns FROM task
        WHERE (start_ns IS NULL OR start_ns<?2) AND (end_ns IS NULL OR end_ns>?1) ORDER BY id LIMIT ?3")?;
    // Writer registration and sampled thread lifetimes have distinct ID
    // spaces. A recycled OS tid, pool index or temporal overlap is not a join.
    let workers=window.rows("SELECT 2*sequence AS id,tid,retained_first_ns AS start_ns,
        CASE WHEN retired THEN observed_ns END AS end_ns,observed_ns,retained_last_ns,'writer' AS origin
        FROM runtime_loss_footer WHERE sequence>=0 AND (retained_first_ns IS NULL OR retained_first_ns<?2) AND observed_ns>=?1
        UNION ALL SELECT 2*id+1,tid,start_ns,end_ns,NULL,NULL,'thread' FROM thread
        WHERE start_ns<?2 AND (end_ns IS NULL OR end_ns>?1) ORDER BY id LIMIT ?3")?;
    let slices=window.rows("SELECT id,task_id,tid,CASE WHEN writer_sequence>=0 THEN 2*writer_sequence END AS worker_id,
        worker_id AS pool_index,state,start_ns,end_ns,boundary FROM task_slice
        WHERE start_ns<?2 AND (end_ns IS NULL OR end_ns>?1) ORDER BY start_ns,id LIMIT ?3")?;
    let waits=window.rows("SELECT id,task_id,start_ns,end_ns,slice_end_ns,wait_reason AS reason,boundary,wake_id,
        CASE WHEN boundary IS NULL THEN source_task_id END AS on_task_id FROM task_wait_episode
        WHERE start_ns<?2 AND (slice_end_ns IS NULL OR slice_end_ns>?1) ORDER BY start_ns,id LIMIT ?3")?;
    let gaps = window.rows(
        "SELECT id,tid,CASE WHEN sequence>=0 THEN 2*sequence END AS worker_id,
        first_ns AS start_ns,last_ns AS end_ns,cause,category,count FROM runtime_gap
        WHERE first_ns<?2 AND last_ns>=?1 ORDER BY first_ns,id LIMIT ?3",
    )?;
    let mut samples=window.rows("SELECT id,ts_ns,task_id,2*thread_id+1 AS worker_id,unwind_status AS status,callsite_id FROM cpu_sample
        WHERE ts_ns>=?1 AND ts_ns<?2 ORDER BY ts_ns,id LIMIT ?3")?;
    for row in &mut samples {
        let leaf = row["callsite_id"]
            .as_str()
            .ok_or("missing callsite")?
            .parse()?;
        row["stack"] = json!(window.stack(leaf)?);
    }
    let mut warnings = Vec::new();
    let mut coverage = json!({"truncated":window.truncated,"limit":select.limit.to_string(),
        "evidence":{"events":session.is_some(),"tasks":meta("tasks_enabled")?==Some(1),"samples":meta("cpu_enabled")?==Some(1)},
        "capture_start_ns":origin.to_string(),"capture_end_ns":finish.to_string()});
    for key in [
        "producer_rejected",
        "producer_late",
        "producer_evicted",
        "incident_overlaps",
        "incident_failures",
        "runtime_events_evicted",
        "runtime_events_lost",
        "trigger_tracking_gaps",
        "runtime_workers_pooled",
        "samples_lost",
        "stacks_truncated",
        "cpu_samples_evicted",
        "cpu_samples_dropped",
        "cpu_lifetime_dropped",
        "unwind_failed",
    ] {
        coverage[key] = text(key)?;
        if meta(key)?.is_some_and(|n| n > 0) {
            warnings.push(key);
        }
    }
    for key in [
        "producer_observed_ns",
        "retained_first_ns",
        "retained_last_ns",
        "snapshot_ns",
        "runtime_workers_expected",
        "runtime_workers_observed",
        "cpu_pin_ns",
        "cpu_evicted_through_ns",
        "cpu_first_ns",
        "cpu_last_ns",
        "cpu_requested_hz",
        "cpu_recorder_bytes",
        "incidents_published",
    ] {
        coverage[key] = text(key)?;
    }
    if let Some(status) = label(db, "cpu_status")?
        && matches!(
            status.as_str(),
            "disabled" | "unavailable" | "empty" | "sampled" | "partial"
        )
    {
        coverage["cpu_status"] = status.into();
    }
    if window.truncated {
        warnings.push("selection_truncated");
    }
    if meta("runtime_trace_complete")? == Some(0)
        || meta("runtime_workers_expected")? != meta("runtime_workers_observed")?
    {
        warnings.push("incomplete_trace");
    }
    if incident["tail_complete"] == false {
        warnings.push("incomplete_tail");
    }
    if samples.is_empty() {
        warnings.push("no_samples_in_selection");
    }
    coverage["warnings"] = json!(warnings);
    Ok(
        json!({"version":1,"session":session,"pid":text("producer_pid")?,"clock":clock,"mode":mode,
        "start_ns":window.start.to_string(),"end_ns":window.end.to_string(),"incident":incident,"events":events,
        "tasks":tasks,"workers":workers,"slices":slices,"waits":waits,"gaps":gaps,"samples":samples,"coverage":coverage}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CaptureMode, ProfileWriter, RunMeta};

    #[test]
    fn exact_range_stacks_recycled_tids_and_redaction() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.hprof");
        let writer = ProfileWriter::create(&path).unwrap();
        let db = writer.connection();
        db.execute_batch("INSERT INTO thread VALUES (1,1,7,'private',0,5),(2,1,7,'private',5,NULL);
            INSERT INTO function VALUES (1,NULL,'private','private/path','foreign'),(2,NULL,'leaf','leaf','hirsel');
            INSERT INTO frame VALUES (1,NULL,NULL,1,'private',1,1,0),(2,NULL,NULL,2,NULL,NULL,NULL,0);
            INSERT INTO callsite VALUES (1,NULL,1,0),(2,1,2,1);
            INSERT INTO cpu_sample VALUES (1,5,2,NULL,NULL,0,2,'private','cycles',1,'fiber','fiber_root');
            INSERT INTO task VALUES (9,3,7,NULL,0,NULL),(10,4,7,NULL,0,NULL);
            INSERT INTO task_slice(task_id,tid,state,start_ns,end_ns) VALUES (9,7,'running',1,7),(10,7,'waiting',3,NULL);
            INSERT INTO producer_event VALUES (1,1,'18446744073709551615','work',1,7,7,1,NULL,NULL,NULL,NULL,NULL,'unavailable',NULL,NULL,0);
            INSERT INTO run_meta VALUES ('producer_session','0123456789abcdef0123456789abcdef'),('producer_pid',1);").unwrap();
        writer
            .finish(&RunMeta {
                capture_mode: CaptureMode::Run,
                target: "",
                cmdline: "private",
                build_id: "",
                image_digest: "",
                symbol_tier: "",
                clock: "CLOCK_MONOTONIC",
                primary_event: "cycles",
                primary_unit: "cycles",
                freq_hz: 100,
                fallback_reason: "private",
                start_ns: 0,
                duration_ns: 10,
                samples_lost: 0,
            })
            .unwrap();
        let mut selection = Selection {
            start_ns: Some(5),
            end_ns: Some(6),
            limit: 8,
            incident: None,
        };
        let report = timeline(&path, &selection).unwrap();
        assert!(!report.to_string().contains("private"));
        assert_eq!(report["samples"][0]["stack"], json!(["leaf", "frame#1"]));
        assert_eq!(report["workers"].as_array().unwrap().len(), 1);
        assert_eq!(
            report["workers"][0]["id"],
            report["samples"][0]["worker_id"]
        );
        assert_eq!(report["events"][0]["id"], "1:1:18446744073709551615");
        assert_eq!(
            report["events"][0]["clipped"],
            json!(["start_ns", "end_ns"])
        );
        assert!(report["events"][0]["task_id"].is_null());
        assert_eq!(report["waits"][0]["boundary"], "open_wait");
        selection.limit = 1;
        assert_eq!(
            timeline(&path, &selection).unwrap()["coverage"]["truncated"],
            true
        );
        selection.start_ns = Some(6);
        assert!(timeline(&path, &selection).is_err());
        selection.limit = 0;
        assert!(timeline(&path, &selection).is_err());
    }
}
