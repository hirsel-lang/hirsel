/// Whether `pid` has exited but is not yet reaped; `None` when no such process exists.
pub(crate) fn zombie(pid: u32) -> Option<bool> {
    // proc_pidinfo gives the BSD status (SZOMB 5), and refuses a zombie on some releases,
    // which reads as a zombie here.
    const SZOMB: u32 = 5;
    let pid = pid as libc::pid_t;
    // SAFETY: signal 0 only probes for the process.
    let exists = unsafe { libc::kill(pid, 0) } == 0
        || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
    if !exists {
        return None;
    }
    // SAFETY: an all-zero proc_bsdinfo is a valid output record; proc_pidinfo fills it.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let read =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    Some(read != size || info.pbi_status == SZOMB)
}
