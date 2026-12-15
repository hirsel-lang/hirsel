//! The installed compiler's std store and prepared library directories a release
//! link reads, when this compiler runs from an installation.
use super::*;

pub(super) fn installed_std_library(
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Option<PathBuf> {
    let executable = hirsel_host_tools::compiler_executable().ok()?;
    let installed = crate::installation::Installed::discover(&executable).ok()??;
    installed
        .product(compiler, "std")
        .ok()?
        .map(|image| image.store_root())
}

pub(super) fn packed_libraries(
    target: &str,
    prepared: &[ContentHash],
) -> Vec<(PathBuf, ContentHash)> {
    if prepared.is_empty() {
        return Vec::new();
    }
    hirsel_host_tools::compiler_executable()
        .and_then(|path| crate::installation::Installed::discover(&path))
        .ok()
        .flatten()
        .map_or_else(Vec::new, |install| {
            install.packed_library_directories(target, prepared)
        })
}
