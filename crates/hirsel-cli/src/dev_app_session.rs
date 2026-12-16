//! `hirsel dev` for an App with program members or development tools: the checked plan runs
//! through [`crate::app_dev::start`]. Each Place is served by the ordinary dev worker on the
//! listener the session reserved for its member key, with the `app.limits`, `app.sdk` and
//! `app.workdir` lowering a Places-only App uses. Programs and tools are built as `hirsel run`
//! builds an entry and start under session custody; tools announce on the private ready
//! channel.
use super::super::{Error, LOOPBACK, STOP, channel::DevChannel, session};
use super::{Member, lower_place, run_member};
use crate::app_cli::{Checker, Planner as _};
use crate::app_dev::{
    self, Build, Built, Event, Front, PlaceCatalog, Places, Processes, ReadyChannel, Reservations,
    Restarts, Review, Runtime, SessionPlan,
};
use crate::request::Launch;
use hirsel_cli_args::{DevOption as Opt, Request};
use hirsel_core_driver::app::{CheckedPlan, Diagnostic};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[path = "dev_app_sdk.rs"]
mod sdk;

/// Whether the checked App needs the session's process path: a program member or a tool.
pub(super) fn applies(app: &CheckedPlan) -> Result<bool, Error> {
    let session = SessionPlan::from_checked(app, &BTreeSet::new())?;
    Ok(!session.tools.is_empty()
        || session
            .members
            .iter()
            .any(|m| m.runtime == Runtime::Program))
}

struct Recheck(RefCell<Checker>);

impl Review for Recheck {
    type Capture = ();
    fn revalidate(&self, plan: &CheckedPlan) -> Result<(), Diagnostic> {
        self.0.borrow_mut().revalidate(plan)
    }
}

/// Builds a program member or tool from its package as `hirsel run` builds an entry, so the
/// package's Exec policy and grants bind exactly as they do for a run.
struct RunBuild {
    inputs: Arc<sdk::Inputs>,
    compiler: hirsel_core_ids::CompilerIdentity,
    requests: BTreeMap<String, Vec<String>>,
    compiler_args: Vec<String>,
    /// Built launches whose scratch keeps their images alive for the session.
    kept: Vec<Launch>,
}

impl Build for RunBuild {
    fn sdk_ready(&self, key: &str) -> io::Result<bool> {
        self.inputs.ready(key)
    }

    fn program(&mut self, key: &str) -> io::Result<Built> {
        let args = self
            .requests
            .get(key)
            .ok_or_else(|| io::Error::other(format!("{key} names no program package")))?;
        let Ok(hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Compiler(request))) =
            hirsel_cli_args::parse(args.clone())
        else {
            return Err(io::Error::other(format!("{key}: no run request")));
        };
        let compiler = self.compiler;
        let outcome = crate::request::launch::as_step(|| {
            crate::request::dispatch::workspace::route(compiler, request, false)
        })
        .map_err(|e| io::Error::other(format!("{key}: {e}")))?;
        let crate::request::Outcome::Launch(launch) = outcome else {
            return Err(io::Error::other(format!("{key} did not build a program")));
        };
        let mut argv = launch.argv.clone();
        if !self.compiler_args.is_empty() && hirsel_launch::services(&launch.image)?.compiler {
            argv.extend(self.compiler_args.iter().map(std::ffi::OsString::from));
        }
        let built = Built {
            argv,
            env: launch.env.clone(),
            image: launch.image.clone(),
        };
        self.inputs.record(key)?;
        self.kept.push(launch);
        Ok(built)
    }
}

/// The `hirsel run` request that builds `package` with the dev invocation's build `flags`.
fn run_args(package: &std::path::Path, flags: &[String]) -> Vec<String> {
    let mut args = vec!["run".to_owned(), package.to_string_lossy().into_owned()];
    args.extend(flags.iter().cloned());
    args
}

/// The dev options that select how a program is built and mean the same to `hirsel run`:
/// runtime archive, native engine, library root and source core and std. Grants, directories,
/// settings and Stores stay with the Places they configure; a program's rights come from its
/// own package and `app.program_grants`.
fn build_flags(options: &[Opt]) -> Vec<String> {
    let mut flags = Vec::new();
    for o in options {
        match o {
            Opt::Runtime(v) => flags.extend(["--runtime".to_owned(), v.clone()]),
            Opt::Backend(v) => flags.extend(["--backend".to_owned(), v.clone()]),
            Opt::Libraries(v) => flags.extend(["--libraries".to_owned(), v.clone()]),
            Opt::SourceCore => flags.push("--source-core".to_owned()),
            Opt::SourceStd => flags.push("--source-std".to_owned()),
            _ => {}
        }
    }
    flags
}

struct Worker {
    thread: JoinHandle<Result<i32, (bool, String)>>,
    current: session::Current,
}

/// The ordinary dev worker per App Place, keyed by member key.
struct ServedPlaces {
    inputs: Arc<sdk::Inputs>,
    lowered: BTreeMap<String, Member>,
    workers: BTreeMap<String, Worker>,
}

impl Places for ServedPlaces {
    type Served = ();

    /// The worker compiles and watches the member's own sources, so the session's assembly
    /// digest has no consumer here.
    fn serve(
        &mut self,
        key: &str,
        listener: TcpListener,
        args: Vec<String>,
        _: &[u8; 32],
    ) -> io::Result<()> {
        if self.workers.contains_key(key) {
            return Ok(());
        }
        let Member {
            mut options,
            arguments,
        } = self
            .lowered
            .remove(key)
            .ok_or_else(|| io::Error::other(format!("{key} is not a selected Place")))?;
        let own = listener.local_addr()?;
        let mut text = Vec::new();
        for a in arguments {
            text.push(match a {
                super::PlaceArgument::Literal(t) => t,
                super::PlaceArgument::Origin(_) => format!("http://{own}"),
                super::PlaceArgument::Peer(_) => own.to_string(),
            });
        }
        text.extend(args);
        text.extend(options.arguments.drain(..).map(|a| match a.as_str() {
            "{listen}" => own.to_string(),
            "{origin}" => format!("http://{own}"),
            _ => a,
        }));
        options.arguments = text;
        options
            .validate_arguments()
            .map_err(|e| io::Error::other(e.to_string()))?;
        let ready = options.timing.ready;
        let backend = super::backend_listener(&options)?;
        let current = self.inputs.current(key);
        let worker = (
            Member {
                options,
                arguments: Vec::new(),
            },
            listener,
            backend,
            current.clone(),
            DevChannel::new(),
            serde_json::Map::new(),
        );
        current.lock().unwrap().ready.start(Instant::now() + ready);
        let thread = thread::Builder::new()
            .name(key.to_owned())
            .spawn(move || run_member(worker))?;
        self.workers
            .insert(key.to_owned(), Worker { thread, current });
        loop {
            let worker = &self.workers[key];
            if worker.thread.is_finished() {
                let why = match self.workers.remove(key).unwrap().thread.join() {
                    Ok(Err((_, why))) => why,
                    Ok(Ok(code)) => format!("{key} ended with status {code} before it served"),
                    Err(_) => format!("{key}: dev worker panicked"),
                };
                return Err(io::Error::other(why));
            }
            let expired = {
                let releases = worker.current.lock().unwrap();
                if releases.snapshot().0.is_some() {
                    return Ok(());
                }
                releases.ready.expired(Instant::now())
            };
            if STOP.load(Ordering::Relaxed) || expired {
                return Err(io::Error::other(format!(
                    "{key} did not serve its release in time"
                )));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn stop_all(&mut self) -> io::Result<()> {
        STOP.store(true, Ordering::Relaxed);
        let mut failed = None;
        for (key, w) in std::mem::take(&mut self.workers) {
            drop(w.current);
            match w.thread.join() {
                Ok(Err((_, why))) => failed = failed.or(Some(why)),
                Err(_) => failed = failed.or(Some(format!("{key}: dev worker panicked"))),
                Ok(Ok(_)) => {}
            }
        }
        failed.map_or(Ok(()), |why| Err(io::Error::other(why)))
    }
}

impl Drop for ServedPlaces {
    fn drop(&mut self) {
        if !self.workers.is_empty() {
            let _ = self.stop_all();
        }
    }
}

/// Run the dev session for `app` and return the foreground's exit status, or 0 when the
/// session has no foreground and stops on a signal.
pub(super) fn run(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: &Request<Opt>,
    app: &CheckedPlan,
    capture: &hirsel_core_driver::app::Capture,
) -> Result<i32, Error> {
    let plan = SessionPlan::from_checked(app, &BTreeSet::new())?;
    let workspace = std::fs::canonicalize(&app.workspace)?;
    let mut outputs = Vec::new();
    let mut lowered = BTreeMap::new();
    let mut session = super::super::options::SessionSettings::read(&invocation.options)?;
    let operator_root = session
        .settings
        .number(crate::launch_settings::BUILD_ROOT)?;
    let mut requests = BTreeMap::new();
    for m in &plan.members {
        if m.runtime == Runtime::Place {
            let member = lower_place(compiler, invocation, app, &workspace, m, &mut outputs)?;
            lowered.insert(m.key.clone(), member);
        }
    }
    for member in lowered.values() {
        for output in &outputs {
            if member.options.server.starts_with(output) {
                return Err(
                    format!("SDK output {} contains a Place directory", output.display()).into(),
                );
            }
        }
    }
    super::single_place_options(lowered.len(), invocation)?;
    if lowered.is_empty() {
        session.settings.finish()?;
    }
    let flags = build_flags(&invocation.options);
    for (key, package) in plan
        .members
        .iter()
        .filter(|m| m.runtime == Runtime::Program)
        .map(|m| (&m.key, &m.package))
        .chain(plan.tools.iter().map(|t| (&t.tool, &t.package)))
    {
        let path = workspace.join(package);
        let mut args = run_args(&path, &flags);
        let root = crate::app_cli::program_root(app, key, &path, operator_root)?;
        if let Some(root) = root.or(operator_root) {
            args.extend(["--set".into(), format!("build.root_limit={root}")]);
        }
        requests.insert(key.clone(), args);
    }
    let inputs = Arc::new(sdk::Inputs::derive(&plan, capture, &lowered)?);
    let json = lowered.values().any(|m| m.options.json);
    if super::prepare_catalog(invocation, app, capture, &workspace, lowered.values_mut())? {
        return Ok(0);
    }
    let shared = Reservations::default();
    let mut foreground_build = RunBuild {
        inputs: inputs.clone(),
        compiler,
        requests: requests.clone(),
        compiler_args: session.policy.compiler_args.clone(),
        kept: Vec::new(),
    };
    let build = RunBuild {
        inputs: inputs.clone(),
        compiler,
        requests,
        compiler_args: session.policy.compiler_args,
        kept: Vec::new(),
    };
    let mut processes = Processes::new(build, shared.clone());
    let places = ServedPlaces {
        inputs,
        lowered,
        workers: BTreeMap::new(),
    };
    let catalog = PlaceCatalog::new(places, shared.clone());
    let channel = ReadyChannel::bind()?;
    let front = Front::from_checked(app);
    let origin = if front.is_empty() {
        None
    } else {
        Some(TcpListener::bind(LOOPBACK)?)
    };
    let review = Recheck(RefCell::new(Checker::new(compiler, None)));
    let started = app_dev::start(
        &review,
        app,
        &mut |_, _| Ok([0; 32]),
        &mut processes,
        catalog,
        app_dev::Options {
            mode: (),
            receipts: BTreeSet::new(),
        },
        channel.address()?,
    );
    let (mut dev, foreground) = match started {
        Ok(started) => started,
        Err(e) => {
            processes.stop_all();
            STOP.store(true, Ordering::Relaxed);
            return Err(e.into());
        }
    };
    for ((key, export), address) in &shared.lock().unwrap().addresses {
        eprintln!("hirsel: dev {key}.{export} {address}");
    }
    if let Some(origin) = &origin {
        announce_front(json, origin.local_addr()?)?;
    }
    let done = AtomicBool::new(false);
    let (code, supervised) = thread::scope(|scope| {
        let stopped = || done.load(Ordering::Relaxed) || STOP.load(Ordering::Relaxed);
        if let Some(origin) = origin {
            let front = front.clone();
            scope.spawn(move || {
                if let Err(e) = front.serve(origin, &stopped) {
                    eprintln!("hirsel: dev front stopped: {e}");
                }
            });
        }
        let supervisor =
            scope.spawn(|| supervise(&mut dev, app, &mut processes, &channel, &front, &done, json));
        let code = match &foreground {
            Some(launch) => foreground_build.program(&launch.key).and_then(|built| {
                let mut command = app_dev::command(&built, launch);
                hirsel_launch::execute(&mut command, &built.image).map(hirsel_launch::guest_exit)
            }),
            None => {
                while !STOP.load(Ordering::Relaxed) && !supervisor.is_finished() {
                    thread::sleep(Duration::from_millis(50));
                }
                Ok(0)
            }
        };
        done.store(true, Ordering::Relaxed);
        let supervised = supervisor
            .join()
            .unwrap_or_else(|_| Err("dev supervisor panicked".into()));
        (code, supervised)
    });
    processes.stop_all();
    let stopped = dev.catalog.places.stop_all();
    let code = code?;
    supervised?;
    stopped?;
    Ok(code)
}

/// One stdout line, or one `event` record under `--json`, for the route-tool Front.
fn announce_front(json: bool, address: std::net::SocketAddr) -> io::Result<()> {
    use std::io::Write as _;
    if json {
        return hirsel_cli_launcher::dev_client::write_record(
            serde_json::json!({"kind":"dev","front":"route_tool"}),
            hirsel_envelope::StreamKind::Event,
            None,
            serde_json::json!({"event":"address","service":"front","address":address.to_string()}),
        );
    }
    let mut stdout = hirsel_guard::output::stdout().lock();
    writeln!(stdout, "hirsel dev listen service=front address={address}")?;
    stdout.flush()
}

/// Supervise the session until the foreground ends or the session stops.
fn supervise(
    dev: &mut app_dev::DevSession<PlaceCatalog<ServedPlaces>>,
    app: &CheckedPlan,
    processes: &mut Processes<RunBuild>,
    channel: &ReadyChannel,
    front: &Front,
    done: &AtomicBool,
    json: bool,
) -> Result<(), String> {
    let mut restarts = Restarts::default();
    while !done.load(Ordering::Relaxed) && !STOP.load(Ordering::Relaxed) {
        let events = app_dev::turn(dev, app, processes, channel, &mut restarts)
            .map_err(|e| e.to_string())?;
        front.sync(&dev.gate);
        for key in dev.catalog.places.inputs.restart_needed(|key| {
            dev.plan
                .members
                .iter()
                .any(|m| m.foreground && m.key == key)
                || processes.pid(key).is_some()
        }) {
            if json {
                hirsel_cli_launcher::dev_client::write_record(
                    serde_json::json!({"kind":"dev","member":key}),
                    hirsel_envelope::StreamKind::Event,
                    None,
                    serde_json::json!({"event":"restart_needed","member":key,"reason":"sdk"}),
                )
                .map_err(|e| e.to_string())?;
            } else {
                eprintln!("hirsel: dev {key} restart_needed (SDK changed)");
            }
        }
        for event in events {
            match event {
                Event::Ready { input, endpoint } => {
                    eprintln!("hirsel: dev {input} ready at {endpoint}")
                }
                Event::Refused(why) => eprintln!("hirsel: dev refused a ready event: {why}"),
                Event::Ended { key, status } => eprintln!("hirsel: dev {key} {status}"),
                Event::Restarted { input, status } => {
                    eprintln!("hirsel: dev tool for {input} {status}; restarted")
                }
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::dev_selection;
    use super::*;
    use hirsel_cli_args::{Action, CompilerOption, Invocation};
    use hirsel_core_driver::app::{Attachment, Protocol};

    pub(super) fn dev(args: &[&str]) -> Request<Opt> {
        let args = std::iter::once("dev")
            .chain(args.iter().copied())
            .map(String::from);
        let Ok(Action::Invoke(Invocation::Dev(request))) = hirsel_cli_args::parse(args) else {
            panic!("expected a dev request");
        };
        request
    }

    fn run(args: Vec<String>) -> Vec<CompilerOption> {
        let Ok(Action::Invoke(Invocation::Compiler(request))) = hirsel_cli_args::parse(args) else {
            panic!("expected a run request");
        };
        request.options
    }

    /// Bug: a program or tool is built with the embedded runtime and default engine although
    /// the dev invocation named others, or inherits the Places' grants and session flags.
    #[test]
    fn programs_build_with_the_dev_invocations_build_selection_and_nothing_else() {
        let request = dev(&[
            "--runtime",
            "/tmp/rt.a",
            "--backend",
            "llvm",
            "--libraries",
            "/tmp/libs",
            "--source-core",
            "--source-std",
            "--grant",
            "Net",
            "--member",
            "client",
            "--port",
            "8080",
            "--no-reload",
        ]);
        let package = std::path::Path::new("/work/apps/client");
        let expected = run([
            "run",
            "/work/apps/client",
            "--runtime",
            "/tmp/rt.a",
            "--backend",
            "llvm",
            "--libraries",
            "/tmp/libs",
            "--source-core",
            "--source-std",
        ]
        .map(String::from)
        .to_vec());
        assert_eq!(
            run(run_args(package, &build_flags(&request.options))),
            expected
        );
    }

    /// Bug: `hirsel dev` refuses `--attach`/`--disconnected`, or drops them before the
    /// checker sees the selection.
    #[test]
    fn attach_and_disconnected_reach_the_checked_selection() {
        let (selection, addresses) = dev_selection(&dev(&[
            "--member",
            "client",
            "--attach",
            "client/API_URL=http://127.0.0.1:7000",
            "--attach",
            "client/RPC=tcp://127.0.0.1:7001",
            "--disconnected",
        ]))
        .unwrap();
        assert_eq!(selection.members, ["client"]);
        assert!(selection.disconnected && !selection.offline);
        assert_eq!(
            selection.attached,
            [
                Attachment {
                    key: "client".into(),
                    slot: "API_URL".into(),
                    protocol: Protocol::Http,
                },
                Attachment {
                    key: "client".into(),
                    slot: "RPC".into(),
                    protocol: Protocol::Stream,
                },
            ]
        );
        assert_eq!(
            addresses,
            BTreeMap::from([
                (
                    ("client".into(), "API_URL".into()),
                    "http://127.0.0.1:7000".into()
                ),
                (("client".into(), "RPC".into()), "127.0.0.1:7001".into()),
            ])
        );
    }
}
