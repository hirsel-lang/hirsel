#[cfg(target_os = "macos")]
mod darwin;
#[cfg(target_os = "linux")]
mod linux;
pub(crate) mod release_stack;
#[cfg(target_os = "macos")]
pub(crate) use darwin::{BASH_STARTUP, HOST, exec_command, tagged_provenance};
#[cfg(target_os = "linux")]
pub(crate) use linux::{BASH_STARTUP, HOST, exec_command, tagged_provenance};
