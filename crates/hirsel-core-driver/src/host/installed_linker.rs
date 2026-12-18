#[cfg(target_os = "macos")]
pub const INSTALLED_LINKER_LIBRARY: Option<&str> = Some(hirsel_bundled::DARWIN_LLVM_LIBRARY);
#[cfg(not(target_os = "macos"))]
pub const INSTALLED_LINKER_LIBRARY: Option<&str> = None;
