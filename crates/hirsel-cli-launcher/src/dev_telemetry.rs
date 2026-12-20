use hirsel_core_ids::{hex, launch::TELEMETRY_SINK_ENV};
use hirsel_rt_kernel::telemetry::{self, Config, Mapping, Record};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{self, Write},
    os::fd::{AsFd, AsRawFd, OwnedFd, RawFd},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

const CONFIG: Config = Config {
    units: 64,
    tied: 16,
    ring_bytes: 65_536,
    open_spans: 256,
    counters: 64,
    histograms: 64,
};
const RETAINED: usize = 512;
const SNAPSHOT_BYTES: u64 = 2 << 20;
const FILE: &str = "trace.json";
const NAMES: [&str; 12] = [
    "wire.call",
    "store.txn",
    "trigger.fire",
    "call.park",
    "call.unpark",
    "room.drop",
    "place.wake",
    "place.idle_stop",
    "place.end",
    "wire.calls",
    "http.request",
    "session.admission_refused",
];

// Runner's built-in counter block follows the eight wire.calls cells.
const ADMISSION_FIRST: u32 = 8;
const ADMISSION_TRANSPORTS: [&str; 3] = ["wire", "local_dial", "managed_http"];
const ADMISSION_REASONS: [&str; 6] = [
    "rate",
    "pending",
    "live",
    "request_queue",
    "stopped",
    "transport_slots",
];
type AdmissionCounts = [u64; ADMISSION_TRANSPORTS.len() * ADMISSION_REASONS.len()];

#[derive(Clone, Deserialize, Serialize)]
pub struct Row {
    pub source: u64,
    pub kind: String,
    pub name: String,
    pub failed: bool,
    pub stamp_ns: u64,
    pub start_ns: Option<u64>,
    pub span: Option<u64>,
    pub trace: Option<String>,
    pub parent: Option<u64>,
    pub fields: Value,
}

impl Row {
    pub fn duration(&self) -> Option<u64> {
        self.start_ns
            .and_then(|start| self.stamp_ns.checked_sub(start))
    }

    pub fn summary(&self) -> String {
        let mut line = self.name.clone();
        if let Some(method) = self.fields["method"].as_str() {
            line += &format!(" {method}");
        }
        if let Some(status) = self.fields["status"].as_str() {
            line += &format!(" {status}");
        } else if let Some(status) = self.fields["status"].as_u64() {
            line += &format!(" {status}");
        } else if self.failed {
            line += " failed";
        }
        if let Some(route) = self.fields["route_ordinal"].as_u64() {
            line += &format!(" route=#{route}");
        }
        if let Some(entry) = self.fields["entry_ordinal"].as_u64() {
            line += &format!(" entry=#{entry}");
        }
        if let Some(ns) = self.duration() {
            line += &format!(" {:.3}ms", ns as f64 / 1e6);
        }
        for phase in ["open", "register", "serve"] {
            if let Some(ns) = self.fields["phases_ns"][phase].as_u64() {
                line += &format!(" {phase}={:.3}ms", ns as f64 / 1e6);
            }
        }
        if let Some(phase) = self.fields["phase"].as_str() {
            line += &format!(" {phase}");
        } else if let Some(fields) = self.fields["values"].as_array() {
            for field in fields {
                line += &format!(" {field}");
            }
        }
        if self.kind == "loss" {
            line += &format!(" {}", self.fields);
        }
        line
    }

    pub fn json(&self) -> Value {
        json!({
            "source":self.source.to_string(), "kind":self.kind, "name":self.name,
            "failed":self.failed, "stamp_ns":self.stamp_ns.to_string(),
            "start_ns":self.start_ns.map(|n| n.to_string()),
            "duration_ns":self.duration().map(|n| n.to_string()),
            "span":self.span.map(|n| format!("{n:016x}")), "trace":self.trace,
            "parent":self.parent.map(|n| format!("{n:016x}")), "fields":self.fields,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    session: String,
    through: u64,
    rows: VecDeque<Row>,
    admission: AdmissionCounts,
}

#[derive(Clone)]
pub struct Session(Arc<SessionState>);

struct SessionState {
    file: PathBuf,
    place: String,
    json: bool,
    snapshot: Mutex<Snapshot>,
}

impl Session {
    pub fn start(root: &Path, id: String, place: String, json: bool) -> io::Result<Self> {
        let session = Self(Arc::new(SessionState {
            file: root.join(FILE),
            place,
            json,
            snapshot: Mutex::new(Snapshot {
                session: id,
                through: 0,
                rows: VecDeque::new(),
                admission: AdmissionCounts::default(),
            }),
        }));
        session.save(&session.0.snapshot.lock().unwrap())?;
        Ok(session)
    }

    fn save(&self, snapshot: &Snapshot) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(self.0.file.parent().unwrap())?;
        serde_json::to_writer(&mut file, snapshot)?;
        if file.as_file().metadata()?.len() > SNAPSHOT_BYTES {
            return Err(io::Error::other(
                "dev trace snapshot exceeds its byte limit",
            ));
        }
        let (_, staged) = file.into_parts();
        hirsel_host_tools::durable_publish(&staged, &self.0.file)?;
        staged.keep()?;
        Ok(())
    }

    fn write_event(&self, payload: Value) -> io::Result<()> {
        use hirsel_host_tools::envelope::{SCHEMA_VERSION, StreamKind, StreamRecord};

        let mut stdout = hirsel_guard::output::stdout().lock();
        let record = StreamRecord {
            v: SCHEMA_VERSION,
            kind: StreamKind::Event,
            subject: json!({"kind":"dev","place":self.0.place}),
            operation: None,
            cursor: None,
            observed_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|v| v.as_millis().to_string()),
            payload,
        };
        serde_json::to_writer(&mut stdout, &record)?;
        stdout.write_all(b"\n")?;
        stdout.flush()
    }

    fn publish(&self, rows: Vec<Row>, delta: AdmissionCounts) -> io::Result<()> {
        if rows.is_empty() && delta == AdmissionCounts::default() {
            return Ok(());
        }
        let mut snapshot = self.0.snapshot.lock().unwrap();
        for (total, count) in snapshot.admission.iter_mut().zip(delta) {
            *total = total.saturating_add(count);
        }
        let mut people = hirsel_guard::output::stderr().lock();
        for mut row in rows {
            if row.kind == "span" {
                correlate(&mut row, snapshot.rows.iter().rev());
            }
            if row.failed
                || row.kind == "loss"
                || matches!(
                    row.name.as_str(),
                    "place.wake" | "place.end" | "place.idle_stop" | "wire.call" | "trigger.fire"
                ) && row.kind != "mark"
            {
                if self.0.json {
                    let mut payload = row.json();
                    payload["event"] = json!("telemetry");
                    self.write_event(payload)?;
                } else {
                    writeln!(people, "hirsel dev {}: {}", self.0.place, row.summary())?;
                }
            }
            snapshot.through += 1;
            if snapshot.rows.len() == RETAINED {
                snapshot.rows.pop_front();
            }
            snapshot.rows.push_back(row);
        }
        self.save(&snapshot)
    }
}

pub struct Reader {
    mapping: Mapping,
    session: Session,
    source: u64,
    buffer: Vec<u8>,
    admission: AdmissionCounts,
}

impl Reader {
    pub fn attach(
        session: Session,
        command: &mut Command,
        target: RawFd,
    ) -> io::Result<(Self, OwnedFd)> {
        let fd = Mapping::create(CONFIG)?;
        let mapping = Mapping::open(fd.as_fd(), Some(CONFIG))?;
        let inherited = crate::launcher::above_launch_slots(fd.as_raw_fd())?;
        command.env(
            TELEMETRY_SINK_ENV,
            format!("{}:{target}", std::process::id()),
        );
        // A serving restart can reuse a generation. Each reader needs its own span namespace.
        static NEXT_SOURCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let source = NEXT_SOURCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok((
            Self {
                mapping,
                session,
                source,
                buffer: vec![0; CONFIG.ring_bytes as usize],
                admission: AdmissionCounts::default(),
            },
            inherited,
        ))
    }

    pub fn drain(&mut self, ended: bool) -> io::Result<()> {
        let region = self.mapping.region();
        let mut rows = VecDeque::new();
        let mut spilled = 0;
        let mut admission = AdmissionCounts::default();
        for slot in 0..region.sinks() {
            let sink = region.sink(slot).unwrap();
            for (offset, total) in admission.iter_mut().enumerate() {
                if let Some(count) = sink.counter(ADMISSION_FIRST + offset as u32) {
                    *total = total.wrapping_add(count);
                }
            }
            let (len, corrupt) = sink.drain_into(&mut self.buffer);
            let mut raw = &self.buffer[..len];
            while let Some((record, size)) = telemetry::decode(raw) {
                raw = &raw[size..];
                if rows.len() == RETAINED {
                    rows.pop_front();
                    spilled += 1;
                }
                rows.push_back(self.row(record));
            }
            if corrupt || !raw.is_empty() {
                return Err(io::Error::other("invalid dev telemetry ring record"));
            }
            if ended {
                let loss = sink.unreported();
                if loss.dropped != [0, 0] {
                    if rows.len() == RETAINED {
                        rows.pop_front();
                        spilled += 1;
                    }
                    rows.push_back(self.row(Record::Loss(loss)));
                }
            }
        }
        let mut rows = Vec::from(rows);
        rows.sort_by_key(|r| r.stamp_ns);
        if spilled > 0 {
            rows.insert(0, self.loss(0, json!({"reader_dropped":spilled})));
        }
        let delta = std::array::from_fn(|i| admission[i].wrapping_sub(self.admission[i]));
        self.session.publish(rows, delta)?;
        self.admission = admission;
        Ok(())
    }

    fn loss(&self, stamp_ns: u64, fields: Value) -> Row {
        loss_row(self.source, stamp_ns, fields)
    }

    fn row(&self, record: Record<'_>) -> Row {
        decode_row(self.source, record)
    }
}

fn loss_row(source: u64, stamp_ns: u64, fields: Value) -> Row {
    Row {
        source,
        kind: "loss".into(),
        name: "telemetry.loss".into(),
        failed: false,
        stamp_ns,
        start_ns: None,
        span: None,
        trace: None,
        parent: None,
        fields,
    }
}

fn decode_row(source: u64, record: Record<'_>) -> Row {
    let (kind, name, stamp_ns, start_ns, span, body) = match record {
        Record::Span {
            name,
            id,
            start,
            end,
            body,
        } => ("span", name, end, start, Some(id), body),
        Record::Event { name, stamp, body } => ("event", name, stamp, None, None, body),
        Record::Loss(loss) => {
            return loss_row(
                source,
                loss.first,
                json!({
                    "ordinary":loss.dropped[0], "failed":loss.dropped[1], "last_ns":loss.last.to_string(),
                }),
            );
        }
    };
    let id = (name & !telemetry::FAILED) as usize;
    let name_text = NAMES
        .get(id)
        .map_or_else(|| format!("name.{id}"), |n| (*n).into());
    let mut row = Row {
        source,
        kind: kind.into(),
        name: name_text,
        failed: name & telemetry::FAILED != 0,
        stamp_ns,
        start_ns,
        span,
        trace: None,
        parent: None,
        fields: Value::Null,
    };
    if kind == "event" && matches!(body.len(), 64 | 240) && body[0] <= 4 {
        if body[3..19].iter().any(|&b| b != 0) {
            row.trace = Some(hex::encode(&body[3..19]));
            row.parent = Some(u64::from_be_bytes(body[19..27].try_into().unwrap()));
        }
        row.fields = json!({"level":body[0], "fields_dropped":body[2],
            "values": event_fields(body[1], &body[28..])});
        if body[0] == 4 && body[1] == 1 && body[28] == 2 {
            row.kind = "mark".into();
            row.fields["value"] = word::<8>(body, 29).map(u64::from_le_bytes).into();
            if id == 6 {
                row.fields["phase"] = match row.fields["value"].as_u64() {
                    Some(1) => "store opened".into(),
                    Some(2) => "registration prepared".into(),
                    _ => Value::Null,
                };
            }
        }
    } else {
        row.fields = runner_fields(kind, id, body);
        if kind == "span" && id == 10 && body.len() == 96 {
            row.trace = Some(hex::encode(&body[..16]));
        }
        if kind == "event" && matches!(id, 3 | 4) {
            row.parent = word::<8>(body, 0).map(u64::from_le_bytes);
        }
    }
    row
}

fn word<const N: usize>(body: &[u8], at: usize) -> Option<[u8; N]> {
    body.get(at..at + N)?.try_into().ok()
}

fn event_fields(count: u8, mut body: &[u8]) -> Option<Vec<Value>> {
    let mut fields = Vec::new();
    for _ in 0..count {
        let (&tag, value) = body.split_first()?;
        let (parsed, size) = match tag {
            0 => (json!(*value.first()? != 0), 1),
            1 => (json!(i64::from_le_bytes(word(value, 0)?).to_string()), 8),
            2 => (json!(u64::from_le_bytes(word(value, 0)?).to_string()), 8),
            3 => (json!(f64::from_le_bytes(word(value, 0)?).to_string()), 8),
            4 => (json!({"label":u32::from_le_bytes(word(value, 0)?)}), 4),
            5 | 6 => {
                let size = usize::from(*value.first()?);
                let text = std::str::from_utf8(value.get(1..1 + size)?).ok()?;
                (json!({"text":text,"truncated":tag == 6}), 1 + size)
            }
            _ => return None,
        };
        fields.push(parsed);
        body = value.get(size..)?;
    }
    Some(fields)
}

// The runtime records the native layout of these closed Runner types. Own fields are
// ordered by decreasing alignment and size, with ties in declaration order.
fn runner_fields(kind: &str, name: usize, body: &[u8]) -> Value {
    let small = |at| word::<4>(body, at).map(u32::from_le_bytes);
    let wide = |at| word::<8>(body, at).map(u64::from_le_bytes);
    let status = |at, names: &[&'static str]| {
        body.get(at).and_then(|&tag| {
            if tag == 255 {
                Some("Abandoned")
            } else {
                names.get(tag as usize).copied()
            }
        })
    };
    match (kind, name, body.len()) {
        ("span", 0, 40) => json!({
            "status":status(32, &["Returned", "Raised", "OutOfBytes", "OutOfTime", "Gone", "Conflict", "Refused", "ReplyMax"]),
            "entry_ordinal":small(28).filter(|n| *n != u32::MAX), "number":small(24),
            "arg_bytes":wide(0).map(|n| n.to_string()), "version":wide(8).map(|n| n.to_string()),
            "deadline":wide(16).map(|n| n.to_string()), "replayed":body[33] != 0,
        }),
        ("span", 1, 16) => json!({
            "status":status(12, &["Committed", "Kept", "Conflict", "Rerun", "Parked", "Stopped", "Abandoned"]),
            "attempt":small(8), "version":wide(0).map(|n| n.to_string()),
        }),
        ("span", 2, 32) => json!({
            "status":status(28, &["Settled", "Refused", "Gone", "Retry", "NotDue", "Held", "Failed"]),
            "entry_ordinal":small(24).filter(|n| *n != u32::MAX), "attempt":wide(0).map(|n| n.to_string()),
            "lateness_ms":wide(8).map(|n| n.to_string()), "retry_ms":wide(16).map(|n| n.to_string()),
        }),
        ("span", 0 | 2 | 6, 1) if body[0] == 255 => json!({"status":"Abandoned"}),
        ("span", 6, 3) => json!({
            "status":if body[2] == 0 { "Stopped" } else { "Serving" },
            "woken":body[0] != 0, "migrated":body[1] != 0,
        }),
        ("span", 10, 96) => json!({
            "route_ordinal":wide(40).filter(|n| *n != u64::MAX),
            "request_bytes":wide(48),
            "response_bytes":wide(56),
            "status":word::<2>(body, 64).map(u16::from_le_bytes).filter(|n| *n != 0),
            "method":status(66, &["Other", "GET", "POST", "HEAD", "PUT", "DELETE", "PATCH", "OPTIONS", "CONNECT", "TRACE"]),
            "binding":status(67, &["Unattempted", "Bound", "Refused"]),
            "issuer":(body[67] == 1).then_some(body[68]),
            "end":status(69, &["Completed", "PeerLost", "TimedOut", "AuthExpired", "Draining", "Transferred"]),
            "linked_trace":body[72..88].iter().any(|&b| b != 0).then(|| hex::encode(&body[72..88])),
            "linked_span":word::<8>(body, 88).map(u64::from_be_bytes).filter(|n| *n != 0),
        }),
        ("event", 3 | 4, 16) => json!({"entry_ordinal":small(8).filter(|n| *n != u32::MAX)}),
        ("event", 7, 8) => json!({"idle_ms":wide(0).map(|n| n.to_string())}),
        ("event", 8, 2) => json!({
            "status":status(0, &["Stopped", "Unstarted", "Forced", "Deposed", "StartError"]), "number":body[1],
        }),
        _ => Value::Null,
    }
}

fn correlate<'a>(span: &mut Row, recent: impl Iterator<Item = &'a Row>) {
    let (mut open, mut registered) = (None, None);
    for mark in recent.filter(|row| {
        row.source == span.source
            && row.kind == "mark"
            && row.name == span.name
            && row.parent == span.span
    }) {
        span.trace.clone_from(&mark.trace);
        match (span.name.as_str(), mark.fields["value"].as_u64()) {
            ("store.txn", Some(parent)) => span.parent = Some(parent),
            ("place.wake", Some(1)) => open = Some(mark.stamp_ns),
            ("place.wake", Some(2)) => registered = Some(mark.stamp_ns),
            _ => (),
        }
    }
    if let Some(start) = span.start_ns
        && let (Some(open), Some(registered)) = (open, registered)
        && let (Some(a), Some(b), Some(c)) = (
            open.checked_sub(start),
            registered.checked_sub(open),
            span.stamp_ns.checked_sub(registered),
        )
    {
        span.fields["phases_ns"] = json!({"open":a,"register":b,"serve":c});
    }
}
