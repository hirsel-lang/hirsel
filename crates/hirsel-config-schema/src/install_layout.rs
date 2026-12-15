pub const PACKAGES: &str = "core-packages";
pub const COMPUTE: &str = "compute";
pub const LINK_KIT: &str = "link/kit";
pub const LIBEXEC: &str = "libexec/hirsel";
/// The record of the release an installed toolchain root holds.
pub const BUILD_RECORD: &str = "hirsel-build.json";

pub fn under(path: &str, directory: &str) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|suffix| suffix.starts_with('/'))
}
