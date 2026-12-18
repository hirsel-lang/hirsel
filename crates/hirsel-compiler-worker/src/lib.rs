//! The Compiler capability workers that link no code-generation engine.
use hirsel_compiler::check_library::wire::TOOLCHAIN_ENV;
use hirsel_core_check::install_info::InstalledCheck;
use hirsel_pkg::installed::PackageRefusal;
use std::io;
use std::path::PathBuf;

pub mod completion;
mod library;
pub mod workspace;
pub use library::Registry;
pub mod module;

/// Dispatch the engine-free worker with the programs pinned by its executable.
pub fn serve(
    compiler: hirsel_core_ids::CompilerIdentity,
    submission: module::Program,
    registry: Registry,
    format: module::Program,
) -> i32 {
    hirsel_core_ids::ice::install();
    hirsel_core_check::working_sets::configure_allocator();
    hirsel_core_eval::validate::install();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == hirsel_compiler::grant::module::EVALUATE_WORKER => {
            module::serve(compiler, submission, module::Serve::Evaluate)
        }
        [arg] if arg == hirsel_compiler::grant::workspace::WORKER_ARG => {
            workspace::serve(compiler, format)
        }
        [arg] if arg == hirsel_compiler::check_library::WORKER_ARG => registry.serve(compiler),
        _ => {
            let _ = io::Write::write_all(
                &mut hirsel_guard::output::stderr().lock(),
                b"hirsel-worker: unknown worker\n",
            );
            2
        }
    }
}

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
