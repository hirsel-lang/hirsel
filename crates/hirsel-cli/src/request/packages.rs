#[path = "minimums.rs"]
mod minimums;
use super::{Opt, Outcome, Remote, Request, launch, run_compiler_request};
use hirsel_cli_args::PrepareClosureOption;
use hirsel_core_layout::OutputKind;
use hirsel_meter::Stage;
use hirsel_pkg::package_content::{ARCHIVE_LIMIT, PACKAGE_LIMIT, PackageArchive};
use hirsel_pkg::package_dir::PackageDir;
use hirsel_pkg::package_lock::Mode;
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_lock::{Lock, PackOutput};
use hirsel_pkg_registry::package_resolve::Resolution;
use hirsel_pkg_registry::package_sources::PackageSources;
pub(super) use minimums::Minimums;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub(super) fn explicit_image(
    compiler: hirsel_core_ids::CompilerIdentity,
    path: &Path,
) -> std::io::Result<Arc<hirsel_core_driver::CoreImage>> {
    hirsel_core_driver::CoreImage::open(compiler, path)?
        .ok_or_else(|| std::io::Error::other("core image cache miss; rebuild the image"))
}

pub(super) fn manifest_request(
    manifest: &Path,
    store: PathBuf,
) -> std::io::Result<hirsel_core_driver::CheckRequest> {
    let dir = manifest
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(hirsel_core_driver::CheckRequest {
        inputs: serde_json::from_slice(&super::dispatch::watch::read_input(manifest)?)?,
        manifest: Some(dir.to_owned()),
        store,
        library: hirsel_core_driver::LibraryInput::Sources,
        entry: None,
    })
}

pub(super) fn select_sdk_entry(
    selected: Option<hirsel_core_ids::DefPath>,
    entry: &mut Option<hirsel_core_ids::DefPath>,
    prepared: Option<&mut Result<super::NativeOptions, Box<dyn std::error::Error>>>,
) {
    if selected.is_some() {
        *entry = selected;
        if let Some(Ok(options)) = prepared {
            options.apply_grants(&hirsel_pkg::package_dir::Grants::clock_only());
        }
    }
}

pub(super) fn foreign_prefix(
    resolution: &Resolution,
    path: &hirsel_core_ids::DefPath,
) -> std::io::Result<hirsel_core_driver::foreign_header::Manifested> {
    hirsel_core_driver::foreign_header::symbol_prefix(
        resolution
            .workspace
            .members
            .values()
            .map(|member| &member.content)
            .chain(
                resolution
                    .libraries
                    .values()
                    .map(|library| &library.content),
            ),
        path,
    )
}

pub(super) fn archive_path(
    path: Option<&Path>,
    inspecting: bool,
) -> std::io::Result<Option<&Path>> {
    use hirsel_pkg::publication_closure::MAGIC;
    use std::io::{ErrorKind, Read};
    use std::os::unix::fs::OpenOptionsExt;

    let Some(path) = path.filter(|_| inspecting) else {
        return Ok(None);
    };
    let named_archive = path.extension().is_some_and(|ext| ext == "hpkg");
    match path.metadata() {
        Ok(metadata) if !metadata.is_file() => return Ok(None),
        Ok(_) if named_archive => return Ok(Some(path)),
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(named_archive.then_some(path));
        }
        Err(error) => return Err(error),
    }
    let mut magic = [0; MAGIC.len()];
    let mut input = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    if !input.metadata()?.is_file() {
        return Ok(None);
    }
    match input.read_exact(&mut magic) {
        Ok(()) => Ok((&magic == MAGIC).then_some(path)),
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn input_paths<'a>(
    path: Option<&'a Path>,
    command: &str,
    inspecting: bool,
) -> std::io::Result<(Option<&'a Path>, Option<&'a str>)> {
    let archive = archive_path(path, inspecting || command == "check")?;
    let dependency = path
        .filter(|_| inspecting)
        .and_then(Path::to_str)
        .filter(|name| {
            hirsel_pkg::package_manifest::name::alias(name) && !Path::new(name).exists()
        });
    Ok((archive, dependency))
}

pub(super) fn app_directory(
    dir: Option<&Path>,
    archive: Option<&Path>,
    vector: Option<&Path>,
    dependency: Option<&str>,
    default_directory: bool,
) -> Option<PathBuf> {
    if let Some(archive) = archive {
        archive
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .map(Path::to_owned)
    } else if let Some(vector) = vector {
        vector.parent().map(Path::to_owned)
    } else if dependency.is_some() {
        Some(PathBuf::from("."))
    } else {
        dir.map(Path::to_owned)
    }
    .or_else(|| default_directory.then(|| PathBuf::from(".")))
}

pub(super) fn prepare_closure(
    request: Request<PrepareClosureOption>,
) -> Result<(), Box<dyn std::error::Error>> {
    let archive = request
        .positional
        .as_deref()
        .ok_or("prepare-closure requires an archive path")?;
    let mut output = None;
    let mut bytes = None;
    let mut packages = None;
    let limit = |value: &str, flag: &str, maximum: usize| {
        value
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=maximum).contains(n))
            .ok_or_else(|| format!("prepare-closure: {flag} must be in 1..={maximum}"))
    };
    for option in request.options {
        match option {
            PrepareClosureOption::Output(path) => output = Some(path),
            PrepareClosureOption::MaxBytes(value) => {
                bytes = Some(limit(&value, "--max-bytes", ARCHIVE_LIMIT)?);
            }
            PrepareClosureOption::ClosureMaxPackages(value) => {
                packages = Some(limit(&value, "--max-packages", PACKAGE_LIMIT)?);
            }
        }
    }
    let output = output.ok_or("prepare-closure requires --output FILE")?;
    let bytes = bytes.ok_or("prepare-closure requires --max-bytes N")?;
    let packages = packages.ok_or("prepare-closure requires --max-packages N")?;
    PackageArchive::prepare_closure(Path::new(archive), Path::new(&output), bytes, packages)?;
    Ok(())
}

pub(super) enum PackageInput {
    Discover(Mode, Result<PackageSources, &'static str>),
    Captured(PackageDir),
    RemoteTest {
        mode: Mode,
        store: PackageSources,
        workspace: Option<Box<Workspace>>,
        test: super::remote_test::TargetRequest,
    },
}

pub(super) fn toolchain_subject(
    dir: Option<PathBuf>,
    command: &str,
    input: PackageInput,
) -> Result<(Option<PathBuf>, PackageInput), Box<dyn std::error::Error>> {
    let name = dir
        .as_deref()
        .filter(|path| command == "build" && !path.exists())
        .and_then(Path::to_str);
    let Some(app) = name
        .map(|name| {
            PackageDir::toolchain_program(
                name,
                hirsel_core_driver::installation::installed_packages,
            )
        })
        .transpose()?
        .flatten()
    else {
        return Ok((dir, input));
    };
    if let PackageInput::Discover(mode, _) = &input {
        mode.require_workspace("a toolchain package")?;
    }
    Ok((Some(PathBuf::from(".")), PackageInput::Captured(app)))
}

pub(super) fn inspect_archive(
    archive: &PackageArchive,
) -> Result<PackageDir, Box<dyn std::error::Error>> {
    use hirsel_core_driver::installation::installed_packages;
    use hirsel_pkg::{installed::InstalledPackages, package_content::toolchain_major};

    let mut app = PackageDir::from_archive(archive, installed_packages)?;
    let head = &archive.entries[&archive.head].content.id;
    // A name alone cannot authorize toolchain-only intrinsics such as Runner's bound_adapter.
    if toolchain_major(&head.name) == Some(head.major)
        && let Ok(content) = InstalledPackages::read(head, installed_packages)
    {
        let (installed, _) = content.inventory()?.encode()?;
        app.package.toolchain = installed == archive.head;
    }
    Ok(app)
}

pub(super) fn options(
    invocation: &mut Request<Opt>,
    command: &str,
) -> (Mode, Option<PathBuf>, Option<PathBuf>) {
    let (mut locked, mut offline, mut frozen) = (false, false, false);
    let mut package_store = None;
    let mut package_out = None;
    for option in invocation.options.extract_if(.., |option| {
        matches!(
            option,
            Opt::Locked | Opt::Offline | Opt::Frozen | Opt::PackageStore(_)
        ) || (command == "pack" && matches!(option, Opt::Output(_)))
    }) {
        match option {
            Opt::Locked => locked = true,
            Opt::Offline => offline = true,
            Opt::Frozen => frozen = true,
            Opt::PackageStore(value) => package_store = Some(PathBuf::from(value)),
            Opt::Output(value) => package_out = Some(PathBuf::from(value)),
            _ => {}
        }
    }
    (
        Mode::of_flags(locked, offline, frozen),
        package_store,
        package_out,
    )
}

pub(super) fn run(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: Request<Opt>,
    store: PackageSources,
    mode: Mode,
    output: Option<PathBuf>,
    remote: Option<Arc<Remote>>,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let dir = Path::new(invocation.positional.as_deref().unwrap_or("."));
    let offline = mode.offline;
    let libraries = invocation.options.iter().find_map(|option| match option {
        Opt::Libraries(root) => Some(Path::new(root)),
        _ => None,
    });
    if invocation.command.name == "pack" {
        let output = output.ok_or("pack requires --output FILE")?;
        let workspace = Workspace::discover_pack(dir)?
            .ok_or_else(|| format!("{} has no workspace manifest", dir.display()))?
            .with_library_root(libraries);
        let selected = workspace.selected()?.clone();
        let example = invocation.options.iter().find_map(|option| match option {
            Opt::ClosedExample(example) => Some(Path::new(example)),
            _ => None,
        });
        // A driver checks only with its author's closed example bound to its Open alias
        // (DRV-2), in a resolution of its own that the archive, lock and output never see.
        let example = match (
            workspace.members[&selected].package.open_alias.is_some(),
            example,
        ) {
            (true, None) => {
                return Err(format!(
                    "pack: {selected} is a driver; pass --closed-example DIR, its author's closed example client"
                )
                .into());
            }
            (_, Some(example)) => {
                let mut checked = Workspace::discover_pack(dir)?
                    .ok_or_else(|| format!("{} has no workspace manifest", dir.display()))?
                    .with_library_root(libraries);
                let id = checked.add_closed_example(example, &selected)?;
                let resolved = Resolution::resolve(checked, store.clone(), offline)?;
                Some((resolved, id, example))
            }
            (false, None) => None,
        };
        let mut resolution = Resolution::resolve_pack(workspace, store, offline, &selected)?;
        let lock = Lock::compare(&resolution, mode)?;
        let check = hirsel_cli_args::COMMANDS
            .iter()
            .find(|spec| spec.name == "check")
            .unwrap();
        for member in resolution.pack_checks(&selected) {
            let manifest = &resolution.workspace.members[member].manifest_path;
            let (resolved, checked_id, directory) = match &example {
                Some((resolved, id, example)) if member == &selected => (resolved, id, *example),
                _ => (&resolution, member, manifest.parent().unwrap()),
            };
            let checked = (|| {
                let app = resolved.package_dir(
                    checked_id,
                    false,
                    hirsel_core_driver::installation::installed_packages,
                )?;
                let invocation = Request {
                    command: check,
                    options: (invocation.options.iter())
                        .filter(|option| !matches!(option, Opt::ClosedExample(_)))
                        .cloned()
                        .collect(),
                    positional: Some(directory.to_str().unwrap().to_owned()),
                    arguments: Vec::new(),
                    typed: Vec::new(),
                };
                run_compiler_request(
                    compiler,
                    invocation,
                    check.name,
                    OutputKind::Executable,
                    false,
                    None,
                    None,
                    PackageInput::Captured(app),
                    remote.clone(),
                    Default::default(),
                    None,
                    None,
                    None,
                )
            })();
            match checked {
                Ok(Outcome::Exit(0)) => (),
                other => {
                    if let Err(error) = other {
                        launch::report_request_error(error.as_ref());
                    }
                    return Err(format!(
                        "pack: {} does not check; nothing was written",
                        manifest.display()
                    )
                    .into());
                }
            }
        }
        let (bytes, archive) = resolution.make_archive(&selected)?;
        let output = PackOutput::stage(&resolution, &archive, &lock, &output)?;
        lock.commit(&resolution.workspace)?;
        resolution.store.cache.install(&archive)?;
        output.write(&bytes)?;
        let head = &archive.entries[&archive.head].content;
        println!("{} {} {}", head.id, head.version, archive.head);
        for (root, library) in &archive.entries {
            if *root != archive.head {
                println!("{} {} {root}", library.content.id, library.content.version);
            }
        }
    } else {
        let workspace = Workspace::discover_for(dir, false)?
            .ok_or_else(|| format!("{} has no workspace manifest", dir.display()))?
            .with_library_root(libraries);
        let resolution = Resolution::resolve(workspace, store, offline)?;
        Lock::compare(&resolution, mode)?.commit(&resolution.workspace)?;
        if invocation.command.name == "fetch" {
            resolution.fetch_workspace_dependencies(offline)?;
        }
    }
    launch::conclude_with_remote(Outcome::Exit(0), remote.as_deref())
}

pub(super) fn answer_check(
    product: &hirsel_core_driver::CheckProduct,
    sources: &hirsel_core_driver::SourceFiles,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    if product.accepted() {
        return Ok(Outcome::Exit(0));
    }
    super::output::render_check_diagnostics(product, sources)?;
    Ok(Outcome::Exit(2))
}

pub(super) struct PackageStages {
    stages: Vec<Stage>,
    rules_before: Option<u64>,
}

impl PackageStages {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            stages: Vec::new(),
            rules_before: enabled.then(hirsel_core_eval::validate::interpreted_rules),
        }
    }

    pub(super) fn resolve(
        &mut self,
        workspace: Workspace,
        store: PackageSources,
        offline: bool,
        include_tests: bool,
    ) -> Result<Resolution, Box<dyn std::error::Error>> {
        self.measure("resolution", || {
            if include_tests {
                Resolution::resolve_tests(workspace, store, offline)
            } else {
                Resolution::resolve(workspace, store, offline)
            }
        })
    }

    pub(super) fn lock(
        &mut self,
        resolution: &Resolution,
        mode: Mode,
        defer: bool,
    ) -> Result<Option<Lock>, Box<dyn std::error::Error>> {
        self.measure("lock", || {
            let lock = Lock::compare(resolution, mode)?;
            if defer {
                return Ok(Some(lock));
            }
            lock.commit(&resolution.workspace)?;
            Ok(None)
        })
    }

    pub(super) fn measure<T>(&mut self, name: &'static str, work: impl FnOnce() -> T) -> T {
        if self.rules_before.is_none() {
            return work();
        }
        let start = Instant::now();
        let value = work();
        self.stages.push(Stage {
            name,
            nanoseconds: start.elapsed().as_nanos(),
            instructions: None,
        });
        value
    }

    pub(super) fn finish(self, result: &mut hirsel_meter::Measurements) {
        result.package_layer = self.stages;
        result.package_interpreted_rules = self
            .rules_before
            .map(|before| hirsel_core_eval::validate::interpreted_rules() - before);
    }
}

pub(super) fn discover(
    directory: &std::path::Path,
    vector: Option<&std::path::Path>,
    dev: Option<&mut hirsel_core_driver::dev_build::Build<'_>>,
) -> Result<Option<hirsel_pkg::package_workspace::Workspace>, Box<dyn std::error::Error>> {
    use hirsel_pkg::package_workspace::Workspace;
    match (vector, dev) {
        (Some(vector), _) => Workspace::discover_vector(directory, vector),
        (_, Some(build)) => build.discover_workspace(directory),
        _ if let Some(root) = std::env::var_os(crate::launcher::admit::PUBLISH_SOURCE_ROOT) => {
            Workspace::discover_in_tree(directory, Path::new(&root)).map(Some)
        }
        _ => Workspace::discover(directory),
    }
}

pub(super) fn selected(
    workspace: &Workspace,
    dependency: Option<&str>,
) -> Result<hirsel_pkg::package_content::Id, Box<dyn std::error::Error>> {
    let member = workspace.selected()?;
    let selected = match dependency {
        Some(name) => workspace.members[member]
            .aliases
            .get(name)
            .ok_or_else(|| format!("{member} has no dependency named {name}"))?,
        None => member,
    };
    Ok(selected.clone())
}

pub(super) fn image_remote<'a>(command: &str, remote: Option<&'a Remote>) -> Option<&'a Remote> {
    remote.filter(|_| matches!(command, "build" | "run" | "test"))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn images(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: &mut hirsel_core_driver::CheckRequest,
    explicit: Option<Arc<hirsel_core_driver::CoreImage>>,
    explicit_path: Option<&Path>,
    installed_std: Option<Arc<hirsel_core_driver::CoreImage>>,
    owner: Option<&hirsel_core_ids::PackageId>,
    allow_package_images: bool,
    product: &Path,
    libraries: hirsel_core_driver::product::ProductLibraries,
    remote: Option<&Remote>,
    installed: Option<&hirsel_core_driver::installation::Installed>,
    meter: &mut hirsel_core_driver::Meter,
) -> Result<(), Box<dyn std::error::Error>> {
    let _images = hirsel_meter::law_report::span("images");
    if let Some(image) = explicit {
        if owner.is_some() {
            if !request.use_image(image)? {
                return Err(format!(
                    "--image {} does not hold exactly this request's packages",
                    explicit_path.unwrap().display()
                )
                .into());
            }
        } else if !request.use_image(Arc::clone(&image))? {
            // An explicit `--inputs` manifest may already omit the packages the
            // `--image` supplies.
            request.library = hirsel_core_driver::LibraryInput::Image(image);
        }
        return Ok(());
    }
    if let Some(image) = installed_std {
        let matched = request.use_image(image)?;
        if !matched && owner.is_some() {
            return Err("installed std product does not match the bundled libraries".into());
        }
    }
    if !allow_package_images {
        return Ok(());
    }
    let imaged = |package: &hirsel_core_resolve::PackageManifest| {
        owner != Some(&package.package) && hirsel_core_driver::image::has_image(package)
    };
    if !request.inputs.packages.iter().any(imaged) {
        return Ok(());
    }
    let mut composed = hirsel_core_driver::Driver::prepare_package_product(
        compiler,
        request.clone(),
        product,
        meter,
        (false, libraries),
    )?;
    let shipped: Vec<PathBuf> = installed
        .map(|installed| installed.images())
        .into_iter()
        .collect();
    let stores = hirsel_core_driver::image::ImageStores {
        checked: &shipped,
        produced: &request.store.join("images"),
    };
    if hirsel_core_driver::image::use_package_images(
        compiler,
        &mut composed,
        owner,
        &stores,
        remote.map(|remote| remote as &dyn hirsel_core_driver::remote_access::ImageRemote),
        meter,
    )?
    .is_some()
    {
        *request = composed;
        meter.result.image_selection = Some("image used: package images".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use hirsel_driver_fixtures::package_entry;
    use hirsel_native_fixtures::PackageLaw;
    use hirsel_pkg::package_content::{EXTENDED_CONTENT_VERSION, PackageArchive};

    const DRIVER_MANIFEST: &str = r#"pkg_v1.Package(
    name: "acme.example/widget_driver",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "widget_driver")],
    dependencies: [("client", Open)],
    program: Some(Program(
        entry: Some(ExportsOnly),
        exports: Some([
            ("invoke", Export(role: Host, module: Some("widget_driver"), function: "invoke")),
        ]),
    )),
)
"#;

    const EXAMPLE_SENTINEL: &str = "widget_driver_example_sentinel_918273";

    fn example_manifest(path: &str) -> String {
        format!(
            r#"pkg_v1.Package(
    name: "acme.example/widget_driver_example",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "widget_driver_example")],
    dependencies: [],
    program: Some(Program(
        grants: Some([]),
        driver: Some(Path(
            package: "acme.example/widget_driver",
            major: 1,
            path: "{path}",
            authority: [],
        )),
    )),
)
"#
        )
    }

    #[test]
    fn pack_third_party_driver_with_path_closed_example_and_consume_from_store_offline() {
        let law = PackageLaw::new();
        law.write("driver/hirsel.hcfg", DRIVER_MANIFEST);
        law.write(
            "driver/main.hirsel",
            "pub fn invoke(n: u64) -> u64 {\n    client.compute(n) + 1u64\n}\n",
        );
        law.write(
            "driver/fixtures/example_client/hirsel.hcfg",
            &example_manifest("../.."),
        );
        law.write(
            "driver/fixtures/example_client/main.hirsel",
            format!("// {EXAMPLE_SENTINEL}\npub fn compute(n: u64) -> u64 {{\n    n * 2u64\n}}\n"),
        );

        // Packing a driver without --closed-example is refused.
        PackageLaw::refuse(
            law.run(&["pack", "driver", "--output", "missing.hpkg"]),
            "pack: acme.example/widget_driver@1 is a driver; pass --closed-example DIR, its author's closed example client",
        );
        assert!(!law.path("missing.hpkg").exists());
        assert!(!law.path("driver/hirsel.lock").exists());

        // If the driver body calls a missing symbol on `client`, packing refuses and writes nothing.
        law.write(
            "driver/main.hirsel",
            "pub fn invoke(n: u64) -> u64 {\n    client.missing_symbol(n) + 1u64\n}\n",
        );
        let (status, stdout, stderr) = law.run(&[
            "pack",
            "driver",
            "--closed-example",
            "driver/fixtures/example_client",
            "--output",
            "broken.hpkg",
        ]);
        assert_eq!(status, Some(2), "{stdout}\n{stderr}");
        assert!(stdout.is_empty(), "{stdout}");
        assert!(stderr.contains("missing_symbol"), "{stderr}");
        assert!(
            stderr.ends_with(
                "hirsel: pack: driver/hirsel.hcfg does not check; nothing was written\n"
            ),
            "{stderr}"
        );
        assert!(!law.path("broken.hpkg").exists());
        assert!(!law.path("driver/hirsel.lock").exists());

        // Restore valid driver body and pack with --closed-example using DriverTarget::Path.
        law.write(
            "driver/main.hirsel",
            "pub fn invoke(n: u64) -> u64 {\n    client.compute(n) + 1u64\n}\n",
        );
        let packed = PackageLaw::pass(law.run(&[
            "pack",
            "driver",
            "--closed-example",
            "driver/fixtures/example_client",
            "--output",
            "widget_driver.hpkg",
        ]));
        let line = packed.lines().next().expect("pack prints head line");
        assert!(
            line.starts_with("acme.example/widget_driver@1 1.0.0 sha256:"),
            "{packed}"
        );
        assert_eq!(packed.lines().count(), 1, "{packed}");
        let root = line.split_whitespace().last().unwrap().to_owned();

        // Stored canonical content uses v8 (0x08) encoding and leaks zero example bytes.
        let stored_bytes = std::fs::read(law.path(&package_entry("packages", &root))).unwrap();
        assert_eq!(stored_bytes[0], EXTENDED_CONTENT_VERSION as u8);
        assert!(
            !stored_bytes
                .windows(EXAMPLE_SENTINEL.len())
                .any(|w| w == EXAMPLE_SENTINEL.as_bytes()),
            "closed example leaked into stored content"
        );
        assert!(
            !stored_bytes
                .windows(b"widget_driver_example".len())
                .any(|w| w == b"widget_driver_example"),
            "closed example identity leaked into stored content"
        );

        // Archive holds only the driver, zero example bytes, and zero example lock rows.
        let archive_bytes = std::fs::read(law.path("widget_driver.hpkg")).unwrap();
        assert!(
            !archive_bytes
                .windows(EXAMPLE_SENTINEL.len())
                .any(|w| w == EXAMPLE_SENTINEL.as_bytes()),
            "closed example leaked into archive"
        );
        let archive = PackageArchive::open(&law.path("widget_driver.hpkg"), false).unwrap();
        assert_eq!(archive.entries.len(), 1);
        let head = &archive.entries[&archive.head].content;
        assert_eq!(head.id.to_string(), "acme.example/widget_driver@1");
        assert_eq!(head.extension.open_alias(), Some("client"));
        if law.path("driver/hirsel.lock").exists() {
            let lock = std::fs::read_to_string(law.path("driver/hirsel.lock")).unwrap();
            assert!(!lock.contains("widget_driver_example"), "{lock}");
        }

        // Remove source driver and archive so consumption strictly uses the package store offline.
        std::fs::remove_dir_all(law.path("driver")).unwrap();
        std::fs::remove_file(law.path("widget_driver.hpkg")).unwrap();

        law.write(
            "consumer/hirsel.hcfg",
            format!(
                r#"pkg_v1.Package(
    name: "local/widget_consumer",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "widget_consumer")],
    dependencies: [],
    program: Some(Program(
        grants: Some([]),
        driver: Some(Published(
            package: "acme.example/widget_driver",
            major: 1,
            root: "{root}",
            locator: Store,
            authority: [],
        )),
    )),
)
"#
            ),
        );
        law.write(
            "consumer/main.hirsel",
            "pub fn compute(n: u64) -> u64 {\n    n + 10u64\n}\n",
        );
        PackageLaw::pass(law.run(&["check", "consumer", "--offline"]));
        PackageLaw::pass(law.run(&["lock", "consumer", "--offline"]));
        // `inspect --driver` reads the stored driver's export, sources gone.
        let inspected =
            PackageLaw::pass(law.run(&["inspect", "consumer", "--driver", "--json", "--offline"]));
        let view = &serde_json::from_str::<serde_json::Value>(&inspected).unwrap()["result"];
        assert_eq!(view["status"], "checked", "{view}");
        assert_eq!(view["entry"]["kind"], "exports_only");
        let invoke = &view["exports"][0];
        assert_eq!(invoke["key"], "invoke");
        assert_eq!(
            invoke["function"]["signature"],
            "pub fn invoke(n: u64) -> u64"
        );

        // Removing the required client symbol causes offline check against the stored v8 driver to fail.
        law.write(
            "consumer/main.hirsel",
            "pub fn other(n: u64) -> u64 {\n    n + 10u64\n}\n",
        );
        let (status, stdout, stderr) = law.run(&["check", "consumer", "--offline"]);
        assert_eq!(status, Some(1), "{stdout}\n{stderr}");
        assert!(stderr.contains("compute"), "{stderr}");
    }

    #[test]
    fn pack_closed_example_refuses_non_driver_and_wrong_path() {
        let law = PackageLaw::new();

        // Non-driver package given --closed-example is refused.
        law.write(
            "plain/hirsel.hcfg",
            r#"pkg_v1.Package(
    name: "acme.example/plain_lib",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "plain_lib")],
    dependencies: [],
)
"#,
        );
        law.write("plain/main.hirsel", "pub fn answer() -> u64 { 42u64 }\n");
        law.write("example_plain/hirsel.hcfg", &example_manifest("../plain"));
        law.write(
            "example_plain/main.hirsel",
            "pub fn compute(n: u64) -> u64 { n }\n",
        );
        PackageLaw::refuse(
            law.run(&[
                "pack",
                "plain",
                "--closed-example",
                "example_plain",
                "--output",
                "plain.hpkg",
            ]),
            "--closed-example example_plain: acme.example/plain_lib@1 declares no Open dependency and is not a driver",
        );
        assert!(!law.path("plain.hpkg").exists());

        // Example whose Path(...) points to a different directory (even one with the same manifest) is refused.
        law.write("driver/hirsel.hcfg", DRIVER_MANIFEST);
        law.write(
            "driver/main.hirsel",
            "pub fn invoke(n: u64) -> u64 { client.compute(n) }\n",
        );
        law.write("other_driver/hirsel.hcfg", DRIVER_MANIFEST);
        law.write(
            "other_driver/main.hirsel",
            "pub fn invoke(n: u64) -> u64 { client.compute(n) }\n",
        );
        law.write(
            "example_wrong/hirsel.hcfg",
            &example_manifest("../other_driver"),
        );
        law.write(
            "example_wrong/main.hirsel",
            "pub fn compute(n: u64) -> u64 { n }\n",
        );
        PackageLaw::refuse(
            law.run(&[
                "pack",
                "driver",
                "--closed-example",
                "example_wrong",
                "--output",
                "wrong.hpkg",
            ]),
            "--closed-example example_wrong: acme.example/widget_driver_example@1: program.driver: ../other_driver does not point to acme.example/widget_driver@1",
        );
        assert!(!law.path("wrong.hpkg").exists());
    }
}
