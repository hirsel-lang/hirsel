#[inline(always)]
pub(crate) fn stack_pointer() -> usize {
    let sp: usize;
    // SAFETY: sample only this thread's stack register without touching memory.
    unsafe {
        #[cfg(target_arch = "x86_64")]
        std::arch::asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags));
        #[cfg(target_arch = "aarch64")]
        std::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack, preserves_flags));
    }
    sp
}

#[cfg(target_os = "linux")]
pub(crate) fn stack_bounds() -> Option<(usize, usize)> {
    // SAFETY: initialize the calling thread's attributes, read and destroy once.
    unsafe {
        let mut attr = std::mem::MaybeUninit::uninit();
        if libc::pthread_getattr_np(libc::pthread_self(), attr.as_mut_ptr()) != 0 {
            return None;
        }
        let mut attr = attr.assume_init();
        let mut low = std::ptr::null_mut();
        let mut len = 0;
        let result = libc::pthread_attr_getstack(&attr, &mut low, &mut len);
        libc::pthread_attr_destroy(&mut attr);
        (result == 0).then_some((low.addr(), low.addr().checked_add(len)?))
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn stack_bounds() -> Option<(usize, usize)> {
    // SAFETY: both queries use the current thread.
    unsafe {
        let thread = libc::pthread_self();
        let high = libc::pthread_get_stackaddr_np(thread).addr();
        Some((
            high.checked_sub(libc::pthread_get_stacksize_np(thread))?,
            high,
        ))
    }
}
