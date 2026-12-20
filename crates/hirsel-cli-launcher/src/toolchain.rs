use hirsel_code_admission::installation::{
    Installed, MissingInstalledLinkInput, registration_paths,
};
#[path = "installed_link.rs"]
mod installed_link_kit;
#[cfg(all(test, hirsel_fault_laws))]
pub(crate) use installed_link_kit::runtime_identity;
pub(crate) use installed_link_kit::{LinkRecipe, dedicated_toolchain, link_closure};
#[derive(Debug)]
pub(crate) enum NativeStop {
    Input(io::Error),
    Entry(String),
    Module(String),
    Pack7 {
        row: u32,
        symbol: &'static str,
        class: &'static str,
    },
}
impl std::fmt::Display for NativeStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input(e) => write!(f, "{e}"),
            Self::Entry(e) | Self::Module(e) => f.write_str(e),
            Self::Pack7 { row, symbol, class } => write!(
                f,
                "PACK-7: serving pool refuses import row {row} ({symbol}, class {class})"
            ),
        }
    }
}
impl std::error::Error for NativeStop {}
impl From<io::Error> for NativeStop {
    fn from(e: io::Error) -> Self {
        Self::Input(e)
    }
}
impl From<hirsel_code_admission::AdmissionError> for NativeStop {
    fn from(e: hirsel_code_admission::AdmissionError) -> Self {
        Self::Entry(e.to_string())
    }
}
use hirsel_core_ids::encoding;
use hirsel_core_layout::Target;
use hirsel_pkg::installed::PackageRefusal;
use hirsel_pkg::installed::registration::{Flavour, Observation, check_runtime_slot};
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
    _Reserved5,
    _Reserved6,
    NoRuntime {
        archive: RuntimeArchive,
        target: &'a str,
        shipped: bool,
        allow_override: bool,
    },
    _Reserved8,
    MissingInstalledRuntime(RuntimeArchive, &'a str, String),
    UnsupportedTarget(&'a str),
    MissingArchive(String),
    MissingTempDir(String, String),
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

fn no_supplier(package: &hirsel_pkg::package_content::Id) -> String {
    let compiler = hirsel_host_tools::compiler_executable().ok();
    let executable = compiler.as_deref();
    let installed = executable.and_then(|path| Installed::discover(path).ok().flatten());
    let prefixes = match &installed {
        Some(found) => vec![found.root.display().to_string()],
        None => executable
            .into_iter()
            .flat_map(registration_paths)
            .filter_map(|path| path.parent().map(|prefix| prefix.display().to_string()))
            .collect(),
    };
    Refusal::NoSupplier(package.to_string(), prefixes, None).render()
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

pub(crate) fn require_target_installation(
    request: &str,
    target: &str,
    flavour: Flavour,
) -> Result<Installed, String> {
    let text = |e: io::Error| e.to_string();
    let executable = hirsel_host_tools::compiler_executable().map_err(text)?;
    Target::from_triple(target).ok_or_else(|| Refusal::UnsupportedTarget(target).render())?;
    let installed = Installed::discover(&executable)
        .map_err(text)?
        .ok_or_else(|| no_registration(request, Some(&executable), ""))?;
    installed_runtime(&installed, target, flavour).map_err(text)?;
    let recipe = installed.link(target).ok_or_else(|| {
        Refusal::NoInstalledLink(target, installed.root.display().to_string()).render()
    })?;
    installed_input(recipe, &format!("link recipe for {target}")).map_err(text)?;
    installed_link_kit::check_runtime(&installed, target, flavour).map_err(text)?;
    Ok(installed)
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

pub(crate) fn check_registered_runtime(recording: bool) -> io::Result<()> {
    let executable = hirsel_host_tools::compiler_executable()?;
    let Some(installed) = Installed::discover(&executable)? else {
        return Ok(());
    };
    installed_link_kit::check_runtime(
        &installed,
        hirsel_pack::TARGET.triple(),
        Flavour {
            record: recording,
            ..Flavour::PLAIN
        },
    )
}

pub fn installed_runtime(
    installed: &Installed,
    target: &str,
    flavour: Flavour,
) -> io::Result<PathBuf> {
    let archive = || RuntimeArchive {
        sweep: "",
        prof: flavour.observation == Observation::Prof,
        charge: false,
        record: flavour.record,
        embedded: flavour.embedded,
    };
    let runtime = installed.runtime(target, flavour).ok_or_else(|| {
        io::Error::other(
            Refusal::NoRuntime {
                archive: archive(),
                target,
                shipped: check_runtime_slot(target, flavour).is_ok(),
                allow_override: false,
            }
            .render(),
        )
    })?;
    present(&runtime, || {
        Refusal::MissingInstalledRuntime(archive(), target, runtime.display().to_string()).render()
    })?;
    Ok(runtime)
}
