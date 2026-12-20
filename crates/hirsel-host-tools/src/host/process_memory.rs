//! A supervised process's resident memory.

/// Process `pid`'s resident set in bytes (`/proc/{pid}/statm`), or `None` if unavailable.
#[cfg(target_os = "linux")]
pub fn process_resident_bytes(pid: u32) -> Option<u64> {
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let pages = statm.split_ascii_whitespace().nth(1)?.parse::<u64>().ok()?;
    // SAFETY: sysconf reads a constant.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    (page > 0).then(|| pages * page as u64)
}

/// Process `pid`'s resident set in bytes (`proc_pid_rusage`'s `ri_resident_size`).
#[cfg(target_os = "macos")]
pub fn process_resident_bytes(pid: u32) -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::uninit();
    // SAFETY: RUSAGE_INFO_V4 writes one rusage_info_v4 into the buffer.
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid as libc::c_int,
            libc::RUSAGE_INFO_V4,
            usage.as_mut_ptr().cast(),
        )
    };
    // SAFETY: the call succeeded, so the whole struct is written.
    (rc == 0).then(|| unsafe { usage.assume_init() }.ri_resident_size)
}
