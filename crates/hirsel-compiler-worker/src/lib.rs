//! The Compiler capability workers that link no code-generation engine.
use hirsel_compiler::check_library::wire::TOOLCHAIN_ENV;
use hirsel_core_check::install_info::InstalledCheck;
use hirsel_pkg::installed::PackageRefusal;
use std::io;
use std::path::PathBuf;

mod library;
pub use library::Registry;
pub mod module;

/// A directory the supervisor named for this worker; never the current directory.
fn worker_dir(name: &str) -> io::Result<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other(format!("{name} must name an absolute directory")))
}

/// The installation the supervisor found this worker in. A worker outside an
/// installation has none.
fn installation() -> io::Result<Option<InstalledCheck>> {
    let Some(root) = std::env::var_os(TOOLCHAIN_ENV) else {
        return Ok(None);
    };
    let root = PathBuf::from(root);
    match InstalledCheck::at(&root) {
        Ok(Some(installed)) => Ok(Some(installed)),
        Ok(None) => Err(io::Error::other(format!(
            "no toolchain registration at {}",
            root.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => Err(error),
        Err(error) => Err(io::Error::other(format!(
            "read installed toolchain {}: {error}",
            root.display()
        ))),
    }
}

fn diagnostic(error: &io::Error) -> String {
    match error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<PackageRefusal>())
    {
        Some(refusal @ PackageRefusal::MissingArchive { .. }) => {
            format!("{refusal}. Restore the archive from the build that supplied this toolchain.")
        }
        _ => error.to_string(),
    }
}

fn run_program(
    domain: &str,
    program: &[u8],
    digest: &[u8; 32],
    input: Vec<u8>,
) -> Result<Vec<u8>, String> {
    use hirsel_core_eval::validate::{Evaluated, evaluate};
    use hirsel_core_ids::{ContentHash, encoding};
    if ContentHash::of_parts(domain, [program]).0 != *digest {
        return Err(format!("invalid {domain} program"));
    }
    let (entry, module) = encoding::read_compact(program).map_err(|e| e.to_string())?;
    match evaluate(module, entry, input, u64::MAX - 1, isize::MAX as u64).0 {
        Evaluated::Returned(bytes) => Ok(bytes),
        other => Err(format!("{domain} program: {other:?}")),
    }
}
