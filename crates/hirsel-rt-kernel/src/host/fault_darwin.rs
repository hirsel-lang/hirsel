/// Fault signals raised by touching an inaccessible stack page on Darwin/iOS.
pub(crate) const FAULT_SIGNALS: [libc::c_int; 2] = [libc::SIGSEGV, libc::SIGBUS];

/// The highest signal number the kernel keeps in a `sigaction` mask (`_NSIG - 1`).
pub(crate) const MAX_SIGNAL: libc::c_int = 31;

/// The other signals a fault or a trap in loaded code raises (PACK-9).
pub(crate) const CODE_SIGNALS: [libc::c_int; 3] = [libc::SIGILL, libc::SIGTRAP, libc::SIGFPE];

/// Distinguish synchronous kernel faults from software-raised signals on Darwin.
pub(crate) fn is_hardware_fault(signal: libc::c_int, info: *const libc::siginfo_t) -> bool {
    if info.is_null() {
        return false;
    }
    // Darwin `<sys/signal.h>`: SEGV_NOOP=0, SEGV_MAPERR=1, SEGV_ACCERR=2;
    // BUS_NOOP=0, BUS_ADRALN=1, BUS_ADRERR=2, BUS_OBJERR=3.
    const SEGV_MAPERR: libc::c_int = 1;
    const SEGV_ACCERR: libc::c_int = 2;
    const BUS_ADRALN: libc::c_int = 1;
    const BUS_ADRERR: libc::c_int = 2;
    const BUS_OBJERR: libc::c_int = 3;
    // SAFETY: kernel delivers a live siginfo_t under SA_SIGINFO.
    let code = unsafe { (*info).si_code };
    match signal {
        libc::SIGSEGV => matches!(code, SEGV_MAPERR | SEGV_ACCERR),
        libc::SIGBUS => matches!(code, BUS_ADRALN | BUS_ADRERR | BUS_OBJERR),
        // The kernel gives each of these a positive code; a raised one has zero.
        libc::SIGILL | libc::SIGTRAP | libc::SIGFPE => code > 0,
        _ => false,
    }
}
