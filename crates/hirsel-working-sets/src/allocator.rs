#[cfg(feature = "mimalloc")]
unsafe extern "C" {
    fn mi_collect(force: bool);
}

/// Collect the calling thread's mimalloc heap.
#[cfg(feature = "mimalloc")]
pub fn collect_allocator(force: bool) {
    // SAFETY: mimalloc can collect the calling thread's heap at any time.
    unsafe {
        mi_collect(force);
    }
}

/// Return the allocator's free pages to the system, as an idle server does.
pub fn release_unused_pages() {
    #[cfg(feature = "mimalloc")]
    collect_allocator(true);
}
