#[cfg(any(test, target_os = "macos"))]
pub(crate) mod executable;
#[cfg(target_os = "linux")]
#[path = "linux/spawn.rs"]
pub mod spawn;
#[cfg(target_os = "macos")]
#[path = "darwin/spawn.rs"]
pub mod spawn;

#[cfg(all(test, target_os = "linux"))]
#[path = "linux/mod.rs"]
pub mod fixtures;
#[cfg(all(test, target_os = "macos"))]
#[path = "darwin/mod.rs"]
pub mod fixtures;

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
