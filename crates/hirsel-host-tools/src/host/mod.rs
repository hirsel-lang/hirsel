#[cfg(target_os = "macos")]
mod darwin;
#[cfg(target_os = "linux")]
mod linux;
mod publish;
#[cfg(target_os = "macos")]
pub use darwin::*;
#[cfg(target_os = "linux")]
pub use linux::*;
pub use publish::{durable_publish, durable_publish_new, sync_dir};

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

pub fn monotonic_ns() -> io::Result<u64> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime writes one timespec to this pointer.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64)
}
