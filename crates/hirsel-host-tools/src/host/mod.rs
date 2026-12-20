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

use std::ffi::OsStr;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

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

pub fn find_program(program: &Path, search: &OsStr) -> io::Result<PathBuf> {
    find_program_path(program, search)?.canonicalize()
}

fn find_program_path(program: &Path, search: &OsStr) -> io::Result<PathBuf> {
    if program.components().count() > 1 || program.is_absolute() {
        return std::path::absolute(program);
    }
    std::env::split_paths(search)
        .map(|directory| directory.join(program))
        .find(|candidate| {
            candidate.is_file()
                && candidate
                    .metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
        })
        .map(std::path::absolute)
        .transpose()?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("program {} is not on PATH", program.display()),
            )
        })
}
