use super::{
    Error, LOOPBACK, Options, STOP, channel::DevChannel, control, directory, proxy, serve_place,
    session,
};
use crate::cli_tools::place_starter;
use hirsel_cli_args::{DevOption as Opt, Request};
use hirsel_core_driver::app::{
    Binding, Capture, CheckedPlan, Command, Discovery, Kind, Protocol, discover,
};
use hirsel_pkg::{package_dir::MANIFEST, package_manifest::Manifest};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    net::{SocketAddr, TcpListener},
    path::{Component, Path, PathBuf},
    sync::{Arc, atomic::Ordering},
    thread,
};

/// The SDK a dev session writes for a served Place.
pub(super) enum SdkLanguage {
    Ts(String),
    Swift(String),
}

/// One program argument of a served Place: literal text, or a peer's listener.
enum PlaceArgument {
    Literal(String),
    Peer(String),
    Origin(String),
}

pub(super) struct Output {
    language: SdkLanguage,
    path: PathBuf,
}

impl Output {
    fn resolve(root: &Path, language: SdkLanguage, store: Option<&Path>) -> Result<Self, Error> {
        let (SdkLanguage::Swift(path) | SdkLanguage::Ts(path)) = &language;
        let relative = Path::new(path);
        if path.is_empty()
            || !relative
                .components()
                .all(|c| matches!(c, Component::Normal(part) if part != ".hirsel-dev"))
        {
            return Err(
                format!("dev SDK output {path:?} must be a workspace-relative directory").into(),
            );
        }
        let supplied = root.join(relative);
        if supplied.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Err(format!("dev SDK output {} is a symlink", supplied.display()).into());
        }
        let path = directory::resolve(&supplied)?;
        if !path.starts_with(root)
            || path == root
            || path
                .strip_prefix(root)?
                .components()
                .any(|part| part.as_os_str() == ".hirsel-dev")
        {
            return Err(format!("dev SDK output {} leaves its workspace", path.display()).into());
        }
        if let Some(store) = store {
            directory::check_overlap(&path, &directory::resolve(&std::path::absolute(store)?)?)?;
        }
        Ok(Self { language, path })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn write(&self, description: &hirsel_sdk::Describe) -> Result<(), Error> {
        let frame = hirsel_bundled::FRAME_SCHEMA;
        match self.language {
            SdkLanguage::Ts(_) => hirsel_sdk::write_with_frame(description, frame, &self.path),
            SdkLanguage::Swift(_) => hirsel_sdk::write_swift_remote(description, frame, &self.path),
        }
        .map_err(|error| format!("{}: {error}", self.path.display()).into())
    }
}

struct Member {
    options: Options,
    arguments: Vec<PlaceArgument>,
}

struct Edge {
    name: String,
    routes: Vec<(String, String)>,
}

struct Plan {
    members: Vec<Member>,
    edges: Vec<Edge>,
}

/// A dev session served here, or one an App's program members or tools ran to completion.
enum Served {
    Places(Plan),
    Session(i32),
}

#[path = "dev_app_session.rs"]
mod app_session;

fn plan(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: Request<Opt>,
) -> Result<Served, Error> {
    let all = invocation.options.contains(&Opt::DevPrepare);
    let single = invocation
        .options
        .iter()
        .any(|o| matches!(o, Opt::DevPrepareClass(_)));
    if all && single {
        return Err("--prepare cannot be combined with --prepare-class".into());
    }
    if (all || single) && invocation.options.contains(&Opt::Fresh) {
        return Err("preparation cannot be combined with --fresh".into());
    }
    let root = fs::canonicalize(invocation.positional.as_deref().unwrap_or("."))?;
    if root.is_dir()
        && let Some(file) =
            hirsel_pkg::package_workspace::read_manifest(&fs::File::open(&root)?, &root)?
    {
        Manifest::parse(&file.bytes, &root.join(MANIFEST))?;
    }
    if let Some((app, capture)) = checked_app(compiler, &invocation)? {
        if invocation
            .options
            .iter()
            .any(|o| matches!(o, Opt::Grant(_) | Opt::Dir(_)))
            && let Some(host) = app
                .ship
                .slots
                .iter()
                .find(|f| f.kind == Kind::Host && app.local_group(&f.key).is_some())
        {
            return Err(app_refusal(
                &host.key,
                "a deployed Place declares grants in Program",
            ));
        }
        if app_session::applies(&app)? {
            return Ok(Served::Session(app_session::run(
                compiler,
                &invocation,
                &app,
                &capture,
            )?));
        }
        return app_plan(compiler, &invocation, &app, &capture);
    }
    let mut selected = BTreeSet::new();
    for flag in &invocation.options {
        if let Opt::DevMember(name) = flag
            && !selected.insert(name.clone())
        {
            return Err(format!("repeated dev member {name:?}").into());
        }
    }
    {
        if !selected.is_empty() {
            return Err("--member selects an app.hirsel Place".into());
        }
        let name = root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy()
            .into_owned();
        let launch = hirsel_pkg::package_workspace::launch_settings(&root)?;
        let starter = place_starter::is_local(&root);
        let mut options = Options::read(compiler, &invocation, root, name, false, &launch)?;
        let arguments = if starter {
            options.sdk.push(Output::resolve(
                &options.server,
                SdkLanguage::Ts(place_starter::SDK_OUTPUT.into()),
                options.store.as_deref(),
            )?);
            vec![
                PlaceArgument::Literal("--origin".into()),
                PlaceArgument::Origin(options.name.clone()),
            ]
        } else {
            Vec::new()
        };
        return Ok(Served::Places(Plan {
            members: vec![Member { options, arguments }],
            edges: Vec::new(),
        }));
    }
}

/// The checked dev plan of the App that applies to the invocation (APP-4), revalidated
/// before any effect, with the capture it was revalidated against. `None` keeps a package
/// session.
fn checked_app(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: &Request<Opt>,
) -> Result<Option<(CheckedPlan, Box<Capture>)>, Error> {
    use crate::app_cli::{Planned, Planner};
    let directory = std::env::current_dir()?;
    let position = PathBuf::from(invocation.positional.as_deref().unwrap_or("."));
    let selected = directory.join(&position);
    if !(selected.is_dir()
        || selected.is_file() && selected.extension().is_some_and(|e| e == "hirsel"))
        || matches!(discover(&directory, &position)?, Discovery::Ordinary(_))
    {
        return refuse_app_inputs(invocation).map(|()| None);
    }
    let (selection, addresses) = dev_selection(invocation)?;
    let mut checker = crate::app_cli::Checker::new(compiler, None);
    match checker.plan(&directory, &position, &selection)? {
        Planned::Ordinary => refuse_app_inputs(invocation).map(|()| None),
        Planned::Composition(mut plan) => {
            let capture = checker.capture(&plan)?;
            crate::app_dev::attach::deliver(&mut plan, &addresses);
            Ok(Some((*plan, capture)))
        }
    }
}

pub(in crate::request) fn secret_catalog(
    compiler: hirsel_core_ids::CompilerIdentity,
    path: &Path,
    init: bool,
    manifest: Option<&hirsel_cli_launcher::operator_cli::config::Declaration>,
) -> Result<(PathBuf, directory::AppHome), Error> {
    use crate::app_cli::{Checker, Planned, Planner, Selection};
    use crate::app_dev::{Runtime, SessionPlan};
    let mut checker = Checker::new(compiler, None);
    let selection = Selection {
        command: Command::Dev,
        ..Default::default()
    };
    let Planned::Composition(plan) = checker.plan(&std::env::current_dir()?, path, &selection)?
    else {
        return Err("--app requires an App directory or composition file".into());
    };
    let session = SessionPlan::from_checked(&plan, &BTreeSet::new())?;
    if !session.members.iter().any(|m| m.runtime == Runtime::Place) {
        return Err(app_refusal(
            &plan.key,
            "the App selects no local Place to serve",
        ));
    }
    let workspace = fs::canonicalize(&plan.workspace)?;
    if let Some(manifest) = manifest
        && (manifest.revision.as_deref() != Some(&plan.key)
            || manifest.base.canonicalize()? != workspace)
    {
        return Err("--manifest must name the same workspace and App as --app".into());
    }
    checker.revalidate(&plan)?;
    let access = if init {
        directory::AppAccess::Init
    } else {
        directory::AppAccess::Existing
    };
    let home = directory::AppHome::open(&workspace, &plan.key, access)?;
    Ok((home.catalog(), home))
}

/// Each attached `(consumer, slot)` to the address the caller delivers for it.
type Addresses = BTreeMap<(String, String), String>;

/// The dev invocation's App selection: its `--member` keys, its `--attach` inputs with the
/// address each delivers, and `--disconnected`.
fn dev_selection(
    invocation: &Request<Opt>,
) -> Result<(hirsel_core_driver::app::Selection, Addresses), Error> {
    let mut selection = hirsel_core_driver::app::Selection {
        command: Command::Dev,
        ..Default::default()
    };
    let mut addresses = BTreeMap::new();
    for o in &invocation.options {
        match o {
            Opt::DevMember(m) => selection.members.push(m.clone()),
            Opt::DevAttach(text) => {
                let (a, address) = crate::app_dev::attach::attachment(text)?;
                addresses.insert((a.key.clone(), a.slot.clone()), address);
                selection.attached.push(a);
            }
            Opt::DevDisconnected => selection.disconnected = true,
            _ => {}
        }
    }
    Ok((selection, addresses))
}

/// `--attach` and `--disconnected` bind an App's declared inputs and `--approve-classes`
/// approves its classes; a package session has neither.
fn refuse_app_inputs(invocation: &Request<Opt>) -> Result<(), Error> {
    if invocation
        .options
        .iter()
        .any(|o| matches!(o, Opt::DevPrepare | Opt::DevPrepareClass(_)))
    {
        return Err("preparation requires an App with selected classes".into());
    }
    if invocation
        .options
        .iter()
        .any(|o| matches!(o, Opt::DevAttach(_) | Opt::DevDisconnected))
    {
        return Err("--attach and --disconnected bind the inputs of an App (app.hirsel)".into());
    }
    if invocation
        .options
        .iter()
        .any(|o| matches!(o, Opt::MemberRecipe(_) | Opt::CodeStore(_)))
    {
        return Err("--recipe and --code-store require an App with pinned Place classes".into());
    }
    if invocation
        .options
        .iter()
        .any(|o| matches!(o, Opt::DevApproveClasses(_)))
    {
        return Err("--approve-classes approves the classes of an App (app.hirsel)".into());
    }
    Ok(())
}

/// Serve each local Place of a checked App under its exact member key, with the service
/// arguments the plan bound and the release memory its `app.limits` admits. An App with
/// program members or tools runs as an [`app_session`] instead.
fn app_plan(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: &Request<Opt>,
    app: &CheckedPlan,
    capture: &Capture,
) -> Result<Served, Error> {
    use crate::app_dev::{ServiceArg, SessionPlan};
    let session = SessionPlan::from_checked(app, &BTreeSet::new())?;
    let workspace = fs::canonicalize(&app.workspace)?;
    let mut outputs: Vec<PathBuf> = Vec::new();
    let mut members = Vec::new();
    for m in &session.members {
        let mut member = lower_place(compiler, invocation, app, &workspace, m, &mut outputs)?;
        for a in &m.args {
            let e = match a {
                ServiceArg::ArgText(text) => {
                    member.arguments.push(PlaceArgument::Literal(text.clone()));
                    continue;
                }
                ServiceArg::ArgEndpoint(e) => e,
            };
            let http = e.protocol == Protocol::Http;
            member.arguments.push(match e.source {
                Binding::Absent if e.required => {
                    return Err(app_refusal(&m.key, "a required input has no provider"));
                }
                Binding::Absent => continue,
                Binding::Contract => {
                    return Err(app_refusal(
                        &m.key,
                        "a contract binding is not a local delivery",
                    ));
                }
                Binding::External if http && !e.address.contains("://") => {
                    PlaceArgument::Literal(format!("http://{}", e.address))
                }
                Binding::External => PlaceArgument::Literal(e.address.clone()),
                Binding::Session if http => PlaceArgument::Origin(e.provider.clone()),
                Binding::Session => PlaceArgument::Peer(e.provider.clone()),
            });
        }
        members.push(member);
    }
    if members.is_empty() {
        return Err(app_refusal(
            &app.key,
            "the App selects no local Place to serve",
        ));
    }
    for member in &members {
        for output in &outputs {
            if member.options.server.starts_with(output) {
                return Err(
                    format!("SDK output {} contains a Place directory", output.display()).into(),
                );
            }
        }
    }
    single_place_options(members.len(), invocation)?;
    if prepare_catalog(invocation, app, capture, &workspace, &mut members)? {
        return Ok(Served::Session(0));
    }
    Ok(Served::Places(Plan {
        members,
        edges: Vec::new(),
    }))
}

/// Bind and review all selected Place classes before starting any Place, program or tool.
fn prepare_catalog<'a>(
    invocation: &Request<Opt>,
    app: &CheckedPlan,
    capture: &Capture,
    workspace: &Path,
    members: impl IntoIterator<Item = &'a mut Member>,
) -> Result<bool, Error> {
    let bindings = invocation.options.iter().filter_map(|o| match o {
        Opt::MemberRecipe(text) => Some(text.as_str()),
        _ => None,
    });
    let store = invocation.options.iter().find_map(|o| match o {
        Opt::CodeStore(path) => Some(Path::new(path)),
        _ => None,
    });
    let recipes =
        hirsel_cli_launcher::operator_cli::config::DevRecipes::open(app, capture, bindings, store)
            .map_err(|why| app_refusal(&app.key, &why.to_string()))?;
    let mut members = members.into_iter().collect::<Vec<_>>();
    for member in &mut members {
        member.options.recipes = recipes.clone();
        member.options.classes = hirsel_cli_launcher::operator_cli::config::dev_class_lines(
            app,
            capture,
            &member.options.name,
            &recipes,
        )
        .map_err(|why| app_refusal(&member.options.name, &why.to_string()))?;
    }
    let target = invocation
        .options
        .iter()
        .find_map(|o| match o {
            Opt::DevPrepareClass(target) => Some(target.as_str()),
            _ => None,
        })
        .map(|target| {
            let lines = members.iter().enumerate().flat_map(|(i, m)| {
                m.options
                    .classes
                    .iter()
                    .map(move |line| (i, m.options.name.as_str(), line))
            });
            prepare_target(target, lines)
        })
        .transpose()?;
    let all = invocation.options.contains(&Opt::DevPrepare);
    if all
        && members
            .iter()
            .all(|member| member.options.classes.is_empty())
    {
        return Err("--prepare requires an App with selected classes".into());
    }
    if members.is_empty() {
        return Ok(false);
    }
    let state = share_catalog(workspace, &app.key, &mut members)?;
    approve_classes(invocation, &members, state.clone())?;
    if !all && target.is_none() {
        return Ok(false);
    }
    let options = &members[0].options;
    let trace = tempfile::tempdir()?;
    let telemetry = super::telemetry::Session::start(
        trace.path(),
        "prepare".into(),
        options.name.clone(),
        options.json,
    )?;
    let mut catalog = super::Packed::start(
        options.compiler,
        &state,
        members.len() as u64,
        options.platform_host.as_deref(),
        options.timing,
        options.policy,
        telemetry,
    )?;
    if let Some((index, param, root)) = target {
        let options = &members[index].options;
        prepare_classes(&mut catalog, options, Some(&param))?;
        control::announce_prepared(options.json, &options.name, &param, &root)?;
    } else {
        for member in members {
            let options = &member.options;
            if !options.classes.is_empty() {
                prepare_hub(&mut catalog, options)?;
            }
        }
    }
    Ok(true)
}

fn prepare_classes(
    catalog: &mut super::Packed,
    options: &Options,
    target: Option<&str>,
) -> io::Result<()> {
    catalog.prepare_classes(
        &options.name,
        target,
        &options.classes,
        &options.recipes,
        super::stopped,
    )
}

fn prepare_hub(catalog: &mut super::Packed, options: &Options) -> Result<(), Error> {
    let inputs = super::sources(&options.server)?;
    let limit = options
        .build_root
        .or(inputs.root_limit)
        .unwrap_or(crate::launch_settings::DEV_PLACE_ROOT);
    if options.release_memory.is_some_and(|memory| limit > memory) {
        return Err(app_refusal(
            &options.name,
            "the Hub exceeds the release memory",
        ));
    }
    let app = options.app.as_ref().expect("selected App Hub");
    let directory = directory::Directory::open_in(
        &app.root,
        &options.server,
        options.store.as_deref(),
        false,
        Some(&inputs.protected),
    )?;
    directory.verify(&inputs.protected)?;
    let generation = directory.allocate()?;
    let args = options.build_args(&directory, generation.path(), &inputs)?;
    let timing = options.timing;
    thread::scope(|scope| -> io::Result<()> {
        let build = scope.spawn(move || super::compiler::Compiler::prepare_hub(timing, &args));
        let admitted = prepare_classes(catalog, options, None);
        let built = build
            .join()
            .map_err(|_| io::Error::other("dev Hub build failed"))?;
        admitted?;
        built
    })?;
    if !hirsel_launch::is_place(&fs::File::open(generation.path())?) {
        return Err(app_refusal(&options.name, "a class Hub must serve a Place"));
    }
    let host = crate::launcher::Image::dev_executable(
        generation.path(),
        options.n_place,
        options.exec_args(&inputs),
    )?;
    super::packed::class_slots(options, &host)?;
    for line in &options.classes {
        if let crate::operator::Code::Pinned(root) = &line.code {
            control::announce_prepared(options.json, &options.name, &line.param, root)?;
        }
    }
    Ok(())
}

pub(super) fn prepare_target<'a>(
    target: &str,
    lines: impl Iterator<Item = (usize, &'a str, &'a crate::operator::ClassLine)>,
) -> Result<(usize, String, [u8; 32]), Error> {
    let mut found = lines.filter(|(_, hub, line)| format!("{hub}/{}", line.param) == target);
    let Some((index, _, line)) = found.next() else {
        return Err(format!(
            "--prepare-class expected a selected HUB_KEY/CLASS_PARAMETER, got {target:?}"
        )
        .into());
    };
    if found.next().is_some() {
        return Err(format!("ambiguous --prepare-class target {target:?}").into());
    }
    let crate::operator::Code::Pinned(root) = line.code else {
        return Err(
            format!("--prepare-class requires a pinned class, {target:?} is Published").into(),
        );
    };
    Ok((index, line.param.clone(), root))
}

/// Review every selected Hub member's requested class lines against the developer's approval
/// in the session's Catalog state `state`, before anything starts. A pending review is
/// announced, then approved only by `--approve-classes` naming its digest or by the verdict
/// prompt on a terminal.
fn approve_classes(
    invocation: &Request<Opt>,
    members: &[&mut Member],
    state: PathBuf,
) -> Result<(), Error> {
    use super::classes::{Answer, CatalogRecord, Review, settle};
    use std::io::IsTerminal as _;
    let requests = members
        .iter()
        .filter(|m| !m.options.classes.is_empty())
        .map(|m| (m.options.name.clone(), m.options.classes.clone()))
        .collect::<Vec<_>>();
    if requests.is_empty() {
        return Ok(());
    }
    let mut record = CatalogRecord {
        state,
        members: members.len() as u64,
    };
    let review = Review::new(&record, &requests)?;
    let json = members.iter().any(|m| m.options.json);
    let digest = invocation.options.iter().find_map(|o| match o {
        Opt::DevApproveClasses(digest) => Some(digest.clone()),
        _ => None,
    });
    let stdin = std::io::stdin();
    let answer = match digest {
        Some(digest) => Answer::Digest(digest),
        None if stdin.is_terminal() => Answer::Prompt(stdin.lock(), std::io::stderr()),
        None => Answer::None,
    };
    settle(&review, &mut record, answer, |review| {
        control::announce_classes(json, review)
    })
}

/// Give each selected Place member of App `app` in `workspace` its own dev state root in the
/// App's home, and the session one Catalog they share, with a Place for each. Returns the
/// Catalog's state directory.
fn share_catalog(
    workspace: &Path,
    app: &str,
    members: &mut [&mut Member],
) -> Result<PathBuf, Error> {
    let fresh = members.iter().any(|m| m.options.fresh);
    let home = Arc::new(directory::AppHome::open(
        workspace,
        app,
        directory::AppAccess::Dev { fresh },
    )?);
    let keys: Vec<(String, PathBuf)> = members
        .iter()
        .map(|m| (m.options.name.clone(), m.options.server.clone()))
        .collect();
    let keys: Vec<(&str, &Path)> = keys
        .iter()
        .map(|(k, p)| (k.as_str(), p.as_path()))
        .collect();
    let shares = super::packed::AppMember::allocate(&home, &keys);
    for (member, share) in members.iter_mut().zip(shares) {
        member.options.app = Some(share);
    }
    Ok(home.catalog())
}

/// Refuse program arguments, `--link`, `--store` and `--port` when `count` Places serve:
/// each binds one Place.
fn single_place_options(count: usize, invocation: &Request<Opt>) -> Result<(), Error> {
    if count < 2 {
        return Ok(());
    }
    if !invocation.arguments.is_empty() {
        return Err("program arguments require one selected App Place; select --member".into());
    }
    for o in &invocation.options {
        let flag = match o {
            Opt::Link => "--link",
            Opt::Store(_) => "--store",
            Opt::DevPort(_) => "--port",
            _ => continue,
        };
        return Err(format!("{flag} requires one selected App Place; select --member").into());
    }
    Ok(())
}

fn app_refusal(key: &str, why: &str) -> Error {
    Box::new(crate::app_cli::refusal("APP-DEV", why, key, ""))
}

/// Lower one App Place to its dev worker's options: its package, `app.workdir`, `app.sdk`
/// outputs (checked against every output of the session in `outputs`), the release memory
/// its `app.limits` admits and its fixed listener. The arguments hold only what the local
/// starter adds; the plan's service arguments are the caller's.
fn lower_place(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: &Request<Opt>,
    app: &CheckedPlan,
    workspace: &Path,
    m: &crate::app_dev::Member,
    outputs: &mut Vec<PathBuf>,
) -> Result<Member, Error> {
    let refuse = app_refusal;
    if let Some(f) = app
        .own
        .configuration
        .iter()
        .find(|f| matches!(f.kind, Kind::TemplateSdk | Kind::ProtocolSdk))
    {
        return Err(refuse(
            &f.key,
            "dev serves an App's Places with their own SDKs; shared SDKs need the session's Catalog",
        ));
    }
    if !m.env.is_empty() {
        return Err(refuse(
            &m.key,
            "a dev Place takes its inputs as service arguments",
        ));
    }
    if m.exports.len() > 1 {
        return Err(refuse(&m.key, "a dev Place serves one listener"));
    }
    let package = app
        .ship
        .slots
        .iter()
        .find(|f| f.key == m.key && matches!(f.kind, Kind::Host | Kind::Local))
        .map(|f| f.package.as_str())
        .ok_or_else(|| refuse(&m.key, "member is not a selected Place"))?;
    let server = fs::canonicalize(app.workspace.join(package))?;
    let launch = hirsel_pkg::package_workspace::launch_settings(&server)?;
    let mut options = Options::read(
        compiler,
        invocation,
        server,
        m.key.clone(),
        package != ".",
        &launch,
    )?;
    options.release_memory = app.own.memory_for(&m.key);
    for f in app.own.configuration.iter().filter(|f| f.key == m.key) {
        match f.kind {
            Kind::Workdir => options.workdir = fs::canonicalize(workspace.join(&f.value))?,
            Kind::Sdk => {
                let language = match f.slot.as_str() {
                    "ts" => SdkLanguage::Ts(f.value.clone()),
                    "swift" => SdkLanguage::Swift(f.value.clone()),
                    _ => return Err(refuse(&m.key, "an SDK language is ts or swift")),
                };
                let output = Output::resolve(workspace, language, options.store.as_deref())?;
                for existing in outputs.iter() {
                    directory::check_overlap(&output.path, existing)?;
                }
                outputs.push(output.path.clone());
                options.sdk.push(output);
            }
            _ => {}
        }
    }
    if let Some(fixed) = m
        .exports
        .first()
        .filter(|e| !e.fixed.is_empty() && options.port == 0)
    {
        let address: SocketAddr = fixed
            .fixed
            .parse()
            .map_err(|_| refuse(&m.key, "a dev listener needs a loopback socket address"))?;
        if !address.ip().is_loopback() {
            return Err(refuse(
                &m.key,
                "a dev listener needs a loopback socket address",
            ));
        }
        options.port = address.port();
    }
    let mut arguments = Vec::new();
    if place_starter::is_local(&options.server) {
        options.sdk.push(Output::resolve(
            &options.server,
            SdkLanguage::Ts(place_starter::SDK_OUTPUT.into()),
            options.store.as_deref(),
        )?);
        arguments.push(PlaceArgument::Literal("--origin".into()));
        arguments.push(PlaceArgument::Origin(m.key.clone()));
    }
    Ok(Member { options, arguments })
}

fn class_listener(root: &Path, public: u16) -> io::Result<TcpListener> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};
    let path = crate::launcher::private_dir(root.to_owned())?.join(format!("class-port-{public}"));
    let held = match fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
    {
        Ok(file) => {
            if !file.metadata()?.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "expected a regular class port file",
                ));
            }
            let mut text = String::new();
            file.take(6).read_to_string(&mut text)?;
            let port = text
                .parse::<u16>()
                .ok()
                .filter(|p| *p != 0 && p.to_string() == text)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid saved class listener port",
                    )
                })?;
            Some(port)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let address = SocketAddr::new(LOOPBACK.ip(), held.unwrap_or(0));
    let listener = TcpListener::bind(address)
        .map_err(|why| io::Error::new(why.kind(), format!("class listener {address}: {why}")))?;
    if held.is_none() {
        hirsel_pkg::fs::atomic_write(&path, listener.local_addr()?.port().to_string().as_bytes())
            .map_err(io::Error::other)?;
    }
    Ok(listener)
}

fn backend_listener(options: &Options) -> std::io::Result<TcpListener> {
    if options.port != 0
        && !options.classes.is_empty()
        && let Some(app) = &options.app
    {
        return class_listener(&app.root, options.port);
    }
    TcpListener::bind(LOOPBACK)
}

pub(super) fn run(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: Request<Opt>,
) -> Result<i32, Error> {
    let Plan { members, edges } = match plan(compiler, invocation)? {
        Served::Places(plan) => plan,
        Served::Session(code) => return Ok(code),
    };
    let json = members.first().is_some_and(|member| member.options.json);
    let bind = |name: &str, port| {
        let address = SocketAddr::new(LOOPBACK.ip(), port);
        TcpListener::bind(address).map_err(|error| format!("{name}: listen on {address}: {error}"))
    };
    let mut addresses = BTreeMap::<String, SocketAddr>::new();
    let mut workers = Vec::new();
    let mut backends = BTreeMap::new();
    for member in members {
        let options = &member.options;
        let public = bind(&options.name, options.port)?;
        let backend = backend_listener(options)?;
        let current = session::Releases::for_member(&options.name);
        let channel = DevChannel::new();
        let route_channel = (!options.no_reload).then(|| channel.clone());
        addresses.insert(options.name.clone(), public.local_addr()?);
        backends.insert(
            options.name.clone(),
            (backend.local_addr()?, Arc::clone(&current), route_channel),
        );
        workers.push((
            member,
            public,
            backend,
            current,
            channel,
            serde_json::Map::new(),
        ));
    }
    let mut fronts = Vec::new();
    for edge in &edges {
        let listener = bind(&edge.name, 0)?;
        let address = listener.local_addr()?;
        addresses.insert(edge.name.clone(), address);
        for (member, .., member_edges) in &mut workers {
            if edge.routes.iter().any(|(_, m)| m == &member.options.name) {
                member_edges.insert(edge.name.clone(), address.to_string().into());
            }
        }
        let mut routes: Vec<session::Route> = edge
            .routes
            .iter()
            .map(|(prefix, member)| {
                let (backend, current, channel) = &backends[member];
                session::Route {
                    prefix: prefix.clone(),
                    backend: *backend,
                    current: Arc::clone(current),
                    channel: channel.clone(),
                    automatic: false,
                }
            })
            .collect();
        for (member, (backend, current, channel)) in &backends {
            if let Some(key) = crate::launcher::place_key(member) {
                let prefix = format!("/place/{key}");
                if !edge.routes.iter().any(|(path, _)| path == &prefix) {
                    routes.push(session::Route {
                        prefix,
                        backend: *backend,
                        current: Arc::clone(current),
                        channel: channel.clone(),
                        automatic: true,
                    });
                }
            }
        }
        fronts.push((edge.name.as_str(), listener, routes));
    }
    for (member, ..) in &mut workers {
        let options = &mut member.options;
        let peer = |peer: &str| {
            addresses
                .get(peer)
                .copied()
                .ok_or_else(|| format!("{}: peer {peer:?} is not selected", options.name))
        };
        let mut arguments = Vec::new();
        for argument in member.arguments.drain(..) {
            arguments.push(match argument {
                PlaceArgument::Literal(text) => text,
                PlaceArgument::Peer(name) => peer(&name)?.to_string(),
                PlaceArgument::Origin(name) => format!("http://{}", peer(&name)?),
            });
        }
        let own = addresses[&options.name];
        arguments.extend(
            options
                .arguments
                .drain(..)
                .map(|argument| match argument.as_str() {
                    "{listen}" => own.to_string(),
                    "{origin}" => format!("http://{own}"),
                    _ => argument,
                }),
        );
        options.arguments = arguments;
        options.validate_arguments()?;
    }
    let mut proxies = Vec::new();
    for (name, listener, routes) in fronts {
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        proxies.push(proxy::Proxy::start(
            listener,
            proxy::Front::Edge(Arc::from(routes)),
        )?);
        control::announce_edge(json, name, address)?;
    }
    let result = serve_members(workers);
    for proxy in proxies {
        proxy.stop()?;
    }
    result
}

type Worker = (
    Member,
    TcpListener,
    TcpListener,
    session::Current,
    DevChannel,
    serde_json::Map<String, serde_json::Value>,
);

fn serve_members(mut workers: Vec<Worker>) -> Result<i32, Error> {
    let first = workers.pop().expect("a nonempty selection");
    thread::scope(|scope| {
        let mut threads = Vec::new();
        for worker in workers {
            let started = thread::Builder::new()
                .name(worker.0.options.name.clone())
                .spawn_scoped(scope, move || run_member(worker));
            match started {
                Ok(worker) => threads.push(worker),
                Err(error) => {
                    STOP.store(true, Ordering::Relaxed);
                    return Err(error.into());
                }
            }
        }
        // Keep the terminal thread as the parent of the one-Place session.
        let mut results = vec![run_member(first)];
        for worker in threads {
            results.push(worker.join().map_err(|_| "dev worker panicked")?);
        }
        let mut code = 0;
        for result in results {
            match result {
                Ok(status) => code = code.max(status),
                Err((true, _)) => return Err(super::HeldStore.into()),
                Err((false, message)) => return Err(message.into()),
            }
        }
        Ok(code)
    })
}

fn run_member(
    (member, public, backend, current, channel, edges): Worker,
) -> Result<i32, (bool, String)> {
    struct StopSession;
    impl Drop for StopSession {
        fn drop(&mut self) {
            STOP.store(true, Ordering::Relaxed);
        }
    }
    let _stop = StopSession;
    let name = member.options.name.clone();
    serve_place(
        member.options,
        public,
        backend,
        current,
        channel,
        edges.into(),
    )
    .map_err(|error| (error.is::<super::HeldStore>(), format!("{name}: {error}")))
}

#[test]
fn fixed_class_listener_rebinds_exactly_or_refuses() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("member");
    let listener = class_listener(&root, 8080).unwrap();
    let original = listener.local_addr().unwrap();
    assert!(original.ip().is_loopback());
    assert_eq!(
        class_listener(&root, 8080).unwrap_err().kind(),
        io::ErrorKind::AddrInUse
    );
    let other = class_listener(&root, 9090).unwrap();
    assert_ne!(other.local_addr().unwrap(), original);
    drop(listener);
    let reopened = class_listener(&root, 8080).unwrap();
    assert_eq!(reopened.local_addr().unwrap(), original);
    drop(reopened);
    fs::write(root.join("class-port-8080"), b"0").unwrap();
    assert_eq!(
        class_listener(&root, 8080).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}
