//! Laws of a driver release compiled from source: the `lanterns` driver of the
//! host laws and each of two clients are checked and linked into one module
//! per client by [`CheckProduct::link_driver`], and every start goes through
//! [`DriverBoundary::launch`]. No descriptor is laid out by hand: the image
//! facts come from the PROG-9 descriptors the compiler emitted, the inventory
//! from the check, and only admission compares the two.

use super::boundary::*;
use super::boundary_laws::{Delivered, EVIDENCE, Guest, start};
use super::host_laws::{CLOCK, DIR, LAMP, SECRET, host, inventory, ty};
use super::{ReleaseRefusal, ServedRoots, release_of};
use hirsel_core_driver::driver_inventory::{
    CheckedHeader, DriverInventory, DriverLink, HeaderParam, LinkedDriver, ParamMode,
};
use hirsel_core_driver::native::{Link, NativeOptions};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{CheckProduct, CheckRequest, Driver, LibraryInput};
use hirsel_core_ids::DefPath;
use hirsel_core_layout::OutputKind;
use hirsel_core_layout::driver_abi::inventory::Call;
use hirsel_core_resolve::{DriverProgram, DriverProgramEntry, PackageNamespace};
use hirsel_meter::Meter;
use hirsel_mod::Module;
use hirsel_pkg::package_content::DriverContent;
use hirsel_pkg::package_manifest::{Callable, DriverEntry, DriverProtocol};
use hirsel_rt_host::driver_host::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The driver's functions: Host `begin` (primary, with a final owned input),
/// `light` (a phase) and `inspect`, and a Public `sum`.
const DRIVER: &str = "
pub type Config: key { n: u64 }
pub type Fault: key { code: u64 }

pub fn begin(dir: Dir, ticks: Clock, lamp: Random, take config: Config) -> Result[(), Fault] {
    Ok(())
}

pub fn light(dir: Dir, lamp: Random) -> Result[(), Fault] {
    Ok(())
}

pub fn inspect() -> u64 {
    3u64
}

pub fn sum(a: u64, b: u64) -> u64 {
    a + b
}
";

/// A client: its producer `configure` and the reference target `enlist`,
/// whose bodies differ between the two clients.
fn client(n: u64) -> String {
    format!(
        "
pub fn configure(token: Stdout) -> Result[Config, Fault] {{
    Ok(Config(n: {n}u64))
}}

pub fn enlist() -> u64 {{
    {n}u64
}}
"
    )
}

fn path(name: &str) -> DefPath {
    DefPath::from_full(&format!("app@1/main/{name}")).unwrap()
}

fn param(name: &str, t: u8, mode: ParamMode) -> HeaderParam {
    HeaderParam {
        name: name.into(),
        ty: ty(t),
        mode,
    }
}

/// What the driver's check resolved, beside the product.
struct Resolved {
    content: DriverContent,
    producer: DefPath,
    references: BTreeMap<String, DefPath>,
    phases: BTreeSet<String>,
    headers: BTreeMap<DefPath, CheckedHeader>,
    fixture: DriverInventory,
}

impl Resolved {
    fn new() -> Self {
        let callable = |call, name: &str| Callable {
            call,
            path: path(name),
        };
        let plain = ParamMode::Plain;
        let header = |params, ok| CheckedHeader {
            params,
            ok: ty(ok),
            error: ty(61),
        };
        Self {
            content: DriverContent {
                open_alias: "client".into(),
                entry: DriverEntry::Hosted {
                    key: "begin".into(),
                    produce: Some(vec!["configure".into()]),
                },
                callables: BTreeMap::from([
                    ("begin".into(), callable(Call::Host, "begin")),
                    ("inspect".into(), callable(Call::Host, "inspect")),
                    ("light".into(), callable(Call::Host, "light")),
                    ("sum".into(), callable(Call::Public, "sum")),
                ]),
                protocol: Some(DriverProtocol {
                    provider: "lanterns".into(),
                    version: 1,
                    references: BTreeMap::from([("enlist".into(), vec!["enlist".into()])]),
                }),
            },
            producer: path("configure"),
            references: BTreeMap::from([("enlist".into(), path("enlist"))]),
            phases: BTreeSet::from(["light".into()]),
            headers: BTreeMap::from([
                (
                    path("begin"),
                    header(
                        vec![
                            param("dir", DIR, plain),
                            param("ticks", CLOCK, plain),
                            param("lamp", LAMP, plain),
                            param("config", 60, ParamMode::Take),
                        ],
                        62,
                    ),
                ),
                (
                    path("light"),
                    header(
                        vec![param("dir", DIR, plain), param("lamp", LAMP, plain)],
                        62,
                    ),
                ),
                (
                    path("configure"),
                    header(vec![param("token", SECRET, plain)], 60),
                ),
            ]),
            fixture: inventory(21),
        }
    }

    fn link<'a>(&'a self, launch: Option<&'a DefPath>) -> DriverLink<'a> {
        DriverLink {
            content: &self.content,
            producer: Some(&self.producer),
            launch,
            references: &self.references,
            phases: &self.phases,
            headers: &self.headers,
            unit: &UNIT,
            provider_root: Some(super::host_laws::PROVIDER_ROOT),
            imports: &self.fixture.imports,
        }
    }
}

impl Resolved {
    fn program(&self) -> DriverProgram {
        let paths = |call| {
            (self.content.callables.iter())
                .filter(|(_, callable)| callable.call == call)
                .map(|(key, callable)| (key.clone(), callable.path.clone()))
                .collect()
        };
        DriverProgram {
            label: "lanterns".into(),
            entry: DriverProgramEntry::Hosted {
                key: "begin".into(),
                produce: Some(vec![self.producer.clone()]),
            },
            host: paths(Call::Host),
            public: paths(Call::Public),
            references: (self.references.iter())
                .map(|(key, path)| (key.clone(), vec![path.clone()]))
                .collect(),
            provider_root: Some(super::host_laws::PROVIDER_ROOT),
        }
    }
}

static UNIT: std::sync::LazyLock<hirsel_core_layout::driver_abi::inventory::ClosedType> =
    std::sync::LazyLock::new(|| ty(62));

/// Check the driver with the client `n` and link its release.
fn compile(resolved: &Resolved, n: u64) -> (LinkedDriver, std::sync::Arc<CheckProduct>) {
    let dir = tempfile::tempdir().unwrap();
    let mut inputs =
        hirsel_driver_fixtures::native_source_inputs(&format!("{DRIVER}{}", client(n)), dir.path());
    inputs.packages[0].namespace = Some(PackageNamespace {
        driver: Some(resolved.program()),
        ..PackageNamespace::default()
    });
    let request = CheckRequest {
        manifest: None,
        inputs,
        store: dir.path().join("store"),
        library: LibraryInput::Sources,
        entry: None,
    };
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check_pack_exports(
            request,
            &resolved.link(None).selections(),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:#?}", product.diagnostics);
    let mut options = NativeOptions::development(
        hirsel_compiler_id::IDENTITY,
        hirsel_code::TARGET.triple().to_owned(),
        PathBuf::new(),
        Link::Driver(PathBuf::new()),
        PathBuf::new(),
        dir.path().join("cas"),
    );
    options.output_kind = OutputKind::Module;
    let launch = (product.driver_launch.as_ref()).and_then(|checked| checked.launch.as_ref());
    let linked = product
        .link_driver(&resolved.link(launch), &options, &mut Meter::new(false))
        .unwrap();
    (linked, product)
}

/// The release as delivered: its inventory bytes, the linked module under its
/// digest, and the roots `begin` and `light` it serves.
fn delivered(linked: &LinkedDriver) -> Delivered {
    let roots = ["begin", "light"];
    let inventory = &linked.inventory;
    Delivered {
        bytes: inventory.encode().unwrap(),
        host: host(),
        module: linked.module.clone(),
        digest: hirsel_mod::digest(&linked.module),
        served: ServedRoots {
            roots: roots.iter().map(|r| (*r).to_owned()).collect(),
            projections: (inventory.projections.iter())
                .filter(|p| roots.contains(&p.root.as_str()))
                .cloned()
                .collect(),
            imports: inventory.imports.clone(),
        },
    }
}

/// The text offset of the module entry whose descriptor carries the PROG-9
/// identity the check gives `name`.
fn text_of(module: &[u8], product: &CheckProduct, name: &str) -> u64 {
    let identity = product.pack_exports
        [&hirsel_core_ids::module_build::ExportSelection::plain(path(name))]
        .code_identity
        .clone()
        .unwrap();
    let module = Module::parse(module).unwrap();
    let mut texts = module.entry_records().filter(|entry| {
        module
            .descriptor(entry)
            .unwrap()
            .map(|d| d.identity.to_vec())
            == Some(identity.clone())
    });
    let entry = texts.next().unwrap();
    assert!(texts.next().is_none(), "{name} is linked once");
    u64::from(entry.text)
}

#[test]
fn two_clients_compile_into_their_own_modules_and_launch_with_public_closed() {
    let resolved = Resolved::new();
    let ((alpha, alpha_check), (beta, beta_check)) = std::thread::scope(|s| {
        let alpha = s.spawn(|| compile(&resolved, 21));
        let beta = s.spawn(|| compile(&resolved, 22));
        (alpha.join().unwrap(), beta.join().unwrap())
    });

    // One driver, two clients: two modules and two releases.
    assert_ne!(
        hirsel_mod::digest(&alpha.module),
        hirsel_mod::digest(&beta.module)
    );
    let releases = [&alpha, &beta].map(|l| release_of(&l.inventory, EVIDENCE).unwrap());
    assert_ne!(releases[0], releases[1]);
    for linked in [&alpha, &beta] {
        // Every function the release names is a bindable entry carrying a
        // revision.
        let module = Module::parse(&linked.module).unwrap();
        assert_eq!(module.entry_records().count(), 7);
        for entry in module.entry_records() {
            assert!(entry.role.bindable(), "{:?}", entry.role);
            assert!(
                module
                    .descriptor(&entry)
                    .unwrap()
                    .unwrap()
                    .revision
                    .is_some()
            );
        }
    }

    let boundary = DriverBoundary::default();
    let clients = [
        (&alpha, &alpha_check, Approval(releases[0]), 1),
        (&beta, &beta_check, Approval(releases[1]), 2),
    ];
    let launches = std::thread::scope(|s| {
        let runs = clients.map(|(linked, check, approval, execution)| {
            let boundary = &boundary;
            s.spawn(move || {
                let d = delivered(linked);
                let mut guest = Guest::default();
                let launched = boundary
                    .launch(
                        start(execution, &d, EVIDENCE, approval, Invocation::Host("begin")),
                        &LaunchCell::default(),
                        Pins::new(|| {}),
                        &mut guest,
                    )
                    .unwrap();
                let thunk = text_of(&d.module, check, "begin$launch");
                (launched.outcome, guest.calls, guest.target, thunk)
            })
        });
        runs.map(|run| run.join().unwrap())
    });
    for (outcome, calls, target, thunk) in launches {
        assert_eq!(outcome, LaunchOutcome::Finished(Ok(())));
        assert_eq!(
            calls,
            [
                "input dir",
                "input ticks",
                "input lamp",
                "input token",
                "run"
            ]
        );
        assert_eq!(target, Some(("begin".to_owned(), thunk)));
    }

    for (linked, _, approval, _) in clients {
        let d = delivered(linked);
        let mut guest = Guest::default();
        boundary
            .launch(
                start(2, &d, EVIDENCE, approval, Invocation::Host("light")),
                &LaunchCell::default(),
                Pins::new(|| {}),
                &mut guest,
            )
            .unwrap();
        assert_eq!(guest.calls, ["input dir", "input lamp", "run"]);

        let refusals = [
            // A Host entry is never a public callable.
            (
                Invocation::Public("begin"),
                LaunchRefusal::Select(SelectError::NotPublic("begin".into())),
            ),
            (
                Invocation::Public("inspect"),
                LaunchRefusal::Select(SelectError::NotPublic("inspect".into())),
            ),
            // A protocol reference is not callable by any route.
            (
                Invocation::Public("enlist"),
                LaunchRefusal::Select(SelectError::Unknown("enlist".into())),
            ),
            (
                Invocation::Host("enlist"),
                LaunchRefusal::Select(SelectError::Unknown("enlist".into())),
            ),
            // Nor is the client producer, outside the primary's launch thunk.
            (
                Invocation::Public("configure"),
                LaunchRefusal::Select(SelectError::Unknown("configure".into())),
            ),
            (Invocation::Public("sum"), LaunchRefusal::PublicClosed),
            (
                Invocation::Host("sum"),
                LaunchRefusal::Select(SelectError::NotHost("sum".into())),
            ),
            (
                Invocation::Process,
                LaunchRefusal::Select(SelectError::HostOnly),
            ),
        ];
        for (invocation, expected) in refusals {
            let mut guest = Guest::default();
            let refused = boundary
                .launch(
                    start(3, &d, EVIDENCE, approval, invocation),
                    &LaunchCell::default(),
                    Pins::new(|| {}),
                    &mut guest,
                )
                .unwrap_err();
            assert_eq!(refused, expected, "{invocation:?}");
            assert!(guest.calls.is_empty(), "{invocation:?}");
        }
    }

    // One client's release over the other client's module: the identities
    // match, but the client's code was linked at another revision.
    let mut swapped = delivered(&alpha);
    swapped.module = beta.module.clone();
    swapped.digest = hirsel_mod::digest(&beta.module);
    let mut guest = Guest::default();
    let refused = boundary
        .launch(
            start(
                4,
                &swapped,
                EVIDENCE,
                clients[0].2,
                Invocation::Host("begin"),
            ),
            &LaunchCell::default(),
            Pins::new(|| {}),
            &mut guest,
        )
        .unwrap_err();
    let client_identities: Vec<_> = ["configure", "enlist"]
        .map(|name| {
            alpha_check.pack_exports
                [&hirsel_core_ids::module_build::ExportSelection::plain(path(name))]
                .code_identity
                .clone()
                .unwrap()
        })
        .into();
    assert!(
        matches!(
            &refused,
            LaunchRefusal::Release(ReleaseRefusal::Admit(AdmitError::Revision(identity)))
                if client_identities.contains(identity)
        ),
        "{refused:?}"
    );
    assert!(guest.calls.is_empty());
}

/// The link gives every Host export a projection digest of its own, so a
/// release served with its projections launches, and one served without a
/// root's projection, or with another digest for it, is refused.
#[test]
fn a_linked_release_carries_each_host_root_projection_admission_compares() {
    let resolved = Resolved::new();
    let (linked, _) = compile(&resolved, 21);
    let roots: Vec<_> = (linked.inventory.projections.iter())
        .map(|p| p.root.as_str())
        .collect();
    assert_eq!(roots, ["begin", "inspect", "light"]);
    let approval = Approval(release_of(&linked.inventory, EVIDENCE).unwrap());
    let launch = |d: &Delivered| {
        DriverBoundary::default().launch(
            start(1, d, EVIDENCE, approval, Invocation::Host("light")),
            &LaunchCell::default(),
            Pins::new(|| {}),
            &mut Guest::default(),
        )
    };
    assert!(launch(&delivered(&linked)).is_ok());

    let mut missing = delivered(&linked);
    missing.served.projections.retain(|p| p.root != "begin");
    let mut other = delivered(&linked);
    other.served.projections[0].digest[0] ^= 1;
    for d in [missing, other] {
        let refused = launch(&d).unwrap_err();
        assert!(
            matches!(
                &refused,
                LaunchRefusal::Release(ReleaseRefusal::Admit(AdmitError::Projection(root)))
                    if root == "begin"
            ),
            "{refused:?}"
        );
    }
}

#[test]
fn minimal_caller_binds_an_admitted_primary_with_private_stop_and_diagnostics() {
    super::pooled_laws::in_child(
        "driver_release::compiled_laws::minimal_caller_binds_an_admitted_primary_with_private_stop_and_diagnostics",
        minimal_caller,
    );
}

fn minimal_caller(pool: &hirsel_rt_kernel::units::HostPool) {
    use super::pooled::{Grants, PoolGuest};
    use hirsel_config_schema::pkg_v1::Grant;
    use hirsel_core_driver::app::class_grants;
    use hirsel_core_driver::driver_inventory::{ExecutionInput, caller_plan};
    use hirsel_core_ids::launch::{GrantKind, Metadata};
    use hirsel_core_layout::driver_abi::inventory::ClosedType;
    use hirsel_pkg::package_dir::grants::decode;
    use hirsel_rt_host::entry::{ExecutionScope, grants::DriverExecution};
    use hirsel_rt_kernel::run_stop::Execution;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let resolved = Resolved::new();
    let source = DRIVER.replace(
        "lamp: Random, take config",
        "lamp: Random, tasks: Tasks, stop: Process, errors: Stderr, take config",
    ) + &client(21).replace("token: Stdout", "");
    let mut inputs = hirsel_driver_fixtures::native_source_inputs(&source, dir.path());
    inputs.packages[0].namespace = Some(PackageNamespace {
        driver: Some(resolved.program()),
        ..PackageNamespace::default()
    });
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check_pack_exports(
            CheckRequest {
                manifest: None,
                inputs,
                store: dir.path().join("store"),
                library: LibraryInput::Sources,
                entry: None,
            },
            &resolved.link(None).selections(),
            &mut Meter::new(false),
        )
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let mut options = NativeOptions::module(
        hirsel_compiler_id::IDENTITY,
        hirsel_code::TARGET.triple().to_owned(),
        dir.path().join("cas"),
    );
    let mask = GrantKind::Clock.bit() | GrantKind::Random.bit() | GrantKind::Tasks.bit();
    let request = [
        Grant::Dir(".".into()),
        Grant::Clock,
        Grant::Random,
        Grant::Tasks,
    ];
    let ceiling = decode(class_grants(&request).cloned()).unwrap();
    assert_eq!(ceiling.mask(), mask);
    assert!(ceiling.directories.is_empty());
    options.apply_grants(&decode(request).unwrap());
    options.root_limit = 2 << 20;
    let link = product
        .driver_launch
        .as_ref()
        .unwrap()
        .link(&resolved.content, &[]);
    let linked = product
        .link_driver(&link, &options, &mut Meter::new(false))
        .unwrap();
    let launch = linked.inventory.launch.as_ref().unwrap();
    let plan = caller_plan("begin", launch, &options).unwrap();
    assert_eq!(plan.grant_mask(), mask);
    assert_eq!(plan.directories().collect::<Vec<_>>(), ["."]);
    assert_eq!(
        plan.parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["dir", "ticks", "lamp", "tasks"]
    );

    let mut d = delivered(&linked);
    let image = super::image_inventory(&d.module, d.digest, d.served.clone(), 1).unwrap();
    let release = release_of(&linked.inventory, EVIDENCE).unwrap();
    let mut types = HostTypes {
        core: ["Dir", "Clock", "Random", "Tasks", "Process", "Stderr"]
            .map(|name| ClosedType(format!("core@1/core/{name}").into_bytes()))
            .into(),
    };
    let admit = |types: &HostTypes| {
        super::admit_release(
            &d.bytes,
            EVIDENCE,
            release,
            super::host_laws::provider(),
            types,
            &image,
        )
    };
    let admitted = admit(&types).unwrap();
    d.host = types.clone();
    let scope = |stderr| ExecutionScope {
        workdir: std::fs::File::open(dir.path()).unwrap().into(),
        assets: None,
        args: vec![],
        launch: Metadata::source("test", 1, false),
        stdout: None,
        stderr,
        serving: None,
    };
    let (writer, _reader) = UnixStream::pair().unwrap();
    let execution =
        DriverExecution::open(&admitted, "begin", &plan, scope(Some(writer.into()))).unwrap();
    assert_eq!(execution.config().grants_len, 4);
    assert_ne!(
        execution.word(ExecutionInput::Stop).unwrap(),
        execution.word(ExecutionInput::Diagnostics).unwrap()
    );
    assert!(execution.stop_request().is_some());
    let cell = Arc::new(LaunchCell::default());
    let offset = admitted.select("begin").unwrap().address as usize;
    let (mut guest, _) = PoolGuest::new(
        pool,
        Arc::new(Execution::contained()),
        Grants::Driver(execution),
        observe_primary as *const () as usize - offset,
        launch.roots.clone(),
        0,
        cell.clone(),
        || panic!("stop must be scoped"),
    );
    let started = DriverBoundary::default()
        .launch(
            start(
                1,
                &d,
                EVIDENCE,
                Approval(release),
                Invocation::Host("begin"),
            ),
            &cell,
            Pins::new(|| {}),
            &mut guest,
        )
        .unwrap();
    assert_eq!(started.outcome, LaunchOutcome::Finished(Ok(())));
    assert!(
        matches!(DriverExecution::open(&admitted, "begin", &plan, scope(None)),
        Err(hirsel_rt_host::entry::ExecutionRefusal::Startup(error)) if error.kind() == std::io::ErrorKind::PermissionDenied)
    );
    types.core.pop();
    assert_eq!(
        admit(&types).unwrap_err(),
        ReleaseRefusal::Admit(AdmitError::InputOrigin("errors".into()))
    );
    options.grant_mask &= !GrantKind::Clock.bit();
    assert!(
        matches!(caller_plan("begin", launch, &options), Err(hirsel_core_driver::NativeStop::Entry(why)) if why == "not granted: `ticks`")
    );
    options.grant_mask = mask | GrantKind::Process.bit();
    assert!(
        matches!(caller_plan("begin", launch, &options), Err(hirsel_core_driver::NativeStop::Entry(why)) if why == "--grant Process has no matching parameter of begin")
    );
}

/// Observe the six arguments at the PACK-15 call boundary. The pool pins the
/// configuration and the zeroed result place for the duration of this call.
unsafe extern "C" fn observe_primary(
    context: *mut hirsel_rt_kernel::Context,
    _: *mut u8,
    dir: u64,
    ticks: u64,
    rng: u64,
    tasks: u64,
    stop: u64,
    errors: u64,
) -> u8 {
    use hirsel_core_ids::launch::GrantKind::*;
    // SAFETY: the pool owns this execution's configuration through retirement.
    let config = unsafe { &*(*context).run };
    let capabilities =
        unsafe { std::slice::from_raw_parts(config.capabilities, config.capabilities_len) };
    let caller = unsafe { std::slice::from_raw_parts(config.grants, config.grants_len) };
    if caller != [dir, ticks, rng, tasks] {
        return 81;
    }
    for (word, kind) in [
        (dir, Dir),
        (ticks, Clock),
        (rng, Random),
        (tasks, Tasks),
        (stop, Process),
        (errors, Stderr),
    ] {
        let Some(grant) = capabilities.get(word.wrapping_sub(1) as usize) else {
            return 82;
        };
        if !grant.is(kind)
            || grant.provider.is_null()
            || (kind == Process) == (grant.provider == config.provider)
        {
            return 83;
        }
    }
    0
}
