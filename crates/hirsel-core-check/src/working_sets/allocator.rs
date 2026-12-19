#[cfg(feature = "mimalloc")]
pub use mimalloc::MiMalloc;
#[cfg(feature = "mimalloc")]
unsafe extern "C" {
    fn mi_option_set(option: libc::c_int, value: libc::c_long);
}

/// `mi_option_page_commit_on_demand` (mimalloc v3 `mimalloc.h`).
#[cfg(feature = "mimalloc")]
const PAGE_COMMIT_ON_DEMAND: libc::c_int = 40;

/// Make the memory limit count what the process holds. Call it first in
/// `main`, before any other thread starts.
///
/// Linux `RLIMIT_DATA` counts every writable page, touched or not, and
/// mimalloc commits a whole page (up to 4 MiB) when opening one. Enabling
/// on-demand commit keeps the count near resident memory. mimalloc reads its
/// options before `main`, so this sets the option rather than its default. On
/// Linux, freed memory also stops counting (`host::limit_region`).
pub fn configure_allocator() {
    #[cfg(feature = "mimalloc")]
    // SAFETY: no other thread exists yet; setting an option does not allocate.
    unsafe {
        mi_option_set(PAGE_COMMIT_ON_DEMAND, 1)
    };
    #[cfg(feature = "mimalloc")]
    crate::host::limit_region();
    #[cfg(feature = "mimalloc")]
    hirsel_rt_kernel::units::set_allocator_collect_hook(hirsel_working_sets::collect_allocator);
}
