#[cfg(any(test, target_os = "macos"))]
pub(crate) mod executable;
#[cfg(target_os = "linux")]
#[path = "linux/spawn.rs"]
pub mod spawn;
#[cfg(target_os = "macos")]
#[path = "darwin/spawn.rs"]
pub mod spawn;
pub mod wsl_storage;

#[cfg(all(test, target_os = "linux"))]
#[path = "linux/mod.rs"]
pub mod fixtures;
#[cfg(all(test, target_os = "macos"))]
#[path = "darwin/mod.rs"]
pub mod fixtures;

/// Linux's fd path is short. A Darwin runtime directory can fill sun_path
/// by itself, so name only the leaf on a thread rooted at the held directory.
pub fn with_socket_path<T: Send>(
    directory: &std::fs::File,
    leaf: &std::path::Path,
    operation: impl FnOnce(&std::path::Path) -> std::io::Result<T> + Send,
) -> std::io::Result<T> {
    let path = hirsel_host_tools::fd_path(directory)?.join(leaf);
    #[cfg(target_os = "macos")]
    if std::os::unix::net::SocketAddr::from_pathname(&path).is_err() {
        use std::os::fd::AsFd;
        return hirsel_core_net::unix::in_directory(directory.as_fd(), || operation(leaf));
    }
    operation(&path)
}

pub(crate) fn connect_socket(
    directory: &std::path::Path,
    name: &str,
) -> std::io::Result<std::os::unix::net::UnixStream> {
    let dir = std::fs::File::open(directory)?;
    with_socket_path(&dir, std::path::Path::new(name), |socket| {
        std::os::unix::net::UnixStream::connect(socket)
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn workload_delegation(member: &std::path::Path) -> Option<&std::path::Path> {
    use std::os::fd::AsRawFd;
    if member.file_name()? != "hirsel-launcher" {
        return None;
    }
    let unit = member.parent()?;
    let directory = std::fs::File::open(unit).ok()?;
    let mut value = 0u8;
    // SAFETY: the live directory descriptor and the one-byte output outlive the call.
    let n = unsafe {
        libc::fgetxattr(
            directory.as_raw_fd(),
            c"user.delegate".as_ptr(),
            (&raw mut value).cast(),
            1,
        )
    };
    if n != 1 || value != b'1' {
        return None;
    }
    Some(unit)
}

#[cfg(target_os = "macos")]
pub(crate) fn workload_delegation(_: &std::path::Path) -> Option<&std::path::Path> {
    None
}

#[cfg(target_os = "linux")]
pub(crate) fn current_boot_id() -> std::io::Result<Option<String>> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "empty kernel boot_id",
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn current_boot_id() -> std::io::Result<Option<String>> {
    Ok(None)
}

#[cfg(target_os = "linux")]
pub fn kill_with_parent(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: prctl with PR_SET_PDEATHSIG reads one integer signal argument and is
    // async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
pub fn kill_with_parent(_: &mut std::process::Command) {}

/// A Darwin kill reaches the child session's process group. On Linux the
/// pidfd pins only the leader, so descendant custody needs a cgroup.
pub(crate) const KILL_INCLUDES_GROUP: bool = cfg!(target_os = "macos");

#[cfg(target_os = "macos")]
pub(crate) const INSTALLED_LINKER_LIBRARY: Option<&str> =
    Some(hirsel_pkg::bundled::DARWIN_LLVM_LIBRARY);
#[cfg(not(target_os = "macos"))]
pub(crate) const INSTALLED_LINKER_LIBRARY: Option<&str> = None;

pub(crate) fn assembly_memory_stats() -> String {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}
