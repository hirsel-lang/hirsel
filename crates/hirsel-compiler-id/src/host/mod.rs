#[cfg(not(target_os = "macos"))]
pub(crate) const COMPILER: [u8; 32] = super::CHECKER_BYTES;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) const COMPILER: [u8; 32] = *include_bytes!(concat!("../../darwin-aarch64.", "digest"));
