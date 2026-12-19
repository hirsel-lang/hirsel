use std::io;
use std::path::Path;

pub mod registration;
mod release;
pub use release::compiler_installation;

pub const REGISTRATION: &str = "hirsel-core-toolchain.json";
pub const PACKAGES: &str = "core-packages";
pub const COMPUTE: &str = "compute";
pub const LINK_KIT: &str = "link/kit";
pub const LIBEXEC: &str = "libexec/hirsel";
pub const SOURCE_WORKER: &str = "hirsel-read-source";
pub const GUEST_WORKER: &str = "hirsel-guest";
/// The record of the release an installed toolchain root holds.
pub const BUILD_RECORD: &str = "hirsel-build.json";

pub fn under(path: &str, directory: &str) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|suffix| suffix.starts_with('/'))
}

pub fn libexec_prefix(directory: &Path) -> Option<&Path> {
    directory
        .ancestors()
        .nth(2)
        .filter(|_| directory.ends_with(LIBEXEC))
}

pub fn registration_roots(directory: &Path) -> impl Iterator<Item = &Path> {
    let prefix = directory
        .parent()
        .filter(|_| directory.file_name().is_some_and(|name| name == "bin"));
    std::iter::once(directory)
        .chain(prefix)
        .chain(libexec_prefix(directory))
}

pub fn installed_toolchain_root(executable: &Path) -> io::Result<Option<&Path>> {
    for root in executable.parent().into_iter().flat_map(registration_roots) {
        match std::fs::metadata(root.join(REGISTRATION)) {
            Ok(metadata) if metadata.is_file() => return Ok(Some(root)),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

pub fn prepared_directory(root: &Path) -> std::path::PathBuf {
    root.join(PACKAGES).join("prepared")
}
