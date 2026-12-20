//! Darwin: kernel resource caps for `Service::compile`, and fail-closed
//! `Unavailable` for `check_library` because XNU does not enforce `RLIMIT_DATA`
//! or `RLIMIT_AS` against `mmap`/`libmalloc` and public Darwin APIs provide no
//! unprivileged OS-level aggregate memory cap (`registry.md` §2).
//! Uses only standard POSIX/libc symbols so `darwin-import-law` stays clean.

use super::ConfinementSpec;
use std::convert::Infallible;
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Resolve `path` via `O_EVTONLY` + `F_GETPATH` so `realpath$DARWIN_EXTSN`
/// stays out of the Darwin runtime archives.
pub(crate) fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(libc::O_EVTONLY | libc::O_NONBLOCK)
        .open(path)?;
    let mut buffer = [0u8; libc::MAXPATHLEN as usize];
    // SAFETY: `file` is open and F_GETPATH writes at most MAXPATHLEN bytes, NUL included.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let resolved = std::ffi::CStr::from_bytes_until_nul(&buffer)
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    Ok(std::ffi::OsStr::from_bytes(resolved.to_bytes()).into())
}

#[cfg(test)]
pub(crate) fn missing_confinement() -> Option<&'static str> {
    Some("macOS host cannot enforce OS aggregate memory cap")
}

#[cfg(test)]
pub(crate) fn disable_cgroup_for_test(_disable: bool) {}

/// Darwin has no CPU affinity, so it cannot hold `command` to one CPU.
#[cfg(test)]
pub(crate) fn on_one_cpu(_command: &mut Command) -> bool {
    false
}

/// Darwin cannot seal a worker, so it has no use for no_new_privs.
#[cfg(test)]
pub(crate) fn without_new_privs(_command: &mut Command) -> bool {
    false
}

/// Darwin has no seccomp filters.
#[cfg(test)]
pub(crate) fn seccomp_filters(_pid: u32) -> Option<u32> {
    None
}

fn limit(resource: libc::c_int, soft: u64, hard: u64) -> io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: soft,
        rlim_max: hard,
    };
    // SAFETY: setrlimit reads one initialized record.
    if unsafe { libc::setrlimit(resource, &limit) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Run in the worker between `fork` and `exec`: `cpu` seconds of processor time, no
/// file longer than `file` bytes, no core dump, limit signals fatal even if ignored.
pub(crate) fn confine(cpu: u64, file: u64) -> io::Result<()> {
    limit(libc::RLIMIT_CPU, cpu, cpu.saturating_add(1))?;
    limit(libc::RLIMIT_CORE, 0, 0)?;
    // SAFETY: signal is async-signal-safe and reads only its arguments.
    unsafe {
        libc::signal(libc::SIGXCPU, libc::SIG_DFL);
        libc::signal(libc::SIGXFSZ, libc::SIG_DFL);
    }
    limit(libc::RLIMIT_FSIZE, file, file)
}

/// Prepared Darwin confinement for a `check_library` worker.
///
/// Uninhabited because macOS cannot enforce an OS aggregate memory cap without
/// disallowed private APIs (`registry.md` §2); `prepare` always fails closed
/// before spawning.
pub(crate) struct Confinement {
    _uninhabited: Infallible,
}

impl Confinement {
    pub(crate) fn prepare(spec: &ConfinementSpec<'_>) -> io::Result<Self> {
        let _ = spec.memory_bytes;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "macOS host cannot enforce OS aggregate memory cap",
        ))
    }

    pub(crate) fn command(&self, _worker_arg: &str, _extra: &[&str]) -> Command {
        match self._uninhabited {}
    }

    pub(crate) fn memory_limit_hit(&self) -> bool {
        match self._uninhabited {}
    }
}

/// A guest evaluate worker keeps the PACK-3 rlimits, so evaluation stays
/// available on a host without an OS aggregate memory cap.
pub(crate) const CONFINES_GUEST: bool = false;
pub(crate) fn seal_worker() -> std::io::Result<()> {
    Err(std::io::Error::other("compiler confinement unavailable"))
}
