use super::*;
use crate::definition_path;
use hirsel_config_schema::install_layout;
use hirsel_core_driver::compute::{ComputeKit, ComputeProfile};
use hirsel_core_driver::host::HOST_TARGET;
use hirsel_core_driver::prelude::*;
use hirsel_core_ids::DefPath;
use hirsel_core_layout::{BuildTarget, OutputKind, Target};
use hirsel_pkg::package_dir::{Grants, PackageDir};
use hirsel_pkg::package_lock::Mode;
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_lock::Lock;
use hirsel_pkg_registry::package_resolve::Resolution;
use hirsel_pkg_registry::package_sources::PackageSources;
use sha2::{Digest, Sha256};
use std::fs;

type Error = Box<dyn std::error::Error>;

pub(super) fn is_target(target: &str) -> bool {
    BuildTarget::from_cli(target) == Some(BuildTarget::Wasm32)
}

fn requested(options: &[Opt]) -> bool {
    options.iter().any(|opt| match opt {
        Opt::Target(target) => is_target(target),
        Opt::Emit(kind) => kind == "wasm",
        _ => false,
    })
}

/// The product a `build` or `sdk swift` request selects with `--product`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Product {
    Place,
    Compute,
}

impl std::str::FromStr for Product {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value {
            "place" => Ok(Self::Place),
            "compute" => Ok(Self::Compute),
            _ => Err(format!("--product expects place or compute, not {value}")),
        }
    }
}

/// Takes `--product` out of a build request and selects its product. Without
/// it, a wasm32 target or wasm output still selects Compute, the only product
/// either can be; anything else is the Place build.
pub(super) fn build_product(options: &mut Vec<Opt>) -> Result<Product, Error> {
    let written = options
        .extract_if(.., |opt| matches!(opt, Opt::Product(_)))
        .filter_map(|opt| match opt {
            Opt::Product(value) => Some(value),
            _ => None,
        })
        .last()
        .map(|value| value.parse::<Product>())
        .transpose()?;
    match (written, requested(options)) {
        (Some(Product::Place), true) => Err(
            "--product place builds native code; a wasm32 target or --emit wasm builds --product compute"
                .into(),
        ),
        (Some(product), _) => Ok(product),
        (None, true) => Ok(Product::Compute),
        (None, false) => Ok(Product::Place),
    }
}

/// Takes `--product` out of an `sdk swift` request. A Place SDK keeps its
/// options; `--state` names a Compute state and selects nothing on its own.
pub(super) fn swift_product(
    options: &mut Vec<hirsel_cli_args::SdkOption>,
) -> Result<Product, Error> {
    use hirsel_cli_args::SdkOption as S;
    let product = options
        .iter()
        .rev()
        .find_map(|opt| match opt {
            S::Product(value) => Some(value.parse::<Product>()),
            _ => None,
        })
        .transpose()?
        .unwrap_or(Product::Place);
    if product == Product::Place {
        options.retain(|opt| !matches!(opt, S::Product(_)));
        if options.iter().any(|opt| matches!(opt, S::ComputeState(_))) {
            return Err("sdk swift --state requires --product compute".into());
        }
    }
    Ok(product)
}

/// What a compute build writes: the Wasm module, or one target's native
/// static library with its header and descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Emit {
    Wasm,
    StaticLibrary(Target),
}

fn emit(kind: Option<&str>, target: Option<&str>) -> Result<Emit, String> {
    let target = target
        .map(|written| {
            BuildTarget::from_cli(written).ok_or_else(|| format!("unknown --target {written}"))
        })
        .transpose()?;
    match (kind, target) {
        (None | Some("wasm"), None | Some(BuildTarget::Wasm32)) => Ok(Emit::Wasm),
        (Some("staticlib"), Some(BuildTarget::Native(target))) => {
            target.admits(OutputKind::StaticLibrary)?;
            Ok(Emit::StaticLibrary(target))
        }
        (Some("staticlib"), None) => Ok(Emit::StaticLibrary(HOST_TARGET)),
        (Some("staticlib"), Some(BuildTarget::Wasm32)) => {
            Err("--emit staticlib is native code; a wasm32 compute build emits wasm".into())
        }
        (None | Some("wasm"), Some(BuildTarget::Native(target))) => Err(format!(
            "compute for {} is a native static library: add --emit staticlib",
            target.triple()
        )),
        (Some(other), _) => Err(format!(
            "--product compute emits wasm or staticlib, not {other}"
        )),
    }
}

pub(super) fn sdk(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: Request<hirsel_cli_args::SdkOption>,
) -> Result<(), Error> {
    use hirsel_cli_args::SdkOption as S;
    let mut options = Vec::new();
    let mut package_name = None;
    for opt in request.options {
        options.push(match opt {
            S::Output(v) => Opt::Output(v),
            S::Entry(v) => Opt::Entry(v),
            S::ComputeState(v) => Opt::ComputeState(v),
            S::Target(v) => Opt::Target(v),
            S::Backend(v) => Opt::Backend(v),
            S::Libraries(v) => Opt::Libraries(v),
            S::Store(v) => Opt::Store(v),
            S::BrowserOnly => {
                return Err("sdk ts --browser-only applies only to native Places".into());
            }
            S::DescribeOut(_) => {
                return Err("sdk ts --describe-out applies only to native Places".into());
            }
            S::Package(v) => {
                package_name = Some(v);
                continue;
            }
            S::PackageStore(v) => Opt::PackageStore(v),
            S::Locked => Opt::Locked,
            S::Offline => Opt::Offline,
            S::Frozen => Opt::Frozen,
            S::Release => Opt::Release,
            S::OptGoal(v) => Opt::OptGoal(v),
            S::SourceStd => Opt::SourceStd,
            S::SourceCore => Opt::SourceCore,
            other => return Err(format!("sdk ts: unsupported compute option {other:?}").into()),
        });
    }
    build_selected(
        compiler,
        request.positional,
        options,
        ComputeOutput::Sdk {
            package: package_name.as_deref(),
        },
    )
}

/// `sdk swift --product compute`: the selection checked and translated once
/// per Apple slice, packaged by the Swift generator.
pub(super) fn swift(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: Request<hirsel_cli_args::SdkOption>,
) -> Result<(), Error> {
    use hirsel_cli_args::SdkOption as S;
    let mut selection = Selection::default();
    let (mut output, mut cc) = (None, None);
    for opt in request.options {
        let opt = match opt {
            S::Output(v) => {
                output = Some(PathBuf::from(v));
                continue;
            }
            S::Cc(v) => {
                cc = Some(PathBuf::from(v));
                continue;
            }
            S::Product(v) if v == "compute" => continue,
            S::Target(_) => {
                return Err("sdk swift builds every Apple target and refuses --target".into());
            }
            S::Entry(v) => Opt::Entry(v),
            S::ComputeState(v) => Opt::ComputeState(v),
            S::Backend(v) => Opt::Backend(v),
            S::Libraries(v) => Opt::Libraries(v),
            S::Store(v) => Opt::Store(v),
            S::PackageStore(v) => Opt::PackageStore(v),
            S::Locked => Opt::Locked,
            S::Offline => Opt::Offline,
            S::Frozen => Opt::Frozen,
            S::Release => Opt::Release,
            S::OptGoal(v) => Opt::OptGoal(v),
            S::SourceStd => Opt::SourceStd,
            S::SourceCore => Opt::SourceCore,
            other => {
                return Err(
                    format!("sdk swift --product compute: unsupported option {other:?}").into(),
                );
            }
        };
        if let Some(other) = selection.read(opt)? {
            return Err(
                format!("sdk swift --product compute: unsupported option {other:?}").into(),
            );
        }
    }
    let output = output.ok_or("sdk swift requires --output DIR")?;
    let selected = selection.select(request.positional.as_deref())?;
    let mut driver = Driver::new(compiler).with_diagnostic_paths(DiagnosticPaths::from_env(false)?);
    let mut meter = Meter::new(false);
    native::swift(compiler, &mut driver, &mut meter, &selected, cc, &output)
}

pub(super) fn build(
    compiler: hirsel_core_ids::CompilerIdentity,
    directory: Option<String>,
    options: Vec<Opt>,
    sdk: bool,
) -> Result<(), Error> {
    let output = if sdk {
        ComputeOutput::Sdk { package: None }
    } else {
        ComputeOutput::Build
    };
    build_selected(compiler, directory, options, output)
}

enum ComputeOutput<'a> {
    Build,
    Sdk { package: Option<&'a str> },
}

/// The inputs every compute product shares: the selected exports and state,
/// the package sources and the code generation goal.
struct Selection {
    roots: Vec<String>,
    state: Option<String>,
    libraries: Option<PathBuf>,
    store: Option<PathBuf>,
    packages: Option<PathBuf>,
    locked: bool,
    offline: bool,
    frozen: bool,
    source: bool,
    goal: hirsel_core_ids::CodegenProfile,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            state: None,
            libraries: None,
            store: None,
            packages: None,
            locked: false,
            offline: false,
            frozen: false,
            source: false,
            goal: hirsel_core_ids::CodegenProfile::Speed,
        }
    }
}

impl Selection {
    /// Takes one shared option, or hands back an option this reader does not own.
    fn read(&mut self, opt: Opt) -> Result<Option<Opt>, Error> {
        match opt {
            Opt::Backend(v) if v == "llvm" => {}
            Opt::Release => return Err("--release is unavailable for compute: omit for the default speed goal or use --opt-goal size".into()),
            Opt::OptGoal(v) => self.goal = v.parse()?,
            Opt::SourceStd | Opt::SourceCore => self.source = true,
            Opt::Libraries(v) => self.libraries = Some(PathBuf::from(v)),
            Opt::Store(v) => self.store = Some(PathBuf::from(v)),
            Opt::PackageStore(v) => self.packages = Some(PathBuf::from(v)),
            Opt::Locked => self.locked = true,
            Opt::Offline => self.offline = true,
            Opt::Frozen => self.frozen = true,
            Opt::Entry(value) => self.roots.push(value),
            Opt::ComputeState(value) => self.state = Some(value),
            other => return Ok(Some(other)),
        }
        Ok(None)
    }

    /// Resolves the package, its exports and state, and the installed kit.
    fn select(mut self, directory: Option<&str>) -> Result<Selected, Error> {
        let mode = Mode::of_flags(self.locked, self.offline, self.frozen);
        let dir = Path::new(directory.unwrap_or("."));
        let workspace = Workspace::discover(dir)?;
        if self.roots.is_empty()
            && let Some(workspace) = &workspace
        {
            self.roots.extend(
                workspace.members[workspace.selected()?]
                    .package
                    .compute_exports
                    .iter()
                    .map(ToString::to_string),
            );
        }
        if self.roots.is_empty() {
            return Err(
                "compute requires at least one --entry or manifest compute_exports entry".into(),
            );
        }
        let state = declared_state(self.state, workspace.as_ref())?;
        let (mut request, package, profile, wire_bytes, pending_lock) = prepare(
            dir,
            workspace,
            self.libraries,
            self.store,
            self.packages,
            mode,
            self.source,
        )?;
        request.capture_sources()?;
        let roots = self
            .roots
            .iter()
            .map(|written| definition_path::resolve(written, &request))
            .collect::<std::io::Result<Vec<_>>>()?;
        let state = resolve_state(state, &request)?;
        let installed = installed()?;
        let kit = kit(&installed)?;
        if let Some((lock, workspace)) = pending_lock {
            lock.commit(&workspace)?;
        }
        Ok(Selected {
            request,
            package,
            roots,
            state,
            installed,
            kit,
            profile,
            goal: self.goal,
            wire_bytes,
        })
    }
}

/// A resolved compute selection, ready to compile.
struct Selected {
    request: CheckRequest,
    package: hirsel_core_ids::PackageId,
    roots: Vec<DefPath>,
    state: Option<DefPath>,
    installed: Installation,
    kit: ComputeKit,
    profile: ComputeProfile,
    goal: hirsel_core_ids::CodegenProfile,
    wire_bytes: u32,
}

impl Selected {
    /// The checked, linked portable module and its descriptor.
    fn wasm(
        self,
        driver: &mut Driver,
        meter: &mut Meter,
    ) -> Result<(hirsel_core_driver::compute::ComputeDescriptor, Vec<u8>), Error> {
        build_wasm(
            driver,
            self.request,
            &self.package,
            &self.roots,
            self.state.as_ref(),
            &self.kit,
            self.profile,
            self.goal,
            self.wire_bytes,
            meter,
        )
    }

    /// The same selection checked and linked for one native target; its
    /// module is the input `native_compute` translates for that target.
    fn native_wasm(
        &self,
        driver: &mut Driver,
        meter: &mut Meter,
        target: Target,
    ) -> Result<(hirsel_core_driver::compute::ComputeDescriptor, Vec<u8>), Error> {
        Ok(driver.compile_native_compute_abi(
            self.request.clone(),
            &self.package,
            &self.roots,
            self.state.as_ref(),
            &self.kit,
            self.profile,
            self.goal,
            self.wire_bytes,
            target,
            meter,
        )?)
    }
}

fn build_selected(
    compiler: hirsel_core_ids::CompilerIdentity,
    directory: Option<String>,
    options: Vec<Opt>,
    output_kind: ComputeOutput<'_>,
) -> Result<(), Error> {
    let sdk = matches!(output_kind, ComputeOutput::Sdk { .. });
    let diagnostic_paths = DiagnosticPaths::from_env(false)?;
    let mut selection = Selection::default();
    let (mut output, mut target, mut kind, mut cc) = (None, None, None, None);
    let mut json = false;
    for opt in options {
        let Some(opt) = selection.read(opt)? else {
            continue;
        };
        match opt {
            Opt::Target(v) => target = Some(v),
            Opt::Emit(v) if !sdk => kind = Some(v),
            Opt::Cc(v) if !sdk => cc = Some(PathBuf::from(v)),
            Opt::Json if !sdk => json = true,
            Opt::Output(v) => output = Some(PathBuf::from(v)),
            other => return Err(format!("unsupported compute build option {other:?}").into()),
        }
    }
    let emit = emit(kind.as_deref(), target.as_deref())?;
    if sdk && emit != Emit::Wasm {
        return Err("sdk ts builds compute for wasm32 only".into());
    }
    if cc.is_some() && emit == Emit::Wasm {
        return Err("--cc applies only to a native compute static library".into());
    }
    let output = match (output, emit) {
        (Some(path), _) => path,
        (None, _) if sdk => "sdk/compute".into(),
        (None, Emit::Wasm) => "program.wasm".into(),
        (None, Emit::StaticLibrary(_)) => "compute".into(),
    };
    let selected = selection.select(directory.as_deref())?;
    let mut driver = Driver::new(compiler).with_diagnostic_paths(diagnostic_paths);
    let mut meter = Meter::new(false);
    if let Emit::StaticLibrary(target) = emit {
        let built = native::build(
            compiler,
            &mut driver,
            &mut meter,
            &selected,
            target,
            cc,
            &output,
        )?;
        if json {
            native::report(&built, target, &output);
        }
        return Ok(());
    }
    if json {
        let (wasm, symbols) = driver.measure_compute_abi(
            selected.request,
            &selected.package,
            &selected.roots,
            selected.state.as_ref(),
            &selected.kit,
            selected.profile,
            selected.goal,
            selected.wire_bytes,
            &mut meter,
        )?;
        let level = 9;
        let size = hirsel_zstd::encode(&wasm, level)?.len();
        let mut roots: Vec<_> = selected.roots.iter().map(ToString::to_string).collect();
        roots.sort_unstable();
        let report = serde_json::json!({
            "exports": roots,
            "state": selected.state.map(|definition| definition.to_string()),
            "sha256": hirsel_core_ids::hex::encode(&Sha256::digest(&wasm)),
            "raw_bytes": wasm.len(),
            "compressed": {"format": "zstd", "level": level, "bytes": size},
            "retained_symbols": symbols,
        });
        hirsel_pkg::fs::atomic_write(&output, &wasm)?;
        let mut env = hirsel_cli_output::Envelope::read("build");
        env.contract = hirsel_cli_output::ContractMode::Execute;
        env.set_result(report);
        env.set_outcome("Built", hirsel_cli_output::Effect::Committed);
        env.render(true);
        return Ok(());
    }
    let (_, wasm) = selected.wasm(&mut driver, &mut meter)?;
    if let ComputeOutput::Sdk { package } = output_kind {
        write_sdk(&output, &wasm, package)
    } else {
        Ok(hirsel_pkg::fs::atomic_write(&output, &wasm)?)
    }
}

fn declared_state(
    written: Option<String>,
    workspace: Option<&Workspace>,
) -> Result<Option<String>, Error> {
    if written.is_some() {
        return Ok(written);
    }
    let Some(workspace) = workspace else {
        return Ok(None);
    };
    let package = &workspace.members[workspace.selected()?].package;
    Ok(package.compute_state.as_ref().map(ToString::to_string))
}

fn resolve_state(
    written: Option<String>,
    request: &CheckRequest,
) -> Result<Option<DefPath>, Error> {
    written
        .map(|written| {
            definition_path::resolve(&written, request)
                .map_err(|_| "compute_state: expected a closed owned type".into())
        })
        .transpose()
}

type Installation = hirsel_core_driver::installation::Installed;
const COMPUTE_KIT_PROVIDER: &str = "install a Hirsel toolchain with the wasm32 compute kit";

fn installed() -> Result<Installation, Error> {
    let executable = hirsel_host_tools::compiler_executable()?;
    Installation::discover(&executable)?.ok_or_else(|| {
        let expected = executable.with_file_name(install_layout::COMPUTE);
        format!(
            "wasm32 compute kit unavailable at {}; {COMPUTE_KIT_PROVIDER}",
            expected.display()
        )
        .into()
    })
}

fn kit(installed: &Installation) -> Result<ComputeKit, Error> {
    let path = installed.root.join(install_layout::COMPUTE);
    ComputeKit::open(&path).map_err(|error| {
        format!(
            "wasm32 compute kit at {}: {error}; {COMPUTE_KIT_PROVIDER}",
            path.display()
        )
        .into()
    })
}

type PendingLock = Option<(Lock, Workspace)>;

fn prepare(
    dir: &Path,
    workspace: Option<Workspace>,
    mut libraries: Option<PathBuf>,
    store: Option<PathBuf>,
    packages: Option<PathBuf>,
    mode: Mode,
    source: bool,
) -> Result<
    (
        CheckRequest,
        hirsel_core_ids::PackageId,
        ComputeProfile,
        u32,
        PendingLock,
    ),
    Error,
> {
    if source && libraries.is_none() {
        libraries = Some("core".into());
    }
    let (mut app, pending_lock) = if let Some(workspace) = workspace {
        let member = workspace.selected()?.clone();
        let resolution = Resolution::resolve(
            workspace.with_library_root(libraries.as_deref()),
            PackageSources::with_transport(packages, mode.transport())?,
            mode.offline,
        )?;
        let lock = Lock::compare(&resolution, mode)?;
        let app = resolution.package_dir(
            &member,
            false,
            hirsel_core_driver::installation::installed_packages,
        )?;
        (app, Some((lock, resolution.workspace)))
    } else {
        mode.require_workspace("the directory convention")?;
        (PackageDir::convention(dir)?, None)
    };
    let mut grants = Grants::default();
    app.program_grants("build", &mut grants)?;
    if !grants.is_empty() || app.launch.recording == Some(true) {
        return Err("compute forbids launch grants and recording".into());
    }
    let package = app.package.package.clone();
    let declared =
        (app.launch.compute.clone()).unwrap_or_else(hirsel_config_schema::pkg_v1::Compute::omitted);
    let profile = ComputeProfile {
        memory_pages: declared.memory_pages,
        stack_bytes: declared.stack_bytes,
        cleanup_bytes: declared.cleanup_bytes,
    };
    let wire_bytes = declared.wire_bytes;
    let store = store.map_or_else(hirsel_config_schema::user_config::compiler_store, Ok)?;
    let mut request = CheckRequest::from_app(app, libraries.as_deref(), &store)?;
    if !request
        .inputs
        .packages
        .iter()
        .any(|p| p.package == hirsel_core_driver::package("std"))
    {
        request.inputs.packages.push(match &libraries {
            Some(root) => CheckRequest::source_std(&root.join("std"))?,
            None => hirsel_core_driver::PackageProduct::bundled_std_manifest(Path::new("core/std")),
        });
    }
    request.entry = None;
    Ok((request, package, profile, wire_bytes, pending_lock))
}

#[allow(clippy::too_many_arguments)]
fn build_wasm(
    driver: &mut Driver,
    request: CheckRequest,
    package: &hirsel_core_ids::PackageId,
    roots: &[DefPath],
    state: Option<&DefPath>,
    kit: &ComputeKit,
    profile: ComputeProfile,
    goal: hirsel_core_ids::CodegenProfile,
    wire_bytes: u32,
    meter: &mut Meter,
) -> Result<(hirsel_core_driver::compute::ComputeDescriptor, Vec<u8>), Error> {
    Ok(driver.compile_compute_abi(
        request, package, roots, state, kit, profile, goal, wire_bytes, meter,
    )?)
}

#[path = "compute_native.rs"]
mod native;
#[path = "compute_parity_worker.rs"]
mod parity;
#[cfg(test)]
#[path = "compute_parity_tests.rs"]
mod parity_tests;
#[cfg(test)]
#[path = "compute_tests.rs"]
mod tests;
pub(super) use parity::parity;

fn write_sdk(out: &Path, wasm: &[u8], package_name: Option<&str>) -> Result<(), Error> {
    let section = hirsel_core_contained::compile::compute_descriptor(wasm)?;
    let digest = hirsel_core_ids::hex::encode(&Sha256::digest(wasm));
    let files = hirsel_sdk::compute::files(section, &digest, package_name)?;
    let stage = stage_for(out)?;
    fs::write(stage.path().join("compute.wasm"), wasm)?;
    for (name, content) in &files {
        fs::write(stage.path().join(name), content)?;
    }
    publish(stage.path(), out, |name| {
        name == "compute.wasm"
            || name == "package.json"
            || name.to_str().is_some_and(|n| files.contains_key(n))
    })
}

/// A staging directory beside `out`, so publication is one rename.
fn stage_for(out: &Path) -> Result<tempfile::TempDir, Error> {
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    Ok(tempfile::tempdir_in(parent)?)
}

/// Publishes the staged directory at `out` in one durable rename. An existing
/// output is exchanged whole when it holds only files this output writes;
/// any other entry refuses the publication and leaves it untouched.
fn publish(
    stage: &Path,
    out: &Path,
    owned: impl Fn(&std::ffi::OsStr) -> bool,
) -> Result<(), Error> {
    match hirsel_durable_publish::durable_publish(stage, out) {
        Ok(()) => Ok(()),
        Err(e)
            if e.kind() == std::io::ErrorKind::DirectoryNotEmpty
                || e.kind() == std::io::ErrorKind::AlreadyExists =>
        {
            for entry in fs::read_dir(out)? {
                let entry = entry?;
                if !entry.file_type()?.is_file() || !owned(&entry.file_name()) {
                    return Err(format!(
                        "output {} contains another file: {}",
                        out.display(),
                        entry.path().display()
                    )
                    .into());
                }
            }
            use rustix::fs::{CWD, RenameFlags, renameat_with};
            #[expect(
                clippy::disallowed_methods,
                reason = "durable exchange by hand: the refused durable_publish synced the stage, parent synced below"
            )]
            renameat_with(CWD, stage, CWD, out, RenameFlags::EXCHANGE)?;
            let parent = out
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            hirsel_durable_publish::sync_dir(parent)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}
