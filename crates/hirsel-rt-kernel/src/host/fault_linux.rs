/// Fault signals raised by touching an inaccessible stack page on Linux.
pub(crate) const FAULT_SIGNALS: [libc::c_int; 1] = [libc::SIGSEGV];

/// The highest signal number the kernel keeps in a `sigaction` mask (`_NSIG - 1`).
pub(crate) const MAX_SIGNAL: libc::c_int = 64;

/// The other signals a fault or a trap in loaded code raises (PACK-9).
pub(crate) const CODE_SIGNALS: [libc::c_int; 4] =
    [libc::SIGILL, libc::SIGTRAP, libc::SIGBUS, libc::SIGFPE];

/// Distinguish synchronous kernel faults (`si_code > 0`) from software-raised
/// signals (`si_code <= 0`: `SI_USER`, `SI_QUEUE`, `SI_TKILL`) on Linux.
pub(crate) fn is_hardware_fault(_signal: libc::c_int, info: *const libc::siginfo_t) -> bool {
    if info.is_null() {
        return false;
    }
    // SAFETY: kernel delivers a live siginfo_t under SA_SIGINFO.
    unsafe { (*info).si_code > 0 }
}
