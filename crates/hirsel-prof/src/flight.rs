//! One local producer channel per observed run. Producers never touch SQLite
//! or control the runtime recorder. Only the observer issues and publishes cuts.
use crate::host::{CLOCK, monotonic_ns};
use crate::profile::{Result, Timestamp, Unsigned};
use hirsel_core_ids::prof_job::EventRequest;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const HISTORY: usize = 1024;
const TAIL_NS: u64 = 250_000_000;
const CONNECTIONS: usize = 16;
const WINDOWS: usize = 128;
const MESSAGE: usize = 2048;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    source: u64,
    window: u64,
    sequence: u64,
}

#[derive(Clone)]
struct Event {
    key: Key,
    kind: String,
    start: u64,
    end: Option<u64>,
    tid: u64,
    thread_start: u64,
    correlation: Option<u64>,
    unit: Option<u64>,
    task: Option<u64>,
    expected: Option<u64>,
    submitted: Option<u64>,
    presentation: &'static str,
    presented: Option<u64>,
    callback: Option<u64>,
    clipped: bool,
    alarm: Option<u64>,
}

#[derive(Clone)]
struct Incident {
    key: Key,
    crossing: u64,
    detected: u64,
    events: VecDeque<Event>,
}

#[derive(Default, Clone, Copy)]
struct Counts {
    evicted: u64,
    rejected: u64,
    overlaps: u64,
    failures: u64,
    published: u64,
    late: u64,
}

struct Session {
    id: String,
    pid: u32,
    start: u64,
    rolling: bool,
    history: VecDeque<Event>,
    pending: Option<Incident>,
    counts: Counts,
    stop: bool,
}

#[derive(Default)]
struct Producer {
    source: u64,
    windows: BTreeMap<u64, u64>,
}

type Reply = std::result::Result<Value, &'static str>;

impl Session {
    fn apply(&mut self, p: &mut Producer, request: EventRequest, now: u64, source: u64) -> Reply {
        use EventRequest::*;
        let key = |id: &str, pid, claimed, window, sequence| {
            if id != self.id || pid != self.pid || p.source == 0 || p.source != claimed {
                return Err("wrong session, process or source");
            }
            Ok(Key {
                source: claimed,
                window,
                sequence,
            })
        };
        match request {
            Hello { version } => {
                if version != 1 || p.source != 0 {
                    return Err("unsupported or repeated hello");
                }
                p.source = source;
                return Ok(
                    json!({"ok":true,"version":1,"session":self.id,"source":source,
                    "pid":self.pid,"clock":CLOCK,"start_ns":self.start,"now_ns":now,
                    "rolling":self.rolling}),
                );
            }
            Begin {
                session,
                pid,
                source,
                window,
                sequence,
                kind,
                start_ns,
                tid,
                thread_start_ns,
                expected_ns,
                threshold_ns,
                correlation,
                unit_id,
                runtime_id,
                clipped,
            } => {
                let key = key(&session, pid, source, window, sequence)?;
                let frame = kind == "frame";
                if !matches!(
                    kind.as_str(),
                    "frame" | "input" | "layout" | "paint" | "gpu" | "work" | "wait"
                ) || !(self.start..=now).contains(&start_ns)
                    || tid == 0
                    || thread_start_ns == 0
                    || thread_start_ns > start_ns
                    || unit_id.is_some() != runtime_id.is_some()
                    || expected_ns.is_some_and(|t| !frame || t == 0)
                {
                    return Err("invalid event kind, clock, lifetime or task");
                }
                if p.windows.get(&window).is_some_and(|last| sequence <= *last)
                    || (!p.windows.contains_key(&window) && p.windows.len() >= WINDOWS)
                {
                    return Err("sequence reuse or window capacity");
                }
                let alarm = match threshold_ns {
                    None => None,
                    Some(0) => return Err("zero threshold"),
                    Some(_) if !self.rolling => return Err("threshold requires rolling capture"),
                    Some(n) => Some(start_ns.checked_add(n).ok_or("threshold overflow")?),
                };
                if self.history.len() == HISTORY {
                    // Open watches must survive a busy window. Refuse admission
                    // when every slot carries an unfinished watch.
                    let Some(slot) = self.history.iter().position(|e| e.alarm.is_none()) else {
                        return Err("watch capacity");
                    };
                    self.history.remove(slot);
                    self.counts.evicted += 1;
                }
                p.windows.insert(window, sequence);
                self.history.push_back(Event {
                    key,
                    kind,
                    start: start_ns,
                    end: None,
                    tid,
                    thread_start: thread_start_ns,
                    correlation,
                    unit: unit_id,
                    task: runtime_id,
                    expected: expected_ns,
                    submitted: None,
                    presentation: if frame { "pending" } else { "unavailable" },
                    presented: None,
                    callback: None,
                    clipped,
                    alarm,
                });
            }
            End {
                session,
                pid,
                source,
                window,
                sequence,
                end_ns,
                submitted_ns,
            } => {
                let key = key(&session, pid, source, window, sequence)?;
                self.change(key, now, |e| {
                    if e.end.is_some()
                        || !(e.start..=now).contains(&end_ns)
                        || submitted_ns
                            .is_some_and(|t| e.kind != "frame" || !(e.start..=end_ns).contains(&t))
                    {
                        return Err("invalid or duplicate end");
                    }
                    e.end = Some(end_ns);
                    e.submitted = submitted_ns;
                    if submitted_ns.is_none() {
                        e.presentation = "unavailable";
                    }
                    Ok(())
                })?;
            }
            Present {
                session,
                pid,
                source,
                window,
                sequence,
                presentation,
                presented_ns,
                callback_ns,
            } => {
                let key = key(&session, pid, source, window, sequence)?;
                self.change(key, now, |e| {
                    let submitted = e.submitted.ok_or("no frame submission")?;
                    if e.callback.is_some() || !(submitted..=now).contains(&callback_ns) {
                        return Err("invalid or duplicate callback");
                    }
                    e.presentation = match (presentation.as_str(), presented_ns) {
                        ("presented", Some(t))
                            if t > 0 && (submitted..=callback_ns).contains(&t) =>
                        {
                            "presented"
                        }
                        ("missing", None) => "missing",
                        ("unavailable", None) => "unavailable",
                        _ => return Err("invalid presentation evidence"),
                    };
                    e.presented = presented_ns;
                    e.callback = Some(callback_ns);
                    Ok(())
                })?;
            }
        }
        self.tick(now);
        Ok(json!({"ok":true}))
    }

    fn change(
        &mut self,
        key: Key,
        now: u64,
        update: impl FnOnce(&mut Event) -> std::result::Result<(), &'static str>,
    ) -> std::result::Result<(), &'static str> {
        let live = self.history.iter_mut().find(|e| e.key == key);
        let pinned = self
            .pending
            .as_mut()
            .filter(|cut| now <= cut.detected.saturating_add(TAIL_NS))
            .and_then(|cut| cut.events.iter_mut().find(|e| e.key == key));
        match (live, pinned) {
            (Some(e), copy) => {
                update(e)?;
                if let Some(copy) = copy {
                    *copy = e.clone();
                }
            }
            (None, Some(e)) => update(e)?,
            (None, None) => {
                self.counts.late += 1;
                return Err("event unknown or evicted");
            }
        }
        Ok(())
    }

    fn tick(&mut self, now: u64) {
        let mut first = None;
        for e in &mut self.history {
            let Some(crossing) = e.alarm else { continue };
            if e.end.is_some_and(|end| end < crossing)
                && (e.submitted.is_none() || e.callback.is_some_and(|t| t < crossing))
            {
                e.alarm = None;
            } else if now >= crossing {
                e.alarm = None;
                if self.pending.is_some() || first.is_some() {
                    self.counts.overlaps += 1;
                } else {
                    first = Some((e.key, crossing));
                }
            }
        }
        if let Some((key, crossing)) = first {
            self.pending = Some(Incident {
                key,
                crossing,
                detected: now,
                events: self.history.clone(),
            });
        }
    }
}

struct Client {
    socket: UnixStream,
    input: Vec<u8>,
    output: Vec<u8>,
    producer: Producer,
    source: u64,
}

impl Client {
    // At most one bounded read and reply per pass. A stalled or partial
    // producer cannot hold up the clock or any other producer.
    fn service(&mut self, session: &mut Session) -> io::Result<bool> {
        if self.output.is_empty() {
            if !self.input.contains(&b'\n') {
                let mut buf = [0; MESSAGE];
                let n = self.socket.read(&mut buf[..MESSAGE - self.input.len()])?;
                if n == 0 {
                    if !self.input.is_empty() {
                        session.counts.rejected += 1;
                    }
                    return Ok(false);
                }
                self.input.extend_from_slice(&buf[..n]);
            }
            let Some(i) = self.input.iter().position(|b| *b == b'\n') else {
                if self.input.len() == MESSAGE {
                    session.counts.rejected += 1;
                    return Ok(false);
                }
                return Ok(true);
            };
            let request =
                serde_json::from_slice(&self.input[..i]).map_err(|_| "invalid event request");
            self.input.drain(..=i);
            let now = monotonic_ns()?;
            let result = request
                .and_then(|request| session.apply(&mut self.producer, request, now, self.source));
            let reply = result.unwrap_or_else(|error| {
                session.counts.rejected += 1;
                json!({"ok":false,"error":error})
            });
            self.output = reply.to_string().into_bytes();
            self.output.push(b'\n');
        }
        let n = self.socket.write(&self.output)?;
        self.output.drain(..n);
        Ok(n != 0)
    }
}

pub(crate) struct Endpoint {
    _private: tempfile::TempDir,
    listener: UnixListener,
    pub path: PathBuf,
    id: String,
}

impl Endpoint {
    pub fn bind() -> io::Result<Self> {
        let private = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let path = private.path().canonicalize()?.join("events");
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        let mut token = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut token)?;
        Ok(Self {
            _private: private,
            listener,
            path,
            id: format!("{:032x}", u128::from_le_bytes(token)),
        })
    }

    pub fn start(self, pid: u32, start: u64, rolling: bool) -> io::Result<Observer> {
        let session = Arc::new(Mutex::new(Session {
            id: self.id.clone(),
            pid,
            start,
            rolling,
            history: VecDeque::new(),
            pending: None,
            counts: Counts::default(),
            stop: false,
        }));
        let shared = session.clone();
        let worker = thread::Builder::new()
            .name("profile-events".into())
            .spawn(move || {
                let mut clients = Vec::<Client>::new();
                let mut source = 0u64;
                loop {
                    let mut state = shared.lock().unwrap();
                    if state.stop {
                        break;
                    }
                    match self.listener.accept() {
                        Ok((socket, _)) if clients.len() < CONNECTIONS => {
                            source = source
                                .checked_add(1)
                                .ok_or_else(|| io::Error::other("source exhausted"))?;
                            socket.set_nonblocking(true)?;
                            clients.push(Client {
                                socket,
                                source,
                                producer: Producer::default(),
                                input: Vec::new(),
                                output: Vec::new(),
                            });
                        }
                        Ok(_) => state.counts.rejected += 1,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                        Err(e) => return Err(e),
                    }
                    clients.retain_mut(|client| match client.service(&mut state) {
                        Ok(keep) => keep,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => true,
                        Err(_) => {
                            state.counts.rejected += 1;
                            false
                        }
                    });
                    state.tick(monotonic_ns()?);
                    drop(state);
                    thread::sleep(Duration::from_millis(1));
                }
                drop(self);
                Ok(())
            })?;
        Ok(Observer {
            session,
            worker: Some(worker),
        })
    }
}

pub(crate) struct Observer {
    session: Arc<Mutex<Session>>,
    worker: Option<thread::JoinHandle<io::Result<()>>>,
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.session.lock().unwrap().stop = true;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) struct FlightEvent {
    pub(crate) source: u64,
    pub(crate) window: u64,
    pub(crate) sequence: u64,
    pub(crate) kind: String,
    pub(crate) start_ns: u64,
    pub(crate) end_ns: Option<u64>,
    pub(crate) tid: u32,
    pub(crate) thread_start_ns: u64,
    pub(crate) correlation: Option<u64>,
    pub(crate) unit_id: Option<u64>,
    pub(crate) runtime_id: Option<u64>,
    pub(crate) expected_ns: Option<u64>,
    pub(crate) submitted_ns: Option<u64>,
    pub(crate) presentation: &'static str,
    pub(crate) presented_ns: Option<u64>,
    pub(crate) callback_ns: Option<u64>,
    pub(crate) clipped: bool,
}

pub(crate) struct FlightIncident {
    pub(crate) source: u64,
    pub(crate) window: u64,
    pub(crate) sequence: u64,
    pub(crate) crossing_ns: u64,
    pub(crate) detected_ns: u64,
    pub(crate) finalized_ns: u64,
    pub(crate) tail_complete: bool,
    pub(crate) replaced: u64,
}

pub(crate) struct FlightSnapshot {
    pub(crate) session: String,
    pub(crate) pid: u32,
    pub(crate) evicted: u64,
    pub(crate) rejected: u64,
    pub(crate) late: u64,
    pub(crate) overlaps: u64,
    pub(crate) failures: u64,
    pub(crate) published: u64,
    pub(crate) observed_ns: u64,
    pub(crate) events: Vec<FlightEvent>,
    pub(crate) incident: Option<FlightIncident>,
}

impl Observer {
    pub fn snapshot(&self, incident: bool) -> Result<FlightSnapshot> {
        if self.worker.as_ref().unwrap().is_finished() {
            return Err("producer observer stopped unexpectedly".into());
        }
        let s = self.session.lock().unwrap();
        let now = monotonic_ns()?;
        let counts = s.counts;
        let session = s.id.clone();
        let pid = s.pid;
        let mut cut = if incident {
            Some(s.pending.clone().ok_or("missing incident")?)
        } else {
            None
        };
        let raw_events = if let Some(c) = &mut cut {
            std::mem::take(&mut c.events)
        } else {
            s.history.clone()
        };
        drop(s);
        let observed_ns = cut
            .as_ref()
            .map_or(now, |c| now.min(c.detected.saturating_add(TAIL_NS)));
        let events = raw_events
            .into_iter()
            .map(|e| FlightEvent {
                source: e.key.source,
                window: e.key.window,
                sequence: e.key.sequence,
                kind: e.kind,
                start_ns: e.start,
                end_ns: e.end,
                tid: e.tid as u32,
                thread_start_ns: e.thread_start,
                correlation: e.correlation,
                unit_id: e.unit,
                runtime_id: e.task,
                expected_ns: e.expected,
                submitted_ns: e.submitted,
                presentation: e.presentation,
                presented_ns: e.presented,
                callback_ns: e.callback,
                clipped: e.clipped,
            })
            .collect();
        let incident = cut.map(|c| FlightIncident {
            source: c.key.source,
            window: c.key.window,
            sequence: c.key.sequence,
            crossing_ns: c.crossing,
            detected_ns: c.detected,
            finalized_ns: now,
            tail_complete: now >= c.detected.saturating_add(TAIL_NS),
            replaced: counts.published,
        });
        Ok(FlightSnapshot {
            session,
            pid,
            evicted: counts.evicted,
            rejected: counts.rejected,
            late: counts.late,
            overlaps: counts.overlaps,
            failures: counts.failures,
            published: counts.published,
            observed_ns,
            events,
            incident,
        })
    }

    pub fn pending(&self) -> bool {
        self.session.lock().unwrap().pending.is_some()
    }
    pub fn tail_ready(&self) -> io::Result<bool> {
        let now = monotonic_ns()?;
        Ok(self
            .session
            .lock()
            .unwrap()
            .pending
            .as_ref()
            .is_some_and(|c| now >= c.detected.saturating_add(TAIL_NS)))
    }
    pub fn complete(&self, success: bool) {
        let mut s = self.session.lock().unwrap();
        s.pending = None;
        if success {
            s.counts.published += 1;
        } else {
            s.counts.failures += 1;
        }
    }
    pub fn store(&self, db: &Connection, incident: bool) -> Result<()> {
        if self.worker.as_ref().unwrap().is_finished() {
            return Err("producer observer stopped unexpectedly".into());
        }
        let s = self.session.lock().unwrap();
        let now = monotonic_ns()?;
        let counts = s.counts;
        let id = s.id.clone();
        let pid = s.pid;
        let mut cut = if incident {
            Some(s.pending.clone().ok_or("missing incident")?)
        } else {
            None
        };
        let events = if let Some(c) = &mut cut {
            std::mem::take(&mut c.events)
        } else {
            s.history.clone()
        };
        drop(s);
        let mut meta = db.prepare("INSERT INTO run_meta VALUES (?1,?2)")?;
        meta.execute(("producer_session", id))?;
        for (k, v) in [
            ("producer_pid", u64::from(pid)),
            ("producer_evicted", counts.evicted),
            ("producer_rejected", counts.rejected),
            ("producer_late", counts.late),
            ("incident_overlaps", counts.overlaps),
            ("incident_failures", counts.failures),
            ("incidents_published", counts.published),
            (
                "producer_observed_ns",
                cut.as_ref()
                    .map_or(now, |c| now.min(c.detected.saturating_add(TAIL_NS))),
            ),
        ] {
            meta.execute((k, Unsigned(v)))?;
        }
        let mut insert =
            db.prepare("INSERT INTO producer_event VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")?;
        for e in events {
            insert.execute(params![
                Unsigned(e.key.source),
                Unsigned(e.key.window),
                Unsigned(e.key.sequence),
                e.kind,
                Timestamp(e.start),
                e.end.map(Timestamp),
                Unsigned(e.tid),
                Timestamp(e.thread_start),
                e.correlation.map(Unsigned),
                e.unit.map(Unsigned),
                e.task.map(Unsigned),
                e.expected.map(Timestamp),
                e.submitted.map(Timestamp),
                e.presentation,
                e.presented.map(Timestamp),
                e.callback.map(Timestamp),
                e.clipped
            ])?;
        }
        if let Some(c) = cut {
            db.execute(
                "INSERT INTO incident VALUES (1,?,?,?,?,?,?,?,?)",
                params![
                    Unsigned(c.key.source),
                    Unsigned(c.key.window),
                    Unsigned(c.key.sequence),
                    Timestamp(c.crossing),
                    Timestamp(c.detected),
                    Timestamp(now),
                    now >= c.detected.saturating_add(TAIL_NS),
                    Unsigned(counts.published)
                ],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_history_outlives_rollover_and_late_evidence_has_a_deadline() {
        let mut state = Session {
            id: "abc".into(),
            pid: 1,
            start: 1,
            rolling: true,
            history: VecDeque::new(),
            pending: None,
            counts: Counts::default(),
            stop: false,
        };
        let mut p = Producer {
            source: 1,
            ..Default::default()
        };
        let begin = |n| EventRequest::Begin {
            session: "abc".into(),
            pid: 1,
            source: 1,
            window: 1,
            sequence: n,
            kind: "frame".into(),
            start_ns: 3,
            tid: 2,
            thread_start_ns: 1,
            expected_ns: Some(9),
            threshold_ns: (n <= 2).then_some(10),
            correlation: None,
            unit_id: None,
            runtime_id: None,
            clipped: false,
        };
        let end = |n| EventRequest::End {
            session: "abc".into(),
            pid: 1,
            source: 1,
            window: 1,
            sequence: n,
            end_ns: 15,
            submitted_ns: Some(14),
        };
        for n in 1..=2 {
            state.apply(&mut p, begin(n), 4, 1).unwrap();
        }
        state.tick(13);
        assert_eq!(state.counts.overlaps, 1);
        for n in 3..=HISTORY as u64 + 2 {
            state.apply(&mut p, begin(n), 14, 1).unwrap();
        }
        assert_eq!(state.counts.evicted, 2);
        state.apply(&mut p, end(1), 15, 1).unwrap();
        assert!(state.apply(&mut p, end(2), 16 + TAIL_NS, 1).is_err());
        assert!(state.apply(&mut p, begin(1), 16 + TAIL_NS, 1).is_err());
        state.tick(600_000_000_016);
        let cut = state.pending.unwrap();
        assert_eq!(cut.events.len(), 2);
        assert_eq!(cut.events[0].submitted, Some(14));
        assert_eq!(cut.events[1].end, None);
    }
}
