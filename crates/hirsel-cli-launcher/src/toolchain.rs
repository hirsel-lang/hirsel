use hirsel_code_admission::installation::{Installed as AdmissionInstalled, registration_paths};
use hirsel_core_driver::{
    NativeStop,
    installation::{self, Installed, MissingInstalledLinkInput},
    native::Link,
};
use hirsel_core_ids::{encoding, launch::TestSweep};
use hirsel_core_layout::Target;
use hirsel_distribution::{Identity, Install};
use hirsel_pkg::installed::registration::{Flavour, Observation, check_runtime_slot};
use hirsel_pkg::installed::{PackageRefusal, version as installed_version};
use serde::Serialize;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

#[path = "packed_place.rs"]
pub mod packed_place;

/// Fixed encoding shared with `toolchain()` in `package_report.hirsel`.
/// Paths here are display strings, including for non-UTF-8 host paths.
#[derive(Serialize)]
enum Refusal<'a> {
    NoSupplier(String, Vec<String>, Option<String>),
    NoRegistration(&'a str, Vec<String>, &'a str),
    MissingInstalledInput(&'a str, String),
    MissingLinkInput(String),
    NoInstalledLink(&'a str, String),
    NoLinkDriver(&'a str),
    MissingLinkDriver(String),
    NoRuntime {
        archive: RuntimeArchive,
        target: &'a str,
        shipped: bool,
        allow_override: bool,
    },
    MissingExplicitRuntime(RuntimeArchive, String),
    MissingInstalledRuntime(RuntimeArchive, &'a str, String),
    UnsupportedTarget(&'a str),
    MissingArchive(String),
    MissingTempDir(String, String),
    MissingSweepProbes(&'a str, String),
    WrongProfilingMode(bool, String),
    MissingChargeProbe(String),
}

#[derive(Serialize)]
struct RuntimeArchive {
    sweep: &'static str,
    prof: bool,
    charge: bool,
    record: bool,
    embedded: bool,
}

impl Refusal<'_> {
    fn render(self) -> String {
        let input = match encoding::encode_fixed(&("toolchain", self)) {
            Ok(bytes) => bytes,
            Err(error) => return error.to_string(),
        };
        match crate::plan("package-report", input) {
            Ok(bytes) => String::from_utf8(bytes).unwrap_or_else(|error| error.to_string()),
            Err(error) => error,
        }
    }
}

fn observe_install(
    executable: &Path,
    installed: Option<&AdmissionInstalled>,
) -> io::Result<Install> {
    let metadata = hirsel_host_tools::compiler_executable_metadata(executable)?;
    Ok(Install::observe(
        &Identity {
            executable,
            executable_metadata: &metadata,
            registered_root: installed.map(|installed| installed.root.as_path()),
            version: installed_version()?,
            target: hirsel_code::TARGET.triple(),
        },
        false,
    ))
}

fn no_supplier(package: &hirsel_pkg::package_content::Id) -> String {
    let compiler = hirsel_host_tools::compiler_executable().ok();
    let executable = compiler.as_deref();
    let installed = executable.and_then(|path| AdmissionInstalled::discover(path).ok().flatten());
    let prefixes = match &installed {
        Some(found) => vec![found.root.display().to_string()],
        None => executable
            .into_iter()
            .flat_map(registration_paths)
            .filter_map(|path| path.parent().map(|prefix| prefix.display().to_string()))
            .collect(),
    };
    let digest = executable
        .and_then(|path| observe_install(path, installed.as_ref()).ok())
        .and_then(|install| install.receipt)
        .map(|(_, receipt)| receipt.archive_sha256.to_string());
    Refusal::NoSupplier(package.to_string(), prefixes, digest).render()
}

fn no_registration(request: &str, executable: Option<&Path>, alternative: &str) -> String {
    let paths = executable
        .into_iter()
        .flat_map(registration_paths)
        .map(|path| path.display().to_string())
        .collect();
    Refusal::NoRegistration(request, paths, alternative).render()
}

pub fn diagnostic(error: &(dyn Error + 'static)) -> String {
    let inner = match error.downcast_ref::<NativeStop>() {
        Some(NativeStop::Input(input)) => input.get_ref(),
        _ => error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref),
    };
    if let Some(input) = inner.and_then(|inner| inner.downcast_ref::<MissingInstalledLinkInput>()) {
        return Refusal::MissingLinkInput(input.to_string()).render();
    }
    if let Some(refusal) = inner.and_then(|inner| inner.downcast_ref::<PackageRefusal>()) {
        return match refusal {
            PackageRefusal::NoSupplier(package) => no_supplier(package),
            PackageRefusal::NoRegistration(package) => no_registration(
                &package.to_string(),
                hirsel_host_tools::compiler_executable().ok().as_deref(),
                "",
            ),
            PackageRefusal::MissingArchive { .. } => {
                Refusal::MissingArchive(refusal.to_string()).render()
            }
        };
    }
    missing_temp_dir(error, &std::env::temp_dir()).unwrap_or_else(|| error.to_string())
}

fn missing_temp_dir(error: &(dyn Error + 'static), temp: &Path) -> Option<String> {
    let os = match error.downcast_ref::<NativeStop>() {
        Some(NativeStop::Input(input)) => input,
        _ => error.downcast_ref::<io::Error>()?,
    };
    if temp.try_exists().unwrap_or(true) || !is_missing_temp_dir_error(os, temp) {
        return None;
    }
    Some(Refusal::MissingTempDir(error.to_string(), temp.display().to_string()).render())
}

fn is_missing_temp_dir_error(os: &io::Error, temp: &Path) -> bool {
    if os.raw_os_error() == Some(libc::ENOENT) {
        return true;
    }
    os.kind() == io::ErrorKind::NotFound
        && error_path(&os.to_string()).is_some_and(|path| path.starts_with(temp))
}

fn error_path(text: &str) -> Option<PathBuf> {
    let quoted = text.rsplit_once(" at path ")?.1;
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.contains('\\') {
        return Some(PathBuf::from(inner));
    }
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    Some(PathBuf::from(out))
}

pub fn require_installation(
    executable: &Path,
    request: &str,
    alternative: &str,
) -> io::Result<Installed> {
    Installed::discover(executable)?
        .ok_or_else(|| io::Error::other(no_registration(request, Some(executable), alternative)))
}

pub(crate) fn require_target_installation(
    request: &str,
    target: &str,
    flavour: Flavour,
) -> Result<Installed, String> {
    let text = |e: io::Error| e.to_string();
    let executable = hirsel_host_tools::compiler_executable().map_err(text)?;
    native_target(target)?;
    let installed = require_installation(&executable, request, "").map_err(text)?;
    installed_runtime(&installed, target, flavour).map_err(text)?;
    installed_link(&installed, target).map_err(text)?;
    installed
        .check_registered_runtime(target, flavour)
        .map_err(text)?;
    Ok(installed)
}

pub(crate) fn assembly_options(
    identity: hirsel_core_ids::CompilerIdentity,
    request: &str,
    target: &str,
    backend: hirsel_core_ir::release_recipe::Backend,
    recording: bool,
    output: PathBuf,
) -> Result<(Installed, hirsel_core_driver::native::NativeOptions), String> {
    let text = |e: io::Error| e.to_string();
    let executable = hirsel_host_tools::compiler_executable().map_err(text)?;
    native_target(target)?;
    let installed = require_installation(&executable, request, "").map_err(text)?;
    let flavour = Flavour {
        record: recording,
        ..Flavour::PLAIN
    };
    let runtime = installed_runtime(&installed, target, flavour).map_err(text)?;
    let link = installed_link(&installed, target).map_err(text)?;
    let mut native = hirsel_core_driver::native::NativeOptions::development(
        identity,
        target.to_owned(),
        runtime,
        link,
        output,
        hirsel_store::collect::user().map_err(text)?,
    );
    installed
        .bind_runtime(&mut native, target, flavour)
        .map_err(text)?;
    native.platform = installed.platform_pack(identity, target).map_err(text)?;
    native.codegen = hirsel_core_ids::CodegenProfile::native_default(
        backend == hirsel_core_ir::release_recipe::Backend::Llvm,
    );
    native.recording = recording;
    Ok((installed, native))
}

#[path = "offline_preflight.rs"]
mod offline_preflight;
pub use offline_preflight::OfflinePreflight;

/// The PACK-7 preflight of every pooled template one deployment plan proposes.
/// A plan audits each distinct recipe once, and every audit shares one compiler,
/// so templates built on the same libraries compile those units once.
pub struct TemplatePreflight {
    identity: hirsel_core_ids::CompilerIdentity,
    session: crate::packed_writer::Session,
    verdicts: std::collections::HashMap<hirsel_core_ids::ContentHash, Result<bool, String>>,
}

impl TemplatePreflight {
    pub fn new(identity: hirsel_core_ids::CompilerIdentity) -> Self {
        Self {
            identity,
            session: Default::default(),
            verdicts: Default::default(),
        }
    }

    /// `Err` carries the host's PACK-7 refusal. `Ok(false)` means this host
    /// could not build the template, so only the serving host checks it.
    pub fn pack7(
        &mut self,
        store: &hirsel_code_admission::code_store::CodeStore,
        recipe: hirsel_core_ids::ContentHash,
        launch: &hirsel_core_ir::release_recipe::Launch,
        limits: &hirsel_code_admission::AdmissionLimits,
    ) -> Result<bool, String> {
        if let Some(verdict) = self.verdicts.get(&recipe) {
            return verdict.clone();
        }
        hirsel_meter::trace::count("exact template preflights", 1);
        let verdict = template_pack7(
            self.identity,
            &mut self.session,
            store,
            recipe,
            launch,
            limits,
        );
        self.verdicts.insert(recipe, verdict.clone());
        verdict
    }
}

fn template_pack7(
    _identity: hirsel_core_ids::CompilerIdentity,
    session: &mut crate::packed_writer::Session,
    store: &hirsel_code_admission::code_store::CodeStore,
    recipe: hirsel_core_ids::ContentHash,
    launch: &hirsel_core_ir::release_recipe::Launch,
    limits: &hirsel_code_admission::AdmissionLimits,
) -> Result<bool, String> {
    if launch.target != hirsel_code::TARGET.triple() {
        return Ok(false);
    }
    let Ok(installed) =
        require_target_installation("template audit", &launch.target, Flavour::PLAIN)
    else {
        return Ok(false);
    };
    match crate::packed_writer::preflight(session, &installed, store, recipe, limits) {
        Err(stop @ NativeStop::Pack7 { .. }) => Err(stop.to_string()),
        Err(_) | Ok(None) => Ok(false),
        Ok(Some(product)) => check_template_product(
            recipe,
            launch,
            &product.file,
            product.meta.len,
            product.meta.digest,
        ),
    }
}

fn check_template_product(
    recipe: hirsel_core_ids::ContentHash,
    launch: &hirsel_core_ir::release_recipe::Launch,
    file: &std::fs::File,
    len: u64,
    digest: hirsel_core_ids::ContentHash,
) -> Result<bool, String> {
    let outcome = (|| {
        let Ok(bytes) = crate::checked_file::ReadBytes::open(file, len) else {
            return Ok(false);
        };
        let Ok(module) = hirsel_mod::Module::parse(&bytes.bytes) else {
            return Ok(false);
        };
        if module.header.coreir != recipe
            || module.header.abi != hirsel_mod::abi()
            || module.header.target.triple() != launch.target
            || hirsel_mod::digest(&bytes.bytes) != digest
        {
            return Ok(false);
        }
        check_serving_pack7(&module)?;
        Ok(true)
    })();
    crate::packed_writer::release_process_memory();
    outcome
}

pub(crate) fn pack7_class_name(class: hirsel_mod::Class) -> &'static str {
    match class {
        hirsel_mod::Class::Pure => "pure",
        hirsel_mod::Class::Metered => "metered",
        hirsel_mod::Class::Task => "task",
        hirsel_mod::Class::Provider => "provider",
        hirsel_mod::Class::Foreign => "foreign",
        hirsel_mod::Class::Exec => "exec",
        hirsel_mod::Class::Launch => "launch",
    }
}

pub(crate) fn check_serving_pack7(module: &hirsel_mod::Module<'_>) -> Result<(), String> {
    for row in module.imports() {
        if !hirsel_mod::Mask::PROVIDER.admits_row(row, true) {
            let (symbol, class) = hirsel_mod::ROWS[row as usize];
            let class = pack7_class_name(class);
            return Err(format!(
                "PACK-7: serving pool refuses import row {row} ({symbol}, class {class})"
            ));
        }
    }
    Ok(())
}

pub fn native_target(target: &str) -> Result<Target, String> {
    Target::from_triple(target).ok_or_else(|| Refusal::UnsupportedTarget(target).render())
}

pub fn installed_input(path: PathBuf, input: &str) -> io::Result<PathBuf> {
    present(&path, || {
        Refusal::MissingInstalledInput(input, path.display().to_string()).render()
    })?;
    Ok(path)
}

fn present(path: &Path, missing: impl FnOnce() -> String) -> io::Result<()> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => Ok(()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io::Error::new(
            error.kind(),
            format!("{}: {error}", path.display()),
        )),
        _ => Err(io::Error::new(io::ErrorKind::NotFound, missing())),
    }
}

pub fn installed_link(installed: &AdmissionInstalled, target: &str) -> io::Result<Link> {
    let recipe = installed.link(target).ok_or_else(|| {
        io::Error::other(
            Refusal::NoInstalledLink(target, installed.root.display().to_string()).render(),
        )
    })?;
    installed_input(recipe, &format!("link recipe for {target}")).map(Link::Installed)
}

pub fn link(cc: Option<PathBuf>, installed: Option<&Installed>, target: &str) -> io::Result<Link> {
    match (cc, installed) {
        (Some(cc), _) => link_driver(&cc),
        (None, Some(installed)) => installed_link(installed, target),
        (None, None) => {
            let pinned = std::env::var_os("LLVM_SYS_231_PREFIX")
                .map(|prefix| PathBuf::from(prefix).join("bin/clang"))
                .ok_or_else(|| io::Error::other(Refusal::NoLinkDriver(target).render()))?;
            link_driver(&pinned)
        }
    }
}

fn link_driver(path: &Path) -> io::Result<Link> {
    let search = std::env::var_os("PATH").unwrap_or_default();
    hirsel_host_tools::find_program(path, &search)
        .map(Link::Driver)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                io::Error::new(
                    error.kind(),
                    Refusal::MissingLinkDriver(path.display().to_string()).render(),
                )
            } else {
                error
            }
        })
}

pub(crate) fn check_registered_runtime(recording: bool) -> io::Result<()> {
    let executable = hirsel_host_tools::compiler_executable()?;
    let Some(installed) = Installed::discover(&executable)? else {
        return Ok(());
    };
    installed.check_registered_runtime(
        hirsel_code::TARGET.triple(),
        Flavour {
            record: recording,
            ..Flavour::PLAIN
        },
    )
}

pub fn installed_runtime(
    installed: &AdmissionInstalled,
    target: &str,
    flavour: Flavour,
) -> io::Result<PathBuf> {
    runtime(
        installed.runtime(target, flavour).as_deref(),
        target,
        flavour,
        false,
        None,
        false,
        false,
    )
}

pub fn runtime(
    runtime: Option<&Path>,
    target: &str,
    flavour: Flavour,
    charge_observation: bool,
    test_sweep: Option<TestSweep>,
    explicit_runtime: bool,
    allow_override: bool,
) -> io::Result<PathBuf> {
    let observe = flavour.observation == Observation::Prof;
    let archive = || RuntimeArchive {
        sweep: test_sweep.map_or("", TestSweep::name),
        prof: observe,
        charge: charge_observation,
        record: flavour.record,
        embedded: flavour.embedded,
    };
    let runtime = runtime.ok_or_else(|| {
        io::Error::other(
            Refusal::NoRuntime {
                archive: archive(),
                target,
                shipped: !(observe && charge_observation)
                    && check_runtime_slot(target, flavour).is_ok(),
                allow_override,
            }
            .render(),
        )
    })?;
    if explicit_runtime {
        present(runtime, || {
            Refusal::MissingExplicitRuntime(archive(), runtime.display().to_string()).render()
        })?;
        let bytes = installation::read_runtime_archive(runtime)?;
        installation::check_runtime(runtime, &bytes, flavour.record)?;
        if let Some(sweep) = test_sweep {
            let symbol: &[u8] = match sweep {
                TestSweep::Admission => b"hirsel_core_test_inline_admission",
                TestSweep::Io => b"hirsel_core_test_io_sweep",
            };
            if !installation::archive_defines_symbol(&bytes, symbol) {
                return Err(io::Error::other(
                    Refusal::MissingSweepProbes(sweep.name(), runtime.display().to_string())
                        .render(),
                ));
            }
        }
        if observe != installation::archive_defines_symbol(&bytes, b"hirsel_core_prof_runtime") {
            return Err(io::Error::other(
                Refusal::WrongProfilingMode(observe, runtime.display().to_string()).render(),
            ));
        }
        if charge_observation
            && !installation::archive_defines_symbol(&bytes, b"hirsel_core_observe_charge")
        {
            return Err(io::Error::other(
                Refusal::MissingChargeProbe(runtime.display().to_string()).render(),
            ));
        }
    } else {
        present(runtime, || {
            Refusal::MissingInstalledRuntime(archive(), target, runtime.display().to_string())
                .render()
        })?;
    }
    Ok(runtime.to_owned())
}

#[cfg(test)]
mod temp_dir_laws {
    #[test]
    fn a_bare_enoent_under_a_vanished_temp_dir_names_the_directory() {
        let scratch = tempfile::tempdir().unwrap();
        let gone = scratch.path().join("vanished");
        let enoent = std::io::Error::from_raw_os_error(libc::ENOENT);
        let text = super::missing_temp_dir(&enoent, &gone).unwrap();
        assert!(
            text.contains(&gone.display().to_string()) && text.contains("TMPDIR"),
            "{text}"
        );
        assert!(super::missing_temp_dir(&enoent, scratch.path()).is_none());
        let denied = std::io::Error::from_raw_os_error(libc::EACCES);
        assert!(super::missing_temp_dir(&denied, &gone).is_none());
    }

    #[test]
    fn a_wrapped_tempfile_not_found_under_a_vanished_temp_dir_names_the_directory() {
        let scratch = tempfile::tempdir().unwrap();
        let gone = scratch.path().join("vanished");
        let wrapped = tempfile::tempdir_in(&gone).unwrap_err();
        let text = super::missing_temp_dir(&wrapped, &gone).unwrap();
        assert!(
            text.contains(&gone.display().to_string()) && text.contains("create it or set TMPDIR"),
            "{text}"
        );
        let native = super::NativeStop::Input(tempfile::tempdir_in(&gone).unwrap_err());
        let native_text = super::missing_temp_dir(&native, &gone).unwrap();
        assert!(
            native_text.contains(&gone.display().to_string())
                && native_text.contains("create it or set TMPDIR"),
            "{native_text}"
        );
        assert!(super::missing_temp_dir(&wrapped, scratch.path()).is_none());
        let sibling = scratch.path().join("vanished-other");
        let unrelated_temp = tempfile::tempdir_in(&sibling).unwrap_err();
        assert!(super::missing_temp_dir(&unrelated_temp, &gone).is_none());
        let unrelated_input =
            std::io::Error::new(std::io::ErrorKind::NotFound, "missing input file");
        assert!(super::missing_temp_dir(&unrelated_input, &gone).is_none());
    }
}
