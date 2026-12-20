//! What a worker process does to itself before it runs, per host.
use std::path::Path;

#[cfg(target_os = "macos")]
mod darwin;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
pub(crate) use darwin::*;
#[cfg(target_os = "linux")]
pub(crate) use linux::*;

// Both ignored dispositions and the spawning thread's mask survive exec.
fn reset_limit_signals() -> std::io::Result<()> {
    // SAFETY: async-signal-safe operations on a local set in the forked child.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for sig in [libc::SIGXCPU, libc::SIGXFSZ] {
            libc::sigaddset(&mut set, sig);
            if libc::signal(sig, libc::SIG_DFL) == libc::SIG_ERR {
                return Err(std::io::Error::last_os_error());
            }
        }
        let rc = libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
        if rc != 0 {
            return Err(std::io::Error::from_raw_os_error(rc));
        }
    }
    Ok(())
}

/// Inputs to OS-level confinement for a `check_library` worker (`registry.md` §2).
pub(crate) struct ConfinementSpec<'a> {
    pub(crate) worker: &'a Path,
    pub(crate) scratch: &'a Path,
    pub(crate) cpu_seconds: u64,
    pub(crate) memory_bytes: u64,
    pub(crate) file_bytes: u64,
}
