//! App commands over the compiler's sole checked plan (APP-2 to APP-6).
//!
//! `inspect`, `run` and `build` ask one [`Planner`] for the checked plan of the selected App
//! file and member keys, revalidate its capture immediately before any effect, and then act on
//! exactly what it selected. `build` writes one movable installation per selected member
//! through the target bundle writer ([`crate::app_bundle`]). This module never evaluates composition, never rediscovers
//! members and never widens a selection.
#[cfg(test)]
mod tests;

pub(crate) use hirsel_core_driver::app::*;

use crate::request::Outcome;
use hirsel_cli_args::{CompilerOption as Opt, Request};
use std::path::Path;

type Error = Box<dyn std::error::Error>;

pub(crate) fn app_root(
    key: &str,
    requested: Option<u64>,
    explicit: Option<u64>,
    default: u64,
    release: Option<u64>,
) -> Result<Option<u64>, Error> {
    let ceiling = explicit.unwrap_or(default);
    let root = requested.unwrap_or(ceiling);
    if requested.is_some() && (root > ceiling || explicit.is_some_and(|n| n != root)) {
        return Err(format!("App admission for {key}: App requests {root} bytes, build.root_limit allows {ceiling} bytes, explicit limits must agree").into());
    }
    if let Some(bytes) = release
        && root > bytes
    {
        return Err(format!("App admission for {key}: build.root_limit requests {root} bytes, app.limits allows {bytes} bytes").into());
    }
    if requested.is_some()
        && let Some(bytes) = hirsel_rt_kernel::host::envelope::HostEnvelope::observe()?.memory_limit
        && root > bytes
    {
        return Err(format!(
            "App admission for {key}: App requests {root} bytes, host envelope allows {bytes} bytes"
        )
        .into());
    }
    Ok(requested.filter(|_| explicit.is_none()))
}

pub(crate) fn program_root(
    plan: &CheckedPlan,
    key: &str,
    path: &Path,
    operator: Option<u64>,
) -> Result<Option<u64>, Error> {
    use crate::launch_settings::{self as settings, BUILD_ROOT, DEVELOPMENT_ROOT};
    let Some(&requested) = plan.root_limits.get(key) else {
        return Ok(None);
    };
    let manifest = hirsel_pkg::package_workspace::launch_settings(path)?;
    let explicit = settings::merge(BUILD_ROOT.key, operator, manifest.root_limit)?;
    app_root(key, Some(requested), explicit, DEVELOPMENT_ROOT, None)
}

pub(crate) enum Planned {
    /// No App applies. The ordinary package command keeps its direct meaning.
    Ordinary,
    Composition(Box<CheckedPlan>),
}

/// The compiler boundary: discovery, capture and the checked plan.
pub(crate) trait Planner {
    fn plan(
        &mut self,
        invocation: &Path,
        position: &Path,
        selection: &Selection,
    ) -> Result<Planned, Diagnostic>;
    /// Confirm the captured inputs still match before effects. A changed lock, manifest,
    /// asset or source refuses; the caller replans rather than acting on a stale review.
    fn revalidate(&mut self, plan: &CheckedPlan) -> Result<(), Diagnostic>;
    /// Write the selected members' installations for `target` under `out`. The writer
    /// revalidates the capture itself before any effect.
    fn bundle(
        &mut self,
        plan: &mut CheckedPlan,
        out: &Path,
        target: &str,
    ) -> Result<Vec<crate::app_bundle::Built>, Diagnostic>;
}

/// The compiler's App checker. Discovery runs first, and the bundled `std` the checker
/// evaluates with is loaded only when a composition was found.
pub(crate) struct Checker {
    compiler: hirsel_core_ids::CompilerIdentity,
    store: Option<std::path::PathBuf>,
    /// The caller's package sources (`--package-store`, `--offline`, `--frozen`), which
    /// discovery captures and revalidation reuses. `None` uses the default sources.
    sources: Option<hirsel_pkg_registry::package_sources::PackageSources>,
    /// The same package options as each App image build takes them.
    packages: Vec<String>,
    evaluator: Option<Evaluator>,
}

impl Checker {
    pub fn new(
        compiler: hirsel_core_ids::CompilerIdentity,
        store: Option<std::path::PathBuf>,
    ) -> Self {
        Self {
            compiler,
            store,
            sources: None,
            packages: Vec::new(),
            evaluator: None,
        }
    }

    /// The checker for a compiler request: `--store` is the compiler store the checker
    /// evaluates in, and the package options select the sources discovery resolves from.
    pub fn for_request(
        compiler: hirsel_core_ids::CompilerIdentity,
        request: &Request<Opt>,
    ) -> Result<Self, Error> {
        let (mut store, mut packages) = (None, None);
        let (mut locked, mut offline, mut frozen) = (false, false, false);
        for option in &request.options {
            match option {
                Opt::Store(path) => store = Some(std::path::PathBuf::from(path)),
                Opt::PackageStore(path) => packages = Some(std::path::PathBuf::from(path)),
                Opt::Locked => locked = true,
                Opt::Offline => offline = true,
                Opt::Frozen => frozen = true,
                _ => {}
            }
        }
        let flags =
            crate::app_bundle::package_flags(packages.as_deref(), (locked, offline, frozen))?;
        let mode = hirsel_pkg::package_lock::Mode::of_flags(locked, offline, frozen);
        let sources = (packages.is_some() || mode.offline)
            .then(|| {
                hirsel_pkg_registry::package_sources::PackageSources::with_transport(
                    packages,
                    mode.transport(),
                )
            })
            .transpose()?;
        Ok(Self {
            sources,
            packages: flags,
            ..Self::new(compiler, store)
        })
    }
    /// Reopen `plan`'s reviewed inputs: the capture its effects read.
    pub fn capture(
        &mut self,
        plan: &CheckedPlan,
    ) -> Result<Box<hirsel_core_driver::app::Capture>, Diagnostic> {
        self.evaluator()?.revalidate(plan)
    }

    fn evaluator(&mut self) -> Result<&mut Evaluator, Diagnostic> {
        if self.evaluator.is_none() {
            let store = match self.store.clone() {
                Some(store) => store,
                None => hirsel_config_schema::user_config::compiler_store()
                    .map_err(|e| refusal("APP-PLAN", &e.to_string(), "", ""))?,
            };
            let evaluator = Evaluator::new(self.compiler, &store)
                .map_err(|e| refusal("APP-PLAN", &e.to_string(), "", ""))?;
            self.evaluator = Some(evaluator);
        }
        Ok(self.evaluator.as_mut().expect("set above"))
    }
}

impl Planner for Checker {
    fn plan(
        &mut self,
        invocation: &Path,
        position: &Path,
        selection: &Selection,
    ) -> Result<Planned, Diagnostic> {
        let found = if candidate(&invocation.join(position)) {
            match self.sources.clone() {
                Some(sources) => discover_with_sources(invocation, position, sources)?,
                None => discover(invocation, position)?,
            }
        } else {
            Discovery::Ordinary(invocation.join(position))
        };
        match found {
            Discovery::Ordinary(_) if selection.members.is_empty() => Ok(Planned::Ordinary),
            Discovery::Ordinary(_) => Err(refusal(
                "APP-SELECT",
                "--member selects an App member, and no app.hirsel applies here",
                "",
                "",
            )),
            Discovery::Composition(capture) => Ok(Planned::Composition(Box::new(
                self.evaluator()?.check(&capture, selection)?,
            ))),
        }
    }
    fn revalidate(&mut self, plan: &CheckedPlan) -> Result<(), Diagnostic> {
        self.evaluator()?.revalidate(plan).map(drop)
    }
    fn bundle(
        &mut self,
        plan: &mut CheckedPlan,
        out: &Path,
        target: &str,
    ) -> Result<Vec<crate::app_bundle::Built>, Diagnostic> {
        let packages = self.packages.clone();
        crate::app_bundle::build(self.evaluator()?, plan, out, target, &packages)
    }
}

pub(crate) fn refusal(category: &str, message: &str, key: &str, slot: &str) -> Diagnostic {
    Diagnostic {
        category: category.into(),
        message: message.into(),
        key: key.into(),
        slot: slot.into(),
        sites: Vec::new(),
    }
}

/// Whether the request may name an App. Options that choose another subject (a whole
/// workspace, a recipe, the bundled libraries, an interface query) keep their own meaning.
pub(crate) fn applies(request: &Request<Opt>) -> bool {
    matches!(request.command.name, "inspect" | "run" | "build")
        && !request.options.iter().any(|o| {
            matches!(
                o,
                Opt::Workspace
                    | Opt::Recipe(_)
                    | Opt::InspectStd
                    | Opt::InspectCore
                    | Opt::Interface
                    | Opt::InspectModule(_)
                    | Opt::InspectFilter(_)
                    | Opt::ForeignHeader(_)
                    | Opt::ForeignAbi(_)
                    | Opt::Dependents(_)
                    | Opt::Unused
                    | Opt::InspectLibrary
            )
        })
}

fn candidate(selected: &Path) -> bool {
    selected.is_dir() || (selected.is_file() && selected.extension().is_some_and(|e| e == "hirsel"))
}

/// `build --remote` compiles one package on a builder, and an App's build bundles each
/// selected member, so a remote build whose subject is an App refuses rather than build
/// the bare package beside its `app.hirsel`.
pub(crate) fn refuse_remote(request: &Request<Opt>, invocation: &Path) -> Result<(), Error> {
    let position = request.positional.as_deref().unwrap_or(".");
    if !applies(request) || !candidate(&invocation.join(position)) {
        return Ok(());
    }
    match discover(invocation, Path::new(position)).map_err(Box::new)? {
        Discovery::Ordinary(_) => Ok(()),
        Discovery::Composition(_) => Err(Box::new(refusal(
            "APP-SELECT",
            "build --remote compiles one package; an App build takes no --remote",
            "",
            "",
        ))),
    }
}

fn command(name: &str) -> Command {
    match name {
        "run" => Command::Run,
        "build" => Command::Build,
        "dev" => Command::Dev,
        "deploy" => Command::Deploy,
        _ => Command::Inspect,
    }
}

pub(crate) fn selection(
    command: Command,
    members: Vec<String>,
    disconnected: bool,
    offline: bool,
) -> Selection {
    Selection {
        command,
        members,
        attached: Vec::new(),
        disconnected: disconnected && command == Command::Dev,
        offline: offline && command == Command::Deploy,
    }
}

#[derive(serde::Deserialize)]
struct LaunchPlan {
    environment: Vec<(String, Option<Vec<u8>>)>,
    arguments: Vec<String>,
    package: String,
}

fn launch_plan(
    plan: &CheckedPlan,
    consumer: &str,
    session: &dyn Fn(&EndpointValue) -> Option<String>,
) -> Result<(hirsel_core_net::ReservedEnv, Vec<String>, String), Diagnostic> {
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    use hirsel_core_net::{ReservedEnv, ReservedEnvRefusal};

    let slots = plan
        .ship
        .slots
        .iter()
        .filter(|s| s.key == consumer)
        .map(|s| (s.kind, &s.package))
        .collect::<Vec<_>>();
    let bindings = plan
        .connect
        .bindings
        .iter()
        .filter(|b| b.consumer == consumer)
        .map(|b| {
            let allocated = if b.source == Binding::Session {
                session(b)
            } else {
                None
            };
            (
                &b.slot,
                b.delivery,
                b.source,
                b.required,
                &b.address,
                allocated,
                b.argv_index,
            )
        })
        .collect::<Vec<_>>();
    let fail = |message: &str| refusal("APP-BIND", message, consumer, "");
    let input = encode_fixed(&(
        6u8,
        Kind::Entry,
        Kind::LocalProgram,
        Kind::Link,
        Kind::ProgramInput,
        Kind::PrivateEnv,
        slots,
        bindings,
    ))
    .map_err(|e| fail(&e.to_string()))?;
    let response = crate::request::run_manifest(input).map_err(|e| fail(&e))?;
    let launch = read_fixed::<Result<LaunchPlan, (String, String, String)>>(&response)
        .map_err(|e| fail(&e.to_string()))?
        .map_err(|(category, slot, message)| refusal(&category, &message, consumer, &slot))?;
    let env = ReservedEnv::new(launch.environment).map_err(|error| {
        let slot = match &error {
            ReservedEnvRefusal::Name(n)
            | ReservedEnvRefusal::Value(n)
            | ReservedEnvRefusal::Conflict(n) => n,
        };
        refusal("APP-BIND", &error.to_string(), consumer, slot)
    })?;
    Ok((env, launch.arguments, launch.package))
}

/// Route an App request, or hand the request back unchanged for the ordinary command.
pub(crate) fn route(
    mut request: Request<Opt>,
    planner: &mut dyn Planner,
    ordinary: &mut dyn FnMut(Request<Opt>) -> Result<Outcome, Error>,
) -> Result<Result<Outcome, Request<Opt>>, Error> {
    let members = request
        .options
        .iter()
        .filter_map(|o| {
            if let Opt::DevMember(m) = o {
                Some(m.clone())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let command = command(request.command.name);
    let selection = selection(command, members, false, false);
    let position = request.positional.clone().unwrap_or_else(|| ".".into());
    let invocation = std::env::current_dir()?;
    let plan = match planner
        .plan(&invocation, Path::new(&position), &selection)
        .map_err(Box::new)?
    {
        Planned::Ordinary => return Ok(Err(request)),
        Planned::Composition(plan) => plan,
    };
    if command == Command::Build && request.options.iter().any(|o| matches!(o, Opt::Emit(_))) {
        if !plan.explicit && selection.members.is_empty() {
            return Ok(Err(request));
        }
        return Err(Box::new(refusal(
            "APP-SELECT",
            "--emit selects a package artifact and cannot select an App file or member",
            &plan.key,
            "",
        )));
    }
    request.options.retain(|o| !matches!(o, Opt::DevMember(_)));
    request
        .typed
        .retain(|(o, _)| !matches!(o, Opt::DevMember(_)));
    let json = request.options.contains(&Opt::Json);
    match command {
        Command::Inspect => {
            if json {
                let mut envelope = hirsel_cli_output::Envelope::read("inspect");
                envelope.set_result(plan.inspect_json()?);
                return Ok(Ok(Outcome::Exit(envelope.render(true))));
            } else {
                print!("{}", summary(&plan));
            }
            Ok(Ok(Outcome::Exit(0)))
        }
        Command::Run => {
            if request
                .options
                .iter()
                .any(|o| matches!(o, Opt::RebindDir(_)))
            {
                return Err("an App run cannot rebind directories; bind them in the App".into());
            }
            let foreground = plan
                .own
                .foreground
                .clone()
                .ok_or_else(|| refusal("APP-SELECT", "no entry to run", &plan.key, ""))?;
            let (env, arguments, package) = launch_plan(&plan, &foreground, &|_| None)?;
            let path = plan.workspace.join(package);
            if plan.root_limits.contains_key(&foreground) {
                use crate::launch_settings::BUILD_ROOT;
                let operator = request
                    .options
                    .iter()
                    .find_map(|opt| match opt {
                        Opt::Setting(pair) => pair
                            .split_once('=')
                            .filter(|(key, _)| *key == BUILD_ROOT.key)
                            .map(|(_, v)| BUILD_ROOT.parse(v)),
                        _ => None,
                    })
                    .transpose()?;
                if let Some(root) = program_root(&plan, &foreground, &path, operator)? {
                    request
                        .options
                        .push(Opt::Setting(format!("{}={root}", BUILD_ROOT.key)));
                }
            }
            request.positional = Some(path.to_string_lossy().into_owned());
            request.arguments.extend(arguments);
            planner.revalidate(&plan)?;
            match ordinary(request)? {
                Outcome::Launch(mut launch) => {
                    launch.reserved = env;
                    Ok(Ok(Outcome::Launch(launch)))
                }
                Outcome::Exit(code) if code != 0 => Ok(Ok(Outcome::Exit(code))),
                _ => Err("an App run must launch its entry with its bound inputs".into()),
            }
        }
        Command::Build => {
            let mut plan = plan;
            let out = request
                .options
                .iter()
                .find_map(|o| match o {
                    Opt::Output(path) => Some(invocation.join(path)),
                    _ => None,
                })
                .unwrap_or_else(|| plan.workspace.join("dist"));
            let target = request
                .options
                .iter()
                .find_map(|o| match o {
                    Opt::Target(triple) => Some(triple.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| hirsel_core_driver::host::HOST_TARGET.triple().to_string());
            let built = planner.bundle(&mut plan, &out, &target).map_err(Box::new)?;
            if json {
                let mut envelope = hirsel_cli_output::Envelope::read("build");
                envelope.contract = hirsel_cli_output::ContractMode::Execute;
                let manifests = built.iter().map(|b| &b.manifest).collect::<Vec<_>>();
                envelope.set_result(serde_json::to_value(manifests)?);
                envelope.set_outcome("Built", hirsel_cli_output::Effect::Committed);
                return Ok(Ok(Outcome::Exit(envelope.render(true))));
            }
            for b in &built {
                println!("{} {}", b.key, b.path.display());
            }
            Ok(Ok(Outcome::Exit(0)))
        }
        Command::Dev | Command::Deploy => Ok(Err(request)),
    }
}

/// Human inspection over the same checked value the JSON form prints.
pub(crate) fn summary(plan: &CheckedPlan) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "app {} from {}", plan.key, plan.source.display());
    let _ = writeln!(out, "selected {}", plan.selected.join(", "));
    if let Some(fg) = &plan.own.foreground {
        let _ = writeln!(out, "foreground {fg}");
    }
    for p in &plan.own.providers {
        let _ = writeln!(out, "owned {p}");
    }
    for a in &plan.own.attached {
        let _ = writeln!(out, "attached {a}");
    }
    for f in &plan.ship.files {
        let _ = writeln!(out, "file {} {} ({:?})", f.owner, f.destination, f.reason);
    }
    for b in &plan.connect.bindings {
        let required = if b.required { "required" } else { "optional" };
        let _ = writeln!(
            out,
            "input {}.{} {required} {:?} from {}",
            b.consumer, b.slot, b.source, b.provider
        );
    }
    for (key, recipe) in &plan.release.recipes {
        let state = match recipe {
            None => "missing",
            Some(_)
                if plan
                    .unresolved
                    .iter()
                    .any(|u| u == &format!("unverified recipe {key}")) =>
            {
                "supplied, unverified"
            }
            Some(_) => "verified",
        };
        let _ = writeln!(out, "recipe {key} {state}");
    }
    for u in &plan.unresolved {
        let _ = writeln!(out, "unresolved {u}");
    }
    let _ = writeln!(out, "desired {}", plan.desired_state_digest);
    out
}

pub(crate) mod distribution;
