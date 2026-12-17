use super::super::{fallback_sources, sources};
use super::{IO_WAIT, State, at_socket, edit, eval_control, socket_path};
#[path = "dev_replays.rs"]
mod pending;
use crate::eval::{
    EvalDiagnostic, EvalHistory, EvalReceipt, EvalReplaySpec, EvalWireRequest, OverlayDiffEntry,
    ReplayEventEntry,
};
use crate::launcher::session::EVENT_META_BYTES_MAX;
use crate::request::launch::dev::calls::{CallRecord, format_call_line, read_persisted_calls};
use hirsel_cli_launcher::operator_cli::wait::Wait;
use hirsel_cli_output::Failure;
use hirsel_core_ids::hex;
pub(super) use pending::Replays;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

pub(super) const CALLS_CMD: &[u8] = b"calls";
pub(super) const REPLAY_PREFIX: &[u8] = b"replay ";
const MAX_CONCURRENT_REPLAY: usize = 8;
const REPLAY_IO_WAIT: Duration = Duration::from_secs(90);
const SETTLE_POLL: Duration = Duration::from_millis(20);

static ACTIVE_REPLAYS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ReplayWireRequest {
    selector: String,
    project: String,
    latest: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReplayMode {
    Exact,
    Latest,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ReplayWireReply {
    pub(crate) exit_code: i32,
    pub(crate) seq: u64,
    pub(crate) entry_path: String,
    pub(crate) entry_kind: String,
    pub(crate) mode: ReplayMode,
    pub(crate) requested_head: Option<u64>,
    pub(crate) effective_head: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) old_outcome: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) new_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) new_json: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) diff: Vec<OverlayDiffEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) events: Vec<ReplayEventEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) refused: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) diagnostics: Vec<EvalDiagnostic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) causes: Vec<String>,
    pub(crate) receipt: EvalReceipt,
}

fn empty_receipt(status: &str) -> EvalReceipt {
    EvalReceipt {
        status: status.to_owned(),
        cap: None,
        steps: 0,
        peak_bytes: 0,
        rows_read: 0,
        bytes_read: 0,
        exchanges: 0,
        check_ms: 0.0,
        eval_ms: 0.0,
        warm: false,
        notes: Vec::new(),
    }
}

fn refused_reply(
    mode: ReplayMode,
    record: Option<&CallRecord>,
    requested_head: Option<u64>,
    old_outcome: Option<Value>,
    reason: String,
) -> ReplayWireReply {
    ReplayWireReply {
        exit_code: 1,
        seq: record.map_or(0, |r| r.seq),
        entry_path: record.map(|r| r.entry_path.clone()).unwrap_or_default(),
        entry_kind: record.map(|r| r.entry_kind.clone()).unwrap_or_default(),
        mode,
        requested_head,
        effective_head: None,
        old_outcome,
        new_value: None,
        new_json: None,
        diff: Vec::new(),
        events: Vec::new(),
        refused: Some(reason),
        diagnostics: Vec::new(),
        causes: Vec::new(),
        receipt: empty_receipt("refused"),
    }
}

pub(super) fn serve_calls(mut peer: UnixStream, state: &State) -> io::Result<()> {
    let calls: Vec<CallRecord> = state
        .calls
        .as_ref()
        .map(|ring| ring.lock().unwrap().list())
        .unwrap_or_default();
    let reply = json!({ "calls": calls });
    serde_json::to_writer(&mut peer, &reply)?;
    Ok(())
}

pub(super) fn spawn_serve_replay(peer: UnixStream, state: State, body: Vec<u8>) -> io::Result<()> {
    let mut refusal = peer.try_clone()?;
    if let Err(why) = eval_control::spawn_admitted(
        &ACTIVE_REPLAYS,
        MAX_CONCURRENT_REPLAY,
        "replay",
        move || {
            let _ = serve_replay(peer, &state, &body);
        },
    ) {
        let reply = refused_reply(ReplayMode::Exact, None, None, None, why);
        let _ = serde_json::to_writer(&mut refusal, &reply);
    }
    Ok(())
}

fn serve_replay(mut peer: UnixStream, state: &State, body: &[u8]) -> io::Result<()> {
    hirsel_host_tools::socket_option(peer.set_write_timeout(Some(REPLAY_IO_WAIT)))?;
    let req: ReplayWireRequest = match serde_json::from_slice(body) {
        Ok(req) => req,
        Err(error) => {
            let reply = refused_reply(
                ReplayMode::Exact,
                None,
                None,
                None,
                format!("malformed dev replay request: {error}"),
            );
            serde_json::to_writer(&mut peer, &reply)?;
            return Ok(());
        }
    };
    let reply = execute_replay(state, &req, |input| {
        eval_control::eval_on_worker(state, input)
    });
    serde_json::to_writer(&mut peer, &reply)?;
    Ok(())
}

fn project_edit_stamp(project: &Path) -> (String, bool) {
    match sources(project) {
        Ok(s) => (edit(&s.files), true),
        Err(_) => (edit(&fallback_sources(project)), false),
    }
}

pub(crate) fn validate_event_meta_reply(raw: &[u8]) -> Result<u64, String> {
    let mut at = 0usize;
    let take_u32 = |at: &mut usize| -> Result<u32, String> {
        let bytes: [u8; 4] = raw
            .get(*at..*at + 4)
            .ok_or_else(|| "malformed serving Place event metadata".to_owned())?
            .try_into()
            .map_err(|_| "malformed serving Place event metadata".to_owned())?;
        *at += 4;
        Ok(u32::from_le_bytes(bytes))
    };
    let take_u64 = |at: &mut usize| -> Result<u64, String> {
        let bytes: [u8; 8] = raw
            .get(*at..*at + 8)
            .ok_or_else(|| "malformed serving Place event metadata".to_owned())?
            .try_into()
            .map_err(|_| "malformed serving Place event metadata".to_owned())?;
        *at += 8;
        Ok(u64::from_le_bytes(bytes))
    };
    let take_bytes = |at: &mut usize| -> Result<usize, String> {
        let len = usize::try_from(take_u32(at)?)
            .map_err(|_| "malformed serving Place event metadata".to_owned())?;
        if raw.get(*at..*at + len).is_none() {
            return Err("malformed serving Place event metadata".to_owned());
        }
        *at += len;
        Ok(len)
    };
    match take_u32(&mut at)? {
        0 => {
            let activation = take_u64(&mut at)?;
            let writer_count = take_u32(&mut at)?;
            for _ in 0..writer_count {
                take_bytes(&mut at)?;
                let _number = take_u32(&mut at)?;
                let recovery = take_u32(&mut at)?;
                if recovery > 2 {
                    return Err("malformed serving Place event metadata".to_owned());
                }
                let _count = take_u32(&mut at)?;
                let _byte_count = take_u64(&mut at)?;
            }
            let feed_count = take_u32(&mut at)?;
            for _ in 0..feed_count {
                take_bytes(&mut at)?;
                let _number = take_u32(&mut at)?;
                take_bytes(&mut at)?;
            }
            if at != raw.len() {
                return Err("malformed serving Place event metadata".to_owned());
            }
            Ok(activation)
        }
        1 => {
            let reason = match take_u32(&mut at)? {
                0 => "serving Place denied event metadata request".to_owned(),
                1 => {
                    let activation = take_u64(&mut at)?;
                    format!(
                        "serving Place is in cutover or switched activation (activation {activation}); retry replay"
                    )
                }
                2 => {
                    let needed = take_u64(&mut at)?;
                    let allowed = take_u64(&mut at)?;
                    format!(
                        "serving Place event metadata ({needed} bytes) exceeds limit ({allowed} bytes)"
                    )
                }
                3 => "serving Place is busy and could not serve event metadata".to_owned(),
                _ => return Err("malformed serving Place event metadata".to_owned()),
            };
            if at != raw.len() {
                return Err("malformed serving Place event metadata".to_owned());
            }
            Err(reason)
        }
        _ => Err("malformed serving Place event metadata".to_owned()),
    }
}

fn fetch_event_meta(state: &State, want: u64) -> Result<(u64, Vec<u8>), String> {
    let endpoint = state.desk.lock().unwrap().clone();
    let Some(endpoint) = endpoint else {
        return Err(
            "replaying an event-emitting writer needs a serving Place for registered event limits and feeds"
                .to_owned(),
        );
    };
    let ask = state.desk_ask.fetch_add(1, Ordering::Relaxed) + 1;
    let raw = endpoint
        .event_meta(ask, want, EVENT_META_BYTES_MAX, IO_WAIT)
        .map_err(|why| format!("could not read serving Place event metadata: {why}"))?;
    let activation = validate_event_meta_reply(&raw)?;
    Ok((activation, raw))
}

fn execute_replay(
    state: &State,
    req: &ReplayWireRequest,
    evaluate: impl FnOnce(EvalWireRequest) -> crate::eval::EvalWireReply,
) -> ReplayWireReply {
    let mode = if req.latest {
        ReplayMode::Latest
    } else {
        ReplayMode::Exact
    };
    let Some(ring) = &state.calls else {
        return refused_reply(
            mode,
            None,
            None,
            None,
            "call ring is not enabled on this dev session".into(),
        );
    };
    let record = match ring.lock().unwrap().get(&req.selector) {
        Ok(rec) => rec,
        Err(why) => return refused_reply(mode, None, None, None, why),
    };
    let old_outcome = record
        .outcome_json
        .clone()
        .or_else(|| Some(Value::String(record.outcome_tag.clone())));
    if !matches!(record.entry_kind.as_str(), "Query" | "Transact" | "Compute") {
        let why = format!(
            "{} entries require a recorded run and hirsel tape replay",
            record.entry_kind
        );
        return refused_reply(mode, Some(&record), None, old_outcome, why);
    }
    let reads_store = record.entry_kind != "Compute";
    let lease = match (reads_store, state.history()) {
        (false, _) => None,
        (true, None) => {
            let why = "dev history is disabled (host.dev.desk.timeline_bytes = 0), \
                       and replaying a Store call reads its captured Store state"
                .to_owned();
            return refused_reply(mode, Some(&record), None, old_outcome, why);
        }
        (true, Some(history)) => {
            history.catch_up(Duration::from_secs(5));
            let leased = match mode {
                ReplayMode::Exact => history.lease_call(&record, Instant::now()),
                ReplayMode::Latest => history.lease_latest(Instant::now()),
            };
            match leased {
                Ok(lease) => Some(std::sync::Arc::new(lease)),
                Err(why) => {
                    let why = match mode {
                        ReplayMode::Exact => format!(
                            "exact replay unavailable: {}; \
                             rerun with --latest to replay against the latest captured state",
                            why.0
                        ),
                        ReplayMode::Latest => format!("latest replay unavailable: {}", why.0),
                    };
                    let requested = history.bound_head(&record);
                    return refused_reply(mode, Some(&record), requested, old_outcome, why);
                }
            }
        }
    };
    let requested_head = match (&lease, mode) {
        (Some(lease), ReplayMode::Exact) => lease.receipt().map(|receipt| receipt.head),
        _ => state
            .history()
            .and_then(|history| history.bound_head(&record)),
    };
    let mut eval_req = EvalWireRequest {
        source: String::new(),
        is_module: false,
        in_package: Some(req.project.clone()),
        dev_dir: reads_store.then(|| req.project.clone()),
        what_if: record.entry_kind == "Transact",
        ..EvalWireRequest::default()
    };
    let history = match &lease {
        None => None,
        Some(lease) => {
            let image = lease.image();
            if image.resolved_len() > eval_req.byte_limit {
                let why = format!(
                    "the captured Store state ({} bytes) exceeds the replay byte limit ({} bytes)",
                    image.resolved_len(),
                    eval_req.byte_limit
                );
                return refused_reply(mode, Some(&record), requested_head, old_outcome, why);
            }
            eval_req.at_selector = Some(format!("version:0,{}", image.head()));
            Some(match lease.receipt() {
                Some(receipt) => EvalHistory {
                    token: lease.token(),
                    version: receipt.call_version,
                    at: receipt.at,
                    seed: receipt.seed,
                    trace_hex: hex::encode(receipt.trace),
                },
                None => EvalHistory {
                    token: lease.token(),
                    version: image.head(),
                    at: image.wall_ms(),
                    seed: 0,
                    trace_hex: hex::encode(&[0; 4]),
                },
            })
        }
    };
    let project_path = Path::new(&req.project);
    let before_edit = project_edit_stamp(project_path);
    let event_meta = if record.entry_kind == "Transact" {
        Some(fetch_event_meta(state, 0))
    } else {
        None
    };
    let (event_meta_hex, event_meta_error, event_meta_activation) = match event_meta {
        Some(Ok((activation, raw))) => (Some(hex::encode(&raw)), None, Some(activation)),
        Some(Err(why)) => (None, Some(why), None),
        None => (None, None, None),
    };
    // Both output formats ask for the same evaluation. Queue it only once
    // on the serial compiler, after each reader has proved its own inputs.
    let pending = lease
        .as_ref()
        .filter(|_| before_edit.1 && event_meta_error.is_none())
        .map(|lease| {
            state.replays.join(
                lease,
                &record,
                &req.project,
                &before_edit.0,
                event_meta_hex.as_deref(),
            )
        });
    eval_req.replay = Some(EvalReplaySpec {
        entry_path: record.entry_path.clone(),
        entry_kind: record.entry_kind.clone(),
        args_hex: record.args_hex.clone(),
        caller_issuer: record.caller_issuer,
        caller_subject_hex: record.caller_subject_hex.clone(),
        history,
        event_meta_hex,
        event_meta_error,
    });
    let eval_reply = match pending {
        Some(work) => work.evaluate(|| evaluate(eval_req)),
        None => evaluate(eval_req),
    };
    if let Some(lease) = &lease
        && !state
            .history()
            .is_some_and(|history| history.holds(lease, Instant::now()))
    {
        let why = "the Store was restored or reset while the replay ran; its result is discarded"
            .to_owned();
        return refused_reply(mode, Some(&record), requested_head, old_outcome, why);
    }
    if eval_reply.exit_code == 0 {
        if project_edit_stamp(project_path) != before_edit {
            let why = "the source changed while the replay ran; rerun to replay against a consistent generation"
                .to_owned();
            return refused_reply(mode, Some(&record), requested_head, old_outcome, why);
        }
        if let Some(activation) = event_meta_activation
            && let Err(why) = fetch_event_meta(state, activation)
        {
            return refused_reply(mode, Some(&record), requested_head, old_outcome, why);
        }
    }
    let effective_head = lease.as_ref().map(|lease| lease.image().head());
    drop(lease);

    ReplayWireReply {
        exit_code: eval_reply.exit_code,
        seq: record.seq,
        entry_path: record.entry_path,
        entry_kind: record.entry_kind,
        mode,
        requested_head,
        effective_head,
        old_outcome,
        new_value: eval_reply.value,
        new_json: eval_reply.json,
        diff: eval_reply.diff,
        events: eval_reply.events,
        refused: None,
        diagnostics: eval_reply.diagnostics,
        causes: eval_reply.causes,
        receipt: eval_reply.receipt,
    }
}

fn exchange_socket(
    project: &Path,
    payload: &[u8],
    read_wait: Duration,
) -> Result<Option<Vec<u8>>, String> {
    let socket = socket_path(project).map_err(|e| e.to_string())?;
    let mut stream = match at_socket(&socket, |p| UnixStream::connect(p)) {
        Ok(stream) => stream,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e.to_string()),
    };
    let peer = hirsel_host_tools::peer_uid(&stream).map_err(|e| e.to_string())?;
    if peer != crate::operator::operator_uid() {
        return Err("dev socket has a different peer UID".into());
    }
    hirsel_host_tools::socket_option(stream.set_read_timeout(Some(read_wait)))
        .map_err(|e| e.to_string())?;
    hirsel_host_tools::socket_option(stream.set_write_timeout(Some(IO_WAIT)))
        .map_err(|e| e.to_string())?;
    stream.write_all(payload).map_err(|e| e.to_string())?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    let max_reply = (crate::operator::MAX_FRAME as u64).max(4 << 20);
    stream
        .take(max_reply)
        .read_to_end(&mut response)
        .map_err(|e| e.to_string())?;
    Ok(Some(response))
}

pub(super) fn run_calls(directory: Option<&str>, machine: bool) -> i32 {
    let project = match fs::canonicalize(directory.unwrap_or(".")) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("hirsel dev calls: invalid directory: {e}");
            return 1;
        }
    };
    let calls = match exchange_socket(&project, CALLS_CMD, IO_WAIT) {
        Ok(Some(bytes)) if !bytes.is_empty() => match serde_json::from_slice::<Value>(&bytes) {
            Ok(val) => {
                serde_json::from_value::<Vec<CallRecord>>(val["calls"].clone()).unwrap_or_default()
            }
            Err(e) => {
                eprintln!("hirsel dev calls: malformed reply: {e}");
                return 1;
            }
        },
        Ok(_) => match read_persisted_calls(&project) {
            Ok(Some(list)) => list,
            Ok(None) => {
                eprintln!(
                    "hirsel dev calls: no live dev session or recorded calls for {}",
                    project.display()
                );
                return 75;
            }
            Err(e) => {
                eprintln!("hirsel dev calls: could not read calls.ring: {e}");
                return 1;
            }
        },
        Err(why) => {
            eprintln!("hirsel dev calls: {why}");
            return 1;
        }
    };

    if machine {
        println!(
            "{}",
            serde_json::to_string(&json!({ "calls": calls })).expect("calls JSON serializes")
        );
    } else if calls.is_empty() {
        println!("(no calls recorded yet)");
    } else {
        for rec in &calls {
            println!("{}", format_call_line(rec));
        }
    }
    0
}

fn send_replay(project: &Path, selector: &str, latest: bool) -> Result<ReplayWireReply, String> {
    let req = ReplayWireRequest {
        selector: selector.to_owned(),
        project: project.to_string_lossy().into_owned(),
        latest,
    };
    let mut payload = Vec::from(REPLAY_PREFIX);
    serde_json::to_writer(&mut payload, &req).map_err(|e| e.to_string())?;
    let Some(bytes) = exchange_socket(project, &payload, REPLAY_IO_WAIT)? else {
        return Err(format!(
            "no live hirsel dev session for {}",
            project.display()
        ));
    };
    if bytes.is_empty() {
        return Err("dev session closed the replay connection".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("malformed dev replay reply: {e}"))
}

fn render_replay(reply: &ReplayWireReply, machine: bool) -> io::Result<()> {
    write_replay(reply, machine, hirsel_guard::output::stdout().lock())
}

fn write_replay(reply: &ReplayWireReply, machine: bool, mut out: impl Write) -> io::Result<()> {
    if machine {
        serde_json::to_writer(&mut out, reply)?;
        out.write_all(b"\n")?;
        return out.flush();
    }
    if let Some(reason) = &reply.refused {
        writeln!(out, "refused: {reason}")?;
        return out.flush();
    }
    let head = |v: Option<u64>| v.map_or_else(|| "-".to_owned(), |v| format!("v{v}"));
    let mode = match reply.mode {
        ReplayMode::Exact => "exact",
        ReplayMode::Latest => "latest",
    };
    let heads = format!(
        "requested {} effective {} ({mode})",
        head(reply.requested_head),
        head(reply.effective_head)
    );
    if !reply.diagnostics.is_empty() || (reply.exit_code != 0 && !reply.causes.is_empty()) {
        writeln!(out, "replay #{} {} {heads}", reply.seq, reply.entry_path)?;
        for d in &reply.diagnostics {
            writeln!(out, "error[{}]: {}", d.rule, d.message)?;
        }
        for cause in &reply.causes {
            writeln!(out, "error[EVAL]: {cause}")?;
        }
        return out.flush();
    }
    let old = reply
        .old_outcome
        .as_ref()
        .map(|v| serde_json::to_string(v).unwrap_or_default())
        .unwrap_or_else(|| "?".into());
    let new = reply.new_value.as_deref().unwrap_or("<none>");
    writeln!(
        out,
        "replay #{} {} {heads} : {} -> {}",
        reply.seq, reply.entry_path, old, new
    )?;
    for entry in &reply.diff {
        match entry.kind.as_str() {
            "added" => writeln!(
                out,
                "  + {} {} {}",
                entry.collection,
                entry.key_hex,
                entry.after_hex.as_deref().unwrap_or("")
            )?,
            "changed" => writeln!(
                out,
                "  ~ {} {} {} -> {}",
                entry.collection,
                entry.key_hex,
                entry.before_hex.as_deref().unwrap_or(""),
                entry.after_hex.as_deref().unwrap_or("")
            )?,
            "removed" => writeln!(
                out,
                "  - {} {} {}",
                entry.collection,
                entry.key_hex,
                entry.before_hex.as_deref().unwrap_or("")
            )?,
            _ => {}
        }
    }
    for event in &reply.events {
        writeln!(
            out,
            "  ! event feed#{} topic={} payload={} ({}B)",
            event.feed_id, event.topic_hex, event.payload_hex, event.payload_bytes
        )?;
    }
    out.flush()
}

pub(super) fn run_replay(
    selector: Option<&str>,
    directory: Option<&str>,
    latest: bool,
    watch: bool,
    machine: bool,
) -> i32 {
    let Some(selector) = selector else {
        eprintln!("hirsel dev replay: requires SEQ or `last`");
        return 2;
    };
    let project = match fs::canonicalize(directory.unwrap_or(".")) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("hirsel dev replay: invalid directory: {e}");
            return 1;
        }
    };

    // Arm the file watcher and baseline edit stamp BEFORE emitting line 1 so
    // an immediate edit triggered by observing line 1 is never missed.
    let mut watch_state = if watch {
        let wait = match Wait::start(None) {
            Ok(w) => w,
            Err(Failure { refusal, .. }) => {
                eprintln!("hirsel dev replay: {}", refusal.message);
                return 1;
            }
        };
        let fallback = fallback_sources(&project);
        let files = sources(&project)
            .map(|s| s.files)
            .unwrap_or_else(|_| fallback.clone());
        let watcher =
            match super::super::notifications::Watch::open(files.iter().chain(&fallback), false) {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("hirsel dev replay: watch failed: {e}");
                    return 1;
                }
            };
        let last_edit = edit(&files);
        Some((wait, fallback, files, watcher, last_edit))
    } else {
        None
    };

    let first = match send_replay(&project, selector, latest) {
        Ok(reply) => reply,
        Err(why) => {
            if machine {
                println!("{}", json!({ "exit_code": 75, "refused": why }));
            } else {
                eprintln!("hirsel dev replay: {why}");
            }
            return 75;
        }
    };
    if render_replay(&first, machine).is_err() {
        return 0;
    }
    let Some((wait, fallback, mut files, mut watcher, mut last_edit)) = watch_state.take() else {
        return first.exit_code;
    };
    if first.refused.is_some() {
        return first.exit_code;
    }

    // Pin the resolved concrete sequence number for subsequent watch iterations
    // so new live calls don't shift `last` while iterating on a fix.
    let pinned_selector = first.seq.to_string();

    while wait.remaining().is_ok() {
        let wake = match watcher.wait(Duration::from_millis(100)) {
            Ok(w) => w,
            Err(_) => break,
        };
        if wake == super::super::notifications::Wake::Reconcile {
            if let Ok(found) = sources(&project) {
                files = found.files;
                if let Ok(next_watch) =
                    super::super::notifications::Watch::open(files.iter().chain(&fallback), false)
                {
                    watcher = next_watch;
                }
            }
        }
        let current_edit = edit(&files);
        if current_edit == last_edit {
            continue;
        }
        settled(&project, &files, &current_edit, &wait);
        last_edit = current_edit;
        match send_replay(&project, &pinned_selector, latest) {
            Ok(reply) => {
                if render_replay(&reply, machine).is_err() {
                    break;
                }
                if reply.refused.is_some() {
                    return reply.exit_code;
                }
            }
            Err(_) => break,
        }
    }
    0
}

fn settled(project: &Path, files: &[PathBuf], stamp: &str, wait: &Wait) {
    let Ok(socket) = socket_path(project) else {
        return;
    };
    while wait.remaining().is_ok() && edit(files) == stamp {
        match hirsel_cli_launcher::dev_client::query(&socket, stamp.as_bytes()) {
            Ok(Some(reply)) => match hirsel_cli_launcher::dev_client::outcome(&reply) {
                Ok(None | Some(super::Outcome::Building)) => {}
                _ => return,
            },
            _ => return,
        }
        thread::sleep(SETTLE_POLL);
    }
}
