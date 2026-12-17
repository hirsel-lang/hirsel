use super::{DevTiming, Error, stopped};
use crate::request::{Outcome, report_request_error};
use hirsel_core_driver::{
    SourceSite,
    checked::RejectedCheck,
    dev_build::{Build, Session},
};
use hirsel_core_ids::ContentHash;
use hirsel_envelope::{Diagnostic, DiagnosticKind, RefusalCode};
use serde::{Deserialize, Serialize};
use std::os::unix::process::CommandExt;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Write},
    net::Shutdown,
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Mutex, MutexGuard, mpsc},
    thread,
    time::Instant,
};

pub(crate) const WORKER: &str = "--dev-build-worker";

#[derive(Serialize, Deserialize)]
pub(super) enum RequestKind {
    Build(Option<ContentHash>),
    Probe(ContentHash),
    Eval(crate::eval::EvalWireRequest),
}

#[derive(Serialize, Deserialize)]
pub(super) enum ResultKind {
    Built(Option<ContentHash>),
    Unchanged,
    Changed,
    Failed(Option<Diagnostic>),
    Evaluated(crate::eval::EvalWireReply),
}

#[derive(Serialize, Deserialize)]
enum Reply {
    Admitted(ContentHash),
    Finished(ResultKind),
}

fn send(mut channel: &UnixStream, reply: Reply) -> io::Result<()> {
    let mut line = serde_json::to_vec(&reply)?;
    line.push(b'\n');
    channel.write_all(&line)
}

pub(in crate::request) fn admitted(channel: &UnixStream, root: ContentHash) -> io::Result<()> {
    send(channel, Reply::Admitted(root))
}

fn safe_diagnostic(rule: &str, fallback: &'static str, site: &SourceSite) -> Diagnostic {
    let rule = hirsel_core_diag::rule(rule);
    // Do not send arbitrary compiler messages, source frames, or fixes to dev clients.
    let mut diagnostic = Diagnostic::error(
        DiagnosticKind::Refusal,
        RefusalCode::BuildRefused,
        rule.map_or(fallback, |rule| rule.title)
            .chars()
            .take(120)
            .collect::<String>(),
    );
    diagnostic.rule = rule.map(|rule| rule.id.to_owned());
    let mut site = site.clone();
    site.line_text = None;
    diagnostic.primary = Some(site);
    diagnostic
}

pub(in crate::request) fn capture_diagnostic(
    selected: Option<&mut Option<Diagnostic>>,
    output: &crate::request::output::Output<'_>,
) {
    if let Some(first) = selected {
        *first = first_diagnostic(&output.diagnostics, &output.incomplete, &output.resources);
    }
}

pub(in crate::request) fn product_diagnostic(
    selected: Option<&mut Option<Diagnostic>>,
    product: &hirsel_core_driver::CheckProduct,
) {
    if let Some(first) = selected {
        *first = first_diagnostic(
            &product.machine_diagnostics().unwrap_or_default(),
            &product.machine_incomplete().unwrap_or_default(),
            &product.machine_resources().unwrap_or_default(),
        );
    }
}

fn first_diagnostic(
    diagnostics: &[hirsel_core_driver::Diagnostic],
    incomplete: &[hirsel_core_driver::Diagnostic],
    resources: &[hirsel_core_driver::Diagnostic],
) -> Option<Diagnostic> {
    [
        (diagnostics, "Source refused"),
        (incomplete, "Compiler check incomplete"),
        (resources, "Compiler resource limit"),
    ]
    .into_iter()
    .find_map(|(group, fallback)| {
        let d = group.first()?;
        Some(safe_diagnostic(
            d.rule.as_deref().unwrap_or(""),
            fallback,
            d.primary.as_ref()?,
        ))
    })
}

fn rejected_diagnostic(error: &(dyn std::error::Error + 'static)) -> Option<Diagnostic> {
    let rejected = error
        .downcast_ref::<io::Error>()?
        .get_ref()?
        .downcast_ref::<RejectedCheck>()?;
    let product = &rejected.product;
    first_diagnostic(
        &product.machine_diagnostics().ok()?,
        &product.machine_incomplete().ok()?,
        &product.machine_resources().ok()?,
    )
}

impl super::Supervisor<'_> {
    pub(super) fn compiler_refused(&self, mut diagnostic: Diagnostic) {
        let site = diagnostic.primary.as_ref();
        self.channel.emit_error(
            diagnostic.rule.as_deref(),
            &diagnostic.message,
            site.map(|site| site.module.as_str())
                .filter(|file| !file.is_empty()),
            site.and_then(|site| site.line),
            site.and_then(|site| site.column),
        );
        if let Some(site) = &mut diagnostic.primary {
            site.module = "<redacted>".into();
        }
        self.control
            .failed(super::control::Cause::CompilerDiagnostic {
                diagnostic: Box::new(diagnostic),
            });
    }
}

pub(crate) struct BuildRequest<'a, 'session> {
    pub(crate) build: &'a mut Build<'session>,
    pub(crate) diagnostic: &'a mut Option<Diagnostic>,
    pub(crate) channel: &'a UnixStream,
}

/// One resident compiler per session. A change of Place must discard the previous
/// compiler's package state before starting another process.
#[derive(Default)]
pub(super) struct Slot(Mutex<Resident>);

#[derive(Default)]
pub(super) struct Resident {
    member: String,
    pub(super) worker: Option<Compiler>,
}

impl Slot {
    pub(super) fn acquire(
        &self,
        member: &str,
        current: Option<&super::session::Current>,
    ) -> MutexGuard<'_, Resident> {
        let mut resident = self.0.try_lock().unwrap_or_else(|_| {
            if let Some(current) = current {
                current.lock().unwrap().ready.queue(Instant::now());
            }
            let guard = self.0.lock().unwrap();
            if let Some(current) = current {
                current.lock().unwrap().ready.resume(Instant::now());
            }
            guard
        });
        if resident.member != member {
            resident.worker = None;
            member.clone_into(&mut resident.member);
        }
        resident
    }

    fn build(
        &self,
        member: &str,
        current: &super::session::Current,
        start: impl FnOnce() -> io::Result<Compiler>,
        args: &[String],
        kind: RequestKind,
        on_admission: impl FnMut(ContentHash) -> io::Result<()>,
    ) -> io::Result<ResultKind> {
        let mut owner = self.acquire(member, Some(current));
        if stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let answer = live(&mut owner.worker, start)?.request(args, kind, on_admission);
        if answer.is_err() {
            owner.worker = None;
        }
        answer
    }

    fn stop(&self, member: &str) {
        let mut resident = self.0.lock().unwrap();
        if resident.member == member {
            resident.worker = None;
        }
    }
}

pub(super) struct Compiler {
    timing: DevTiming,
    child: Child,
    channel: BufReader<UnixStream>,
}

impl Compiler {
    pub(super) fn start(timing: DevTiming) -> io::Result<Self> {
        let (parent, worker) = UnixStream::pair()?;
        parent.set_read_timeout(Some(timing.poll))?;
        #[expect(
            clippy::disallowed_methods,
            reason = "re-runs this CLI in the developer's own session"
        )]
        let mut command = Command::new(std::env::current_exe()?);
        command
            .process_group(0)
            .arg(WORKER)
            .stdin(Stdio::from(OwnedFd::from(worker)))
            .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?));
        Ok(Self {
            timing,
            child: spawn_worker(command)?,
            channel: BufReader::new(parent),
        })
    }

    /// The worker's exit status once it has exited, without blocking.
    fn exited(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    /// Describes a request this worker failed, naming its exit status when it
    /// has exited. Reaps for at most one poll interval and never retries.
    pub(super) fn lost(mut self, error: &io::Error) -> String {
        let deadline = Instant::now() + self.timing.poll;
        loop {
            if let Some(status) = self.exited() {
                return format!(
                    "dev compiler worker exited ({status}) before answering: {error}; \
                     the next request starts a fresh worker"
                );
            }
            if Instant::now() >= deadline {
                return format!(
                    "dev compiler worker failed: {error}; the next request starts a fresh worker"
                );
            }
            thread::sleep(self.timing.poll / 4);
        }
    }

    pub(super) fn prepare_hub(timing: DevTiming, args: &[String]) -> io::Result<()> {
        let mut worker = Self::start(timing)?;
        match worker.request(args, RequestKind::Build(None), |_| {
            Err(io::Error::other("unexpected module during Hub compilation"))
        })? {
            ResultKind::Built(_) => Ok(()),
            _ => Err(io::Error::other(
                "the compiler did not build the Hub executable",
            )),
        }
    }

    fn request(
        &mut self,
        args: &[String],
        kind: RequestKind,
        mut on_admission: impl FnMut(ContentHash) -> io::Result<()>,
    ) -> io::Result<ResultKind> {
        let mut request = serde_json::to_vec(&(args, kind))?;
        request.push(b'\n');
        self.channel.get_ref().write_all(&request)?;
        let mut line = Vec::new();
        let mut admitted = false;
        while !stopped() {
            match self.channel.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => match serde_json::from_slice(&line)? {
                    Reply::Admitted(root) => {
                        on_admission(root)?;
                        hirsel_meter::trace::mark("supervisor ready");
                        admitted = true;
                        line.clear();
                    }
                    Reply::Finished(result) => {
                        if admitted {
                            hirsel_meter::trace::mark("supervisor join");
                        }
                        return Ok(result);
                    }
                },
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        if stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the compiler process exited before answering",
        ))
    }
    pub(super) fn eval(
        &mut self,
        req: crate::eval::EvalWireRequest,
    ) -> io::Result<crate::eval::EvalWireReply> {
        match self.request(&[], RequestKind::Eval(req), |_| {
            Err(io::Error::other("unexpected release during evaluation"))
        })? {
            ResultKind::Evaluated(reply) => Ok(reply),
            _ => Err(io::Error::other(
                "the dev compiler returned a non-eval answer",
            )),
        }
    }
}

/// The live worker in `slot`. A worker that exited while idle is reaped,
/// reported and replaced before any request reaches it, so its closed channel
/// never answers a later request with a broken pipe. No request is retried:
/// nothing was sent to the exited worker.
pub(super) fn live(
    slot: &mut Option<Compiler>,
    start: impl FnOnce() -> io::Result<Compiler>,
) -> io::Result<&mut Compiler> {
    if let Some(status) = slot.as_mut().and_then(Compiler::exited) {
        eprintln!("hirsel dev: the idle compiler worker exited ({status}); starting a fresh one");
        *slot = None;
    }
    if slot.is_none() {
        *slot = Some(start()?);
    }
    Ok(slot.as_mut().expect("started compiler"))
}

/// Spawns workers from one thread that lives as long as this process. The
/// worker arms Linux `PR_SET_PDEATHSIG`, which fires when the spawning
/// *thread* exits, so a worker spawned on a request thread (dev eval, call
/// replay) was killed as soon as that request returned.
fn spawn_worker(command: Command) -> io::Result<Child> {
    type Job = (Command, mpsc::SyncSender<io::Result<Child>>);
    static SPAWNER: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
    let stopped = || io::Error::other("the dev worker spawner stopped");
    let (reply, answer) = mpsc::sync_channel(1);
    {
        let mut spawner = SPAWNER.lock().unwrap();
        if spawner.is_none() {
            let (jobs, queue) = mpsc::channel::<Job>();
            thread::Builder::new()
                .name("hirsel-dev-spawner".into())
                .spawn(move || {
                    for (mut command, reply) in queue {
                        let _ = reply.send(command.spawn());
                    }
                })?;
            *spawner = Some(jobs);
        }
        spawner
            .as_ref()
            .expect("spawner started")
            .send((command, reply))
            .map_err(|_| stopped())?;
    }
    answer.recv().map_err(|_| stopped())?
}

impl Drop for Compiler {
    fn drop(&mut self) {
        let _ = self.channel.get_ref().shutdown(Shutdown::Both);
        if !matches!(self.child.try_wait(), Ok(None)) {
            return;
        }
        // SAFETY: this is an unreaped child owned by the supervisor.
        unsafe { libc::kill(self.child.id() as libc::pid_t, libc::SIGTERM) };
        let deadline = Instant::now() + self.timing.stop_grace;
        while Instant::now() < deadline {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(
                self.timing
                    .poll
                    .min(deadline.saturating_duration_since(Instant::now())),
            );
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) fn in_worker() -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(WORKER))
}

pub(crate) fn run_worker(compiler: hirsel_core_ids::CompilerIdentity) -> i32 {
    match work(compiler) {
        Ok(()) => 0,
        Err(error) => report_request_error(error.as_ref()),
    }
}

fn build_for_dev(
    compiler: hirsel_core_ids::CompilerIdentity,
    args: Vec<String>,
    build: BuildRequest<'_, '_>,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    crate::request::launch::retry_damaged_body(|| match hirsel_cli_args::parse(args.clone())? {
        hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Compiler(request))
            if request.command.name == "build" =>
        {
            *build.diagnostic = None;
            crate::request::dispatch::run_compiler(
                compiler,
                request,
                Some(BuildRequest {
                    build: &mut *build.build,
                    diagnostic: &mut *build.diagnostic,
                    channel: build.channel,
                }),
                false,
            )
        }
        _ => Err("the dev compiler expects a build request".into()),
    })
}

fn work(compiler: hirsel_core_ids::CompilerIdentity) -> Result<(), Error> {
    use hirsel_meter::trace;
    let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    let parent = hirsel_host_tools::peer_pid(&socket).ok_or("missing dev supervisor peer")?;
    hirsel_rt_kernel::host::sys::exit_with_parent(parent)?;
    let null = File::open("/dev/null")?;
    // SAFETY: the worker has no other threads. Its protocol uses the private
    // close-on-exec duplicate, and tools read ordinary stdin.
    if unsafe { libc::dup2(null.as_raw_fd(), libc::STDIN_FILENO) } < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let mut channel = BufReader::new(socket);
    let mut line = Vec::new();
    let mut session = Session::default();
    let tracing = trace::enabled();
    while channel.read_until(b'\n', &mut line)? != 0 {
        let (args, kind): (Vec<String>, RequestKind) = serde_json::from_slice(&line)?;
        line.clear();
        if let RequestKind::Eval(req) = kind {
            let answer =
                ResultKind::Evaluated(crate::eval::execute_warm(compiler, &mut session, &req));
            hirsel_guard::output::stdout().flush()?;
            hirsel_guard::output::stderr().flush()?;
            send(channel.get_ref(), Reply::Finished(answer))?;
            hirsel_core_driver::working_sets::release_unused_pages();
            continue;
        }
        let mut build = match kind {
            RequestKind::Build(active) => Build::new(&mut session, active),
            RequestKind::Probe(active) => Build::probe(&mut session, active),
            RequestKind::Eval(_) => unreachable!(),
        };
        if tracing {
            trace::begin();
        }
        let mut diagnostic = None;
        let request = hirsel_core_driver::working_sets::DevRequest::begin();
        let result = build_for_dev(
            compiler,
            args,
            BuildRequest {
                build: &mut build,
                diagnostic: &mut diagnostic,
                channel: channel.get_ref(),
            },
        );
        let answer = match result {
            Ok(Outcome::Exit(0)) if build.unchanged() => ResultKind::Unchanged,
            Ok(Outcome::Exit(0)) if build.probing() => ResultKind::Changed,
            Ok(Outcome::Exit(0)) => ResultKind::Built(build.candidate()),
            Ok(_) => ResultKind::Failed(diagnostic),
            Err(error) => {
                report_request_error(error.as_ref());
                ResultKind::Failed(diagnostic.or_else(|| rejected_diagnostic(error.as_ref())))
            }
        };
        if tracing {
            trace::finish();
        }
        hirsel_guard::output::stdout().flush()?;
        hirsel_guard::output::stderr().flush()?;
        send(channel.get_ref(), Reply::Finished(answer))?;
        drop(request);
        if tracing {
            let split = hirsel_host_tools::resident_split();
            eprintln!(
                "hirsel-dev-settled {}",
                serde_json::json!({
                    "resident_bytes": hirsel_host_tools::resident_bytes(),
                    "anonymous_bytes": split.map(|(anonymous, _)| anonymous),
                    "file_bytes": split.map(|(_, file)| file),
                    "peak_bytes": hirsel_host_tools::peak_resident_bytes(),
                })
            );
        }
    }
    Ok(())
}

impl super::Supervisor<'_> {
    pub(super) fn compile(
        &mut self,
        args: &[String],
        kind: RequestKind,
    ) -> io::Result<(ResultKind, Option<super::packed::Admission>)> {
        // This request alone owns the verdict. A repaired build can publish
        // again, and only its last admission can accompany the final reply.
        let mut admission = None;
        let answer = self.control.compiler.build(
            &self.options.name,
            &self.current,
            || Compiler::start(self.options.timing),
            args,
            kind,
            |root| {
                admission = Some(self.admit_module(root));
                Ok(())
            },
        );
        answer.map(|result| (result, admission))
    }

    pub(super) fn stop_compiler(&self) {
        self.control.compiler.stop(&self.options.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn compiler_drop_terminates_and_reaps_child_without_zombie() {
        let (parent, worker) = UnixStream::pair().unwrap();
        let mut command = Command::new("/bin/sh");
        command
            .process_group(0)
            .args(["-c", "sleep 60"])
            .stdin(Stdio::from(OwnedFd::from(worker)))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = command.spawn().unwrap();
        let pid = child.id() as libc::pid_t;
        let compiler = Compiler {
            timing: DevTiming {
                rescan: Duration::from_millis(200),
                poll: Duration::from_millis(5),
                stop_grace: Duration::from_secs(2),
                ready: Duration::from_secs(2),
                desk_timeline_bytes: 0,
            },
            child,
            channel: BufReader::new(parent),
        };
        drop(compiler);
        // SAFETY: signal 0 only checks whether `pid` still exists (including as a zombie).
        let alive = unsafe { libc::kill(pid, 0) };
        assert_eq!(alive, -1, "dropped compiler child {pid} still exists");
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH),
            "dropped compiler child {pid} must be reaped with no zombie remaining"
        );
    }

    fn timing() -> DevTiming {
        DevTiming {
            rescan: Duration::from_millis(200),
            poll: Duration::from_millis(5),
            stop_grace: Duration::from_secs(2),
            ready: Duration::from_secs(2),
            desk_timeline_bytes: 0,
        }
    }

    /// A stand-in worker running `script` with its end of the channel as
    /// stdin, armed with the parent-death signal the real worker arms.
    fn stand_in(script: &str) -> Compiler {
        let (parent, worker) = UnixStream::pair().unwrap();
        let mut command = Command::new("/bin/sh");
        command
            .process_group(0)
            .args(["-c", script])
            .stdin(Stdio::from(OwnedFd::from(worker)))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::host::spawner_death::arm(&mut command);
        Compiler {
            timing: timing(),
            child: spawn_worker(command).unwrap(),
            channel: BufReader::new(parent),
        }
    }

    #[test]
    fn repaired_module_finishes_after_both_admissions_and_the_next_request_starts_clear() {
        use hirsel_meter::trace;
        let roots = [ContentHash([1; 32]), ContentHash([2; 32])];
        let replies = roots.map(|root| serde_json::to_string(&Reply::Admitted(root)).unwrap());
        let mut worker = stand_in(&format!(
            r#"read -r line
            echo '{}' >&0
            echo '{}' >&0
            echo '{{"Finished":{{"Built":null}}}}' >&0
            read -r line
            echo '{{"Finished":"Unchanged"}}' >&0"#,
            replies[0], replies[1]
        ));
        let mut seen = Vec::new();
        for changed in [true, false] {
            if trace::enabled() {
                trace::begin();
            }
            let answer = worker
                .request(&[], RequestKind::Build(None), |root| {
                    seen.push(root);
                    trace::mark("admission callback");
                    Ok(())
                })
                .unwrap();
            if trace::enabled() {
                trace::finish();
            }
            assert!(matches!(
                (changed, answer),
                (true, ResultKind::Built(None)) | (false, ResultKind::Unchanged)
            ));
            assert_eq!(seen, roots);
        }
    }

    #[test]
    fn three_places_share_one_resident_compiler_across_builds_refusal_and_rebuilds() {
        use super::super::{
            directory::{AppAccess, AppHome},
            packed::AppMember,
            session::Releases,
        };
        use std::sync::{Arc, Barrier};
        let root = tempfile::tempdir().unwrap();
        let home =
            Arc::new(AppHome::open(root.path(), "app", AppAccess::Dev { fresh: false }).unwrap());
        let keys = ["alpha", "beta", "gamma"];
        let shares = AppMember::allocate(&home, &keys.map(|key| (key, root.path())));
        let start = Barrier::new(keys.len());
        let last = Mutex::new(None);
        let spawn = || {
            let mut pid = last.lock().unwrap();
            if let Some(previous) = *pid {
                // SAFETY: signal zero checks existence, including zombies.
                assert_eq!(unsafe { libc::kill(previous, 0) }, -1);
                assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
            }
            let worker = stand_in(
                r#"while read -r line; do
                case "$line" in
                    *refuse*) echo '{"Finished":{"Failed":null}}' >&0 ;;
                    *) echo '{"Finished":"Unchanged"}' >&0 ;;
                esac
            done"#,
            );
            *pid = Some(worker.child.id() as libc::pid_t);
            Ok(worker)
        };
        for round in 0..2 {
            thread::scope(|scope| {
                for (key, share) in keys.into_iter().zip(&shares) {
                    let start = &start;
                    scope.spawn(move || {
                        let current = Releases::for_member(key);
                        let refused = round == 0 && key == "beta";
                        start.wait();
                        let answer = share
                            .catalog
                            .compiler
                            .build(
                                key,
                                &current,
                                spawn,
                                &[if refused { "refuse" } else { "build" }.into()],
                                RequestKind::Build(None),
                                |_| panic!("unexpected admission"),
                            )
                            .unwrap();
                        assert!(matches!(
                            (refused, answer),
                            (true, ResultKind::Failed(None)) | (false, ResultKind::Unchanged)
                        ));
                    });
                }
            });
        }
    }

    #[test]
    fn queued_place_excludes_only_compiler_wait_from_its_ready_deadline() {
        use super::super::session::Releases;
        let slot = Slot::default();
        let busy = slot.acquire("first", None);
        let current = Releases::for_member("next");
        let later = Instant::now() + Duration::from_secs(60);
        let future = later + Duration::from_secs(60);
        current.lock().unwrap().ready.start(later);
        thread::scope(|scope| {
            let waiting = scope.spawn(|| drop(slot.acquire("next", Some(&current))));
            while current.lock().unwrap().ready.expired(future) {
                assert!(!waiting.is_finished());
                assert!(Instant::now() < later);
                thread::yield_now();
            }
            drop(busy);
            waiting.join().unwrap();
        });
        let mut state = current.lock().unwrap();
        assert!(state.ready.expired(future));
        let ready = &mut state.ready;
        ready.start(later);
        ready.queue(later - Duration::from_millis(5));
        ready.resume(future);
        assert!(!ready.expired(future + Duration::from_millis(4)));
        assert!(ready.expired(future + Duration::from_millis(5)));
    }

    /// Dev evals and call replays start the worker on their own request
    /// thread. That worker must keep serving later requests after the thread
    /// returns; a worker that died with it made the next request on the same
    /// dev session fail with a broken pipe after a successful one.
    #[test]
    fn worker_started_on_a_request_thread_outlives_it() {
        let mut workers: Vec<Compiler> = (0..2)
            .map(|_| thread::spawn(|| stand_in("sleep 60")).join().unwrap())
            .collect();
        let settle = Instant::now() + Duration::from_millis(500);
        while Instant::now() < settle {
            for worker in &mut workers {
                assert_eq!(worker.exited(), None, "worker died with its request thread");
                worker.channel.get_ref().write_all(b"{}\n").unwrap();
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// A worker that exited between requests is replaced before the next
    /// request reaches it, and a worker lost mid-request is named with its
    /// exit status.
    #[test]
    fn idle_exited_worker_is_replaced_and_a_lost_one_named() {
        let mut dead = stand_in("exit 7");
        dead.child.wait().unwrap();
        assert!(
            dead.lost(&io::ErrorKind::BrokenPipe.into())
                .contains("exit status: 7")
        );

        let mut gone = stand_in("exit 7");
        gone.child.wait().unwrap();
        let mut slot = Some(gone);
        let fresh = live(&mut slot, || Ok(stand_in("sleep 60"))).unwrap();
        assert_eq!(fresh.exited(), None);
        fresh.channel.get_ref().write_all(b"{}\n").unwrap();
    }
}
