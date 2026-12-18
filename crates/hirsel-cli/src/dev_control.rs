use super::{
    CONTROL_POLL, Error, STOP, checkpoint, fallback_sources, link, served, source_state, sources,
    stopped,
};
use crate::launcher::{dev::DeskEndpoint, session::InstallRefusal};
use hirsel_cli_launcher::operator_cli::wait::Wait;
use hirsel_cli_output::{Envelope, Failure};
use hirsel_envelope::StreamKind;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    io::{self, Read, Write},
    net::SocketAddr,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "dev_control_calls.rs"]
mod calls_control;
#[path = "dev_control_desk.rs"]
mod desk;
#[path = "dev_control_eval.rs"]
mod eval_control;
pub(crate) use eval_control::{eval_on_dev, has_live_dev, history_image};
pub(crate) use hirsel_cli_launcher::dev_client::desk_exchange;
use hirsel_cli_launcher::dev_client::{
    DESK_HEADER_BYTES, DESK_PREFIX, IO_WAIT, MESSAGE_BYTES, outcome, present_edit_diagnostic,
    project, query, write_record,
};
pub(super) use hirsel_cli_launcher::dev_client::{Outcome, at_socket, record, socket_path};

const RECEIPTS: usize = 64;
pub(super) fn edit(paths: &[PathBuf]) -> String {
    edit_state(paths, &source_state(paths))
}

pub(super) fn edit_state(paths: &[PathBuf], state: &[super::directory::SourceStamp]) -> String {
    let mut hash = Sha256::new();
    for (path, metadata) in paths.iter().zip(state) {
        let bytes = path.as_os_str().as_encoded_bytes();
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
        hash.update(serde_json::to_vec(&metadata).unwrap());
    }
    hirsel_core_ids::hex::encode(&hash.finalize())
}

#[derive(Clone)]
pub(super) struct State {
    session: Arc<Mutex<Session>>,
    pub(super) first_failure: crate::launcher::dev::FirstChildFailure,
    link: Option<link::Control>,
    addresses: Arc<Value>,
    desk: Arc<Mutex<Option<DeskEndpoint>>>,
    desk_ask: Arc<AtomicU64>,
    served: Arc<Mutex<Option<served::Served>>>,
    jobs: checkpoint::Jobs,
    pub(super) compiler: Arc<super::compiler::Slot>,
    member: String,
    libraries: Option<String>,
    timing: crate::launch_settings::DevTiming,
    pub(super) calls: Option<super::calls::SharedCallRing>,
    replays: Arc<calls_control::Replays>,
    history: Option<Arc<super::history::DevHistory>>,
}

// Every serving crash in the session: the first keeps the initiating failure
// visible after later restarts overwrite the last.
struct Crashes {
    count: u64,
    first: Value,
    last: Value,
}

struct Session {
    id: String,
    counter: u64,
    active: Option<Value>,
    sdk: Value,
    receipts: VecDeque<Receipt>,
    crashes: Option<Crashes>,
    stopping: bool,
}

#[derive(Serialize)]
#[serde(tag = "kind")]
pub(super) enum Cause {
    CompilerDiagnostic {
        diagnostic: Box<hirsel_envelope::Diagnostic>,
    },
    InstallRefused {
        #[serde(serialize_with = "install_reason")]
        reason: InstallRefusal,
    },
    Failure {
        summary: &'static str,
    },
}

impl Cause {
    fn refusal(&self) -> hirsel_envelope::StreamRefusal {
        use hirsel_envelope::{ExitClass, Refusal, RefusalCode, RetryPolicy, StreamRefusal};
        let (code, message, diagnostics) = match self {
            Self::CompilerDiagnostic { diagnostic } => (
                RefusalCode::BuildRefused,
                diagnostic.message.clone(),
                vec![(**diagnostic).clone()],
            ),
            Self::InstallRefused { reason } => (
                RefusalCode::InstallRefused,
                format!("install refused: {}", install_label(reason)),
                vec![],
            ),
            Self::Failure { summary } => (RefusalCode::EditFailed, (*summary).to_owned(), vec![]),
        };
        StreamRefusal::from_parts(
            Refusal::new(code, ExitClass::Negative, message, RetryPolicy::None, None),
            diagnostics,
        )
    }
}

fn install_reason<S: serde::Serializer>(
    reason: &InstallRefusal,
    out: S,
) -> Result<S::Ok, S::Error> {
    out.serialize_str(install_label(reason))
}

fn install_label(reason: &InstallRefusal) -> &'static str {
    match reason {
        InstallRefusal::Held => "Held",
        InstallRefusal::Store => "Store",
        InstallRefusal::Place => "Place",
        InstallRefusal::Migration => "Migration",
        InstallRefusal::Current => "Current",
        InstallRefusal::Identity => "Identity",
        InstallRefusal::Capacity => "Capacity",
        InstallRefusal::Config => "Config",
        InstallRefusal::WrongVersion(_) => "WrongVersion",
        InstallRefusal::Predecessor(_) => "Predecessor",
        InstallRefusal::Unsettled => "Unsettled",
    }
}

#[derive(Serialize)]
struct Attempt {
    edit: String,
    sequence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    release: Option<String>,
}

#[derive(Serialize)]
struct Receipt {
    attempted: Attempt,
    active: Option<Value>,
    superseded: Option<Value>,
    state: Outcome,
    #[serde(skip)]
    cause: Option<Cause>,
}

impl Receipt {
    fn value(&self) -> Value {
        let mut value = json!(self);
        if self.state == Outcome::Failed
            && let Some(cause) = &self.cause
        {
            value["cause"] = json!(cause);
            value["log"] = json!("hirsel dev stderr");
        }
        value
    }
}

impl State {
    pub(super) fn new(link: Option<link::Control>, addresses: Value) -> Self {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            first_failure: Default::default(),
            session: Arc::new(Mutex::new(Session {
                id: format!("{}-{}", std::process::id(), started.as_nanos()),
                counter: 0,
                active: None,
                sdk: Value::Null,
                receipts: VecDeque::new(),
                crashes: None,
                stopping: false,
            })),
            link,
            addresses: Arc::new(addresses),
            desk: Arc::new(Mutex::new(None)),
            desk_ask: Arc::new(AtomicU64::new(0)),
            served: Arc::new(Mutex::new(None)),
            jobs: checkpoint::Jobs::default(),
            compiler: Arc::default(),
            member: String::new(),
            libraries: None,
            timing: crate::launch_settings::DevTiming::resolve(&mut Default::default(), None)
                .expect("default dev timing"),
            calls: None,
            replays: Arc::default(),
            history: None,
        }
    }

    pub(super) fn set_compiler(
        &mut self,
        options: &super::Options,
        catalog: &super::packed::Catalog,
    ) {
        self.compiler = Arc::clone(&catalog.compiler);
        self.member.clone_from(&options.name);
        self.libraries = options.libraries();
        self.timing = options.timing;
    }

    pub(super) fn set_calls(&mut self, calls: super::calls::SharedCallRing) {
        self.calls = Some(calls);
    }

    pub(super) fn set_history(&mut self, history: Arc<super::history::DevHistory>) {
        self.history = Some(history);
    }

    pub(super) fn history(&self) -> Option<&Arc<super::history::DevHistory>> {
        self.history.as_ref()
    }

    pub(super) fn take_job(&self) -> Option<(checkpoint::Job, std::sync::mpsc::Sender<Value>)> {
        self.jobs.take()
    }

    pub(super) fn close_jobs(&self) {
        self.jobs.close();
    }

    pub(super) fn set_desk(&self, endpoint: Option<DeskEndpoint>) {
        *self.desk.lock().unwrap() = endpoint;
    }

    pub(super) fn session(&self) -> String {
        self.session.lock().unwrap().id.clone()
    }

    pub(super) fn active(&self, active: Option<Value>) {
        self.session.lock().unwrap().active = active;
    }

    pub(super) fn sdk(&self, status: Value) {
        self.session.lock().unwrap().sdk = status;
    }

    pub(super) fn served(&self, served: Option<served::Served>) {
        *self.served.lock().unwrap() = served;
    }

    pub(super) fn begin(&self, edit: String) -> io::Result<u64> {
        let mut state = self.session.lock().unwrap();
        let sequence = state
            .counter
            .checked_add(1)
            .ok_or_else(|| io::Error::other("dev edit sequence exhausted"))?;
        state.counter = sequence;
        let receipt = Receipt {
            attempted: Attempt {
                edit,
                sequence: sequence.to_string(),
                generation: None,
                release: None,
            },
            active: state.active.clone(),
            superseded: None,
            state: Outcome::Building,
            cause: None,
        };
        if state.receipts.len() == RECEIPTS {
            state.receipts.pop_front();
        }
        state.receipts.push_back(receipt);
        Ok(sequence)
    }

    /// Names the generation the latest edit attempts. A new attempt within the
    /// same cycle drops the release and cause recorded for an earlier one.
    pub(super) fn generation(&self, generation: u64) {
        if let Some(receipt) = self.session.lock().unwrap().receipts.back_mut() {
            let generation = Some(generation.to_string());
            if receipt.attempted.generation != generation {
                receipt.attempted.release = None;
                receipt.cause = None;
            }
            receipt.attempted.generation = generation;
        }
    }

    pub(super) fn release(&self, release: [u8; 32]) {
        if let Some(receipt) = self.session.lock().unwrap().receipts.back_mut() {
            receipt.attempted.release = Some(hirsel_core_ids::hex::encode(&release));
        }
    }

    pub(super) fn failed(&self, cause: Cause) {
        if let Some(receipt) = self.session.lock().unwrap().receipts.back_mut()
            && receipt.state == Outcome::Building
        {
            receipt.cause.get_or_insert(cause);
        }
    }

    pub(super) fn finish(
        &self,
        outcome: Outcome,
        superseded: Option<Value>,
    ) -> (Value, Option<hirsel_envelope::StreamRefusal>) {
        let mut state = self.session.lock().unwrap();
        let active = state.active.clone();
        let receipt = state.receipts.back_mut().expect("finish follows begin");
        receipt.active = active;
        receipt.superseded = superseded;
        receipt.state = outcome;
        if outcome != Outcome::Failed {
            receipt.cause = None;
        }
        (receipt.value(), receipt.cause.as_ref().map(Cause::refusal))
    }

    // Crashes belong to the serving session, independently of edit outcomes.
    pub(super) fn crashed(
        &self,
        generation: u64,
        reason: String,
        store_error: Option<String>,
    ) -> Value {
        let mut crash = json!({"generation":generation.to_string(), "reason":reason, "log":"hirsel dev stderr"});
        if let Some(message) = store_error {
            crash["store_error"] = message.into();
        }
        let mut session = self.session.lock().unwrap();
        match &mut session.crashes {
            Some(crashes) => {
                crashes.count += 1;
                crashes.last = crash.clone();
            }
            None => {
                session.crashes = Some(Crashes {
                    count: 1,
                    first: crash.clone(),
                    last: crash.clone(),
                });
            }
        }
        crash
    }

    pub(super) fn snapshot(&self) -> Value {
        let state = self.session.lock().unwrap();
        summary(&state, state.receipts.back())
    }
}

fn summary(state: &Session, receipt: Option<&Receipt>) -> Value {
    let mut value = receipt.map_or_else(
        || json!({"attempted":null, "superseded":null, "state":null}),
        Receipt::value,
    );
    value["active"] = json!(state.active);
    value["sdk"] = state.sdk.clone();
    value["stopping"] = json!(state.stopping);
    value
}

pub(super) struct Server {
    shutdown: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    path: PathBuf,
}

impl Server {
    pub(super) fn start(project: &Path, state: State) -> Result<Self, Error> {
        let path = socket_path(project)?;
        // The project's dev lock is held throughout this server's lifetime.
        match fs::remove_file(&path) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
        let listener = at_socket(&path, |p| UnixListener::bind(p))?;
        let mut server = Self {
            shutdown: Arc::new(AtomicBool::new(false)),
            worker: None,
            path,
        };
        fs::set_permissions(&server.path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let shutdown = Arc::clone(&server.shutdown);
        server.worker = Some(thread::Builder::new().spawn(move || {
            while !shutdown.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = serve(stream, &state);
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(CONTROL_POLL)
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
                    Err(_) => break,
                }
            }
        })?);
        Ok(server)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            #[expect(
                clippy::disallowed_methods,
                reason = "joined in drop: resuming the panic mid-unwind would abort, and the panic hook already reported it"
            )]
            let _ = worker.join();
        }
        let _ = fs::remove_file(&self.path);
    }
}

fn serve(mut peer: UnixStream, state: &State) -> io::Result<()> {
    if hirsel_host_tools::peer_uid(&peer)? != crate::operator::operator_uid() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // Darwin inherits O_NONBLOCK from the listener. Read through the
    // client's half-close under the existing timeout.
    peer.set_nonblocking(false)?;
    hirsel_host_tools::socket_option(peer.set_read_timeout(Some(IO_WAIT)))?;
    hirsel_host_tools::socket_option(peer.set_write_timeout(Some(IO_WAIT)))?;
    let mut request = Vec::new();
    let max_read = (crate::operator::MAX_FRAME as u64).max(MESSAGE_BYTES);
    (&mut peer).take(max_read).read_to_end(&mut request)?;
    if let Some(body) = request.strip_prefix(DESK_PREFIX) {
        return desk::serve(peer, state, body);
    }
    if let Some(body) = request.strip_prefix(eval_control::EVAL_PREFIX) {
        return eval_control::spawn_serve(peer, state.clone(), body.to_vec());
    }
    if let Some(body) = request.strip_prefix(eval_control::HISTORY_IMAGE_PREFIX) {
        return eval_control::serve_history_image(peer, state, body);
    }
    if request == calls_control::CALLS_CMD {
        return calls_control::serve_calls(peer, state);
    }
    if let Some(body) = request.strip_prefix(calls_control::REPLAY_PREFIX) {
        return calls_control::spawn_serve_replay(peer, state.clone(), body.to_vec());
    }
    if request == served::REQUEST {
        let current = state.served.lock().unwrap().clone();
        return served::answer(peer, current);
    }
    if request.len() as u64 > MESSAGE_BYTES {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let link = state.link.clone();
    let mut reply = match request.as_slice() {
        b"status" => {
            let session = state.session.lock().unwrap();
            summary(&session, session.receipts.back())
        }
        b"stop" => {
            let mut session = state.session.lock().unwrap();
            session.stopping = true;
            STOP.store(true, Ordering::Relaxed);
            summary(&session, session.receipts.back())
        }
        b"link open" => link
            .as_ref()
            .map(link::Control::open)
            .unwrap_or_else(|| json!({"address":null})),
        b"link cut" => link
            .as_ref()
            .map(link::Control::cut)
            .unwrap_or_else(|| json!({"address":null})),
        bytes if bytes.strip_prefix(b"link hold ").is_some() => {
            let direction =
                std::str::from_utf8(&bytes[10..]).map_err(|_| io::ErrorKind::InvalidInput)?;
            link.as_ref()
                .map(|control| control.hold(direction))
                .transpose()?
                .unwrap_or_else(|| json!({"address":null}))
        }
        bytes if bytes.starts_with(b"checkpoint ") => {
            checkpoint::request(&state.jobs, false, &bytes[11..])
        }
        bytes if bytes.starts_with(b"restore ") => {
            checkpoint::request(&state.jobs, true, &bytes[8..])
        }
        bytes if bytes.len() == 64 => {
            let session = state.session.lock().unwrap();
            let receipt = session
                .receipts
                .iter()
                .rev()
                .find(|entry| entry.attempted.edit.as_bytes() == bytes);
            receipt.map_or_else(|| summary(&session, None), Receipt::value)
        }
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    {
        let session = state.session.lock().unwrap();
        reply["stopping"] = json!(session.stopping || stopped());
        reply["session"] = json!(session.id);
        if let Some(crashes) = &session.crashes {
            reply["crashes"] = json!({
                "count": crashes.count.to_string(),
                "first": crashes.first,
                "last": crashes.last,
            });
        }
    }
    if let Some(change) = state.first_failure.get() {
        reply["first_child_startup_failure"] = child_payload(change);
    }
    reply["addresses"] = (*state.addresses).clone();
    serde_json::to_writer(&mut peer, &reply)?;
    Ok(())
}

fn run_control_helper(
    req: &hirsel_cli_args::Request<hirsel_cli_args::DevControlOption>,
    env: &mut Envelope,
    machine: bool,
) -> Result<i32, Failure> {
    use hirsel_cli_output::RefusalCode;
    use std::os::{
        fd::AsRawFd,
        unix::{
            fs::OpenOptionsExt,
            process::{CommandExt, ExitStatusExt},
        },
    };
    let (arg, dir) = match req.command.name {
        "dev link hold" | "dev checkpoint" | "dev restore" => (
            req.positional.as_deref(),
            req.arguments.first().map(String::as_str),
        ),
        _ => (None, req.positional.as_deref()),
    };
    let target =
        fs::canonicalize(dir.unwrap_or(".")).map_err(|e| Failure::input("directory", e))?;
    if !target.is_dir() {
        return Err(Failure::input("directory", "not a directory"));
    }
    env.set_target(json!({"kind":"dev","directory":target}));
    let compiler = hirsel_host_tools::compiler_executable().map_err(Failure::io)?;
    let installed = crate::toolchain::require_installation(&compiler, req.command.name, "")
        .map_err(|e| Failure::blocked(RefusalCode::Unavailable, &e.to_string()))?;
    let helper =
        crate::installed_helper(&installed, "dev-control", "dev control").map_err(Failure::io)?;
    let runtime = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(hirsel_host_tools::runtime_directory("hirsel").map_err(Failure::io)?)
        .and_then(|d| crate::launcher::above_launch_slots(d.as_raw_fd()))
        .map_err(Failure::io)?;
    let wait = Wait::start(None)?;
    let mut cmd = helper.command();
    cmd.current_dir(&target)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .args(machine.then_some("--json"))
        .arg(req.command.name)
        .args(arg);
    // SAFETY: only async-signal-safe dup2 runs between fork and exec; closure owns `runtime`.
    unsafe {
        cmd.pre_exec(move || {
            let slot = hirsel_core_ids::launch::FIRST_INHERITED_FD;
            (libc::dup2(runtime.as_raw_fd(), slot) >= 0)
                .then_some(())
                .ok_or_else(io::Error::last_os_error)
        });
    }
    let mut child = cmd.spawn().map_err(Failure::io)?;
    drop(helper);
    let mut pause = std::time::Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(Failure::io)? {
            break status;
        }
        wait.remaining().inspect_err(|_| {
            let _ = child.kill();
            let _ = child.wait();
        })?;
        thread::sleep(pause);
        pause = (pause * 2).min(CONTROL_POLL);
    };
    match status.code() {
        Some(code @ (0 | 1 | 2 | 74 | 75)) => Ok(code),
        _ if wait.remaining().is_err() || status.signal() == Some(libc::SIGINT) => Err(
            Failure::blocked(RefusalCode::Interrupted, "observer detached"),
        ),
        _ => Err(Failure::io(io::Error::other(format!(
            "dev control helper exited abnormally ({status})"
        )))),
    }
}

pub(crate) fn run(req: hirsel_cli_args::Request<hirsel_cli_args::DevControlOption>) -> i32 {
    use hirsel_cli_output::{ContractMode, RefusalCode};
    let mut env = Envelope::read(req.command.name);
    env.contract = ContractMode::Wait;
    let machine = req
        .options
        .contains(&hirsel_cli_args::DevControlOption::Json);
    if req.command.name == "dev calls" {
        return calls_control::run_calls(req.positional.as_deref(), machine);
    }
    if req.command.name == "dev replay" {
        let watch = req
            .options
            .contains(&hirsel_cli_args::DevControlOption::DevWatch);
        let latest = req
            .options
            .contains(&hirsel_cli_args::DevControlOption::ReplayLatest);
        return calls_control::run_replay(
            req.positional.as_deref(),
            req.arguments.first().map(String::as_str),
            latest,
            watch,
            machine,
        );
    }
    if req.command.name == "dev trace" {
        let follow = req
            .options
            .contains(&hirsel_cli_args::DevControlOption::Follow);
        env.contract = if follow {
            ContractMode::Wait
        } else {
            ContractMode::Read
        };
        let directory = req.positional.as_deref().unwrap_or(".");
        let observed = fs::canonicalize(directory)
            .map_err(|error| Failure::input("directory", error))
            .and_then(|directory| {
                hirsel_cli_launcher::dev_telemetry::observe(&directory, follow, machine)
            });
        return match observed {
            Ok(()) => 0,
            Err(failure) => {
                env.fail(failure);
                if machine {
                    hirsel_cli_args::render::emit_stream_end(
                        json!({"kind":"dev_trace","directory":directory}),
                        &mut env.inner,
                    )
                } else {
                    env.render(false)
                }
            }
        };
    }
    if req.command.name != "dev wait" {
        return run_control_helper(&req, &mut env, machine).unwrap_or_else(|failure| {
            env.fail(failure);
            env.render(machine)
        });
    }
    let action = || -> Result<(), Failure> {
        let socket = project(req.positional.as_deref(), &mut env)?;
        let wait = Wait::start(None)?;
        let directory = Path::new(req.positional.as_deref().unwrap_or("."))
            .canonicalize()
            .map_err(Failure::io)?;
        let capture = || {
            edit(
                &sources(&directory)
                    .map(|s| s.files)
                    .unwrap_or_else(|_| fallback_sources(&directory)),
            )
        };
        let wanted = capture();
        loop {
            let reply = query(&socket, wanted.as_bytes())?.ok_or_else(|| {
                Failure::blocked(
                    RefusalCode::Unavailable,
                    "dev session ended before the selected edit finished",
                )
            })?;
            let state = outcome(&reply)?;
            let completed =
                reply["attempted"]["edit"] == wanted && state != Some(Outcome::Building);
            let interrupted = state == Some(Outcome::Interrupted) || reply["stopping"] == true;
            env.set_result(reply);
            if completed && state == Some(Outcome::Superseded) {
                return Err(Failure::blocked(
                    RefusalCode::Superseded,
                    "a newer save superseded the selected edit",
                ));
            }
            if completed && !interrupted {
                if state == Some(Outcome::Failed) {
                    return Err(Failure::negative(
                        RefusalCode::EditFailed,
                        "the selected edit did not activate",
                    ));
                }
                return Ok(());
            }
            if interrupted {
                return Err(Failure::blocked(
                    RefusalCode::Interrupted,
                    "the dev session is stopping",
                ));
            }
            if env.result_ref()["attempted"].is_null() && capture() != wanted {
                env.result_mut()["attempted"] = json!({"edit":wanted});
                return Err(Failure::blocked(
                    RefusalCode::Superseded,
                    "the selected edit changed before it was observed",
                ));
            }
            wait.poll()?;
        }
    };
    let mut action = action;
    if let Err(failure) = action() {
        env.fail(failure);
    }
    present_edit_diagnostic(&mut env);
    env.render(machine)
}

impl super::Supervisor<'_> {
    pub(super) fn lifecycle(
        &self,
        state: &str,
        mut payload: serde_json::Value,
    ) -> Result<(), Error> {
        payload["state"] = state.into();
        payload["listen"] = self.public.to_string().into();
        if self.options.json {
            record(Some(&self.options.name), StreamKind::Event, None, payload)?;
        } else if self.options.workspace || state != "Serving" {
            eprintln!("hirsel dev {}: {payload}", self.options.name);
        }
        Ok(())
    }
}

pub(super) fn announce_edge(json: bool, name: &str, address: SocketAddr) -> io::Result<()> {
    if json {
        let payload = json!({"event":"address","service":"edge","address":address.to_string()});
        return write_record(
            json!({"kind":"dev","edge":name}),
            StreamKind::Event,
            None,
            payload,
        );
    }
    let mut stdout = hirsel_guard::output::stdout().lock();
    writeln!(
        stdout,
        "hirsel dev listen service=edge address={address} edge={name}"
    )?;
    stdout.flush()
}

/// Announce a pending class review: a `class-approval` event, or its digest and each widened
/// field on stderr.
pub(super) fn announce_classes(json: bool, review: &super::classes::Review) -> io::Result<()> {
    if json {
        return write_record(
            json!({"kind":"dev"}),
            StreamKind::Event,
            None,
            review.event(),
        );
    }
    let mut stderr = io::stderr().lock();
    for w in &review.widened {
        writeln!(
            stderr,
            "hirsel dev class-approval member={} class={} widens={}",
            w.member, w.class, w.field
        )?;
    }
    writeln!(stderr, "hirsel dev class-approval digest={}", review.digest)?;
    stderr.flush()
}

pub(super) fn announce_prepared(
    json: bool,
    member: &str,
    param: &str,
    root: &[u8; 32],
) -> io::Result<()> {
    let recipe = hirsel_core_ids::hex::encode(root);
    if json {
        return write_record(
            json!({"kind":"dev"}),
            StreamKind::Event,
            None,
            json!({"event":"class-prepared", "member":member, "class":param, "recipe":recipe}),
        );
    }
    writeln!(
        io::stderr().lock(),
        "hirsel dev class-prepared {member}/{param} recipe={recipe}"
    )
}

/// Announce each class child's start, with the directory its Store is kept in, or its end:
/// a `child` event, or one line on stderr.
pub(super) fn announce_children(
    json: bool,
    changes: &[crate::launcher::dev::ClassChild],
) -> io::Result<()> {
    changes
        .iter()
        .try_for_each(|change| announce_child(json, change))
}

fn child_payload(change: &crate::launcher::dev::ClassChild) -> Value {
    use crate::launcher::dev::ClassChild;
    match change {
        ClassChild::Started { child, store } => json!({
            "event": "child", "phase": "started", "key": child.group.name,
            "incarnation": child.group.incarnation,
            "store": store.as_ref().map(|s| s.display().to_string()),
        }),
        ClassChild::Ended {
            child,
            status,
            startup_cause,
            end_reason,
        } => {
            let mut payload = json!({
                "event": "child", "phase": "ended", "key": child.group.name,
                "incarnation": child.group.incarnation, "status": format!("{status:?}"),
            });
            if let Some(reason) = end_reason {
                payload["end_reason"] = json!(reason);
            }
            if let Some(cause) = startup_cause
                && let crate::launcher::session::Role::Serving(generation) = child.role
            {
                payload["generation"] = json!(generation.to_string());
                payload["startup_cause"] = json!(cause);
            }
            payload
        }
    }
}

fn announce_child(json: bool, change: &crate::launcher::dev::ClassChild) -> io::Result<()> {
    let payload = child_payload(change);
    if json {
        return write_record(json!({"kind":"dev"}), StreamKind::Event, None, payload);
    }
    let mut stderr = io::stderr().lock();
    writeln!(stderr, "hirsel dev class child {payload}")?;
    stderr.flush()
}

#[cfg(test)]
#[path = "dev_control_tests.rs"]
mod tests;
