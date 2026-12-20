#[cfg(target_os = "macos")]
mod darwin;
#[cfg(target_os = "linux")]
mod linux;
mod publish;
#[cfg(target_os = "macos")]
pub use darwin::*;
#[cfg(target_os = "linux")]
pub use linux::*;
pub use publish::{durable_publish, durable_publish_new};

use std::io;
use std::path::Path;

pub fn require_named_compiler(executable: &Path) -> io::Result<()> {
    if !compiler_path_is_named(executable)? {
        return Err(anonymous_compiler());
    }
    Ok(())
}

fn anonymous_compiler() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "compiler was launched from an anonymous file with no install prefix",
    )
}
