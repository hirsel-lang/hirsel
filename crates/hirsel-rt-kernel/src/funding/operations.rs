use crate::limit::Capacity;
/// The scheduler and diagnostic owners that observe this funding domain.
pub trait Operations: Sync {
    #[cfg(feature = "prof")]
    fn exit_scope(&self, _slot: usize, _available: u64) {}
    #[cfg(any(
        feature = "unit-check",
        feature = "charge-observation",
        feature = "prof"
    ))]
    fn object_allocated(
        &self,
        _pointer: *const u8,
        _bytes: usize,
        #[cfg(feature = "prof")] _cell: bool,
    ) {
    }
    #[cfg(any(
        feature = "unit-check",
        feature = "charge-observation",
        feature = "prof"
    ))]
    fn object_freed(
        &self,
        _pointer: *const u8,
        #[cfg(feature = "prof")] _bytes: usize,
        #[cfg(feature = "prof")] _profiled: bool,
    ) {
    }
    #[cfg(any(
        feature = "unit-check",
        feature = "charge-observation",
        feature = "prof"
    ))]
    fn region_refill(
        &self,
        _region: &crate::region::Region,
        #[cfg(feature = "prof")] _pointer: *const u8,
        _bytes: usize,
    ) {
    }
    #[cfg(feature = "prof")]
    fn region_suspend(&self, _region: &crate::region::Region) {}
    #[cfg(feature = "prof")]
    fn region_resume(&self, _address: usize) {}
    #[cfg(feature = "prof")]
    fn region_free(&self, _pointer: *const u8, _bytes: usize) {}
    fn refused(&self, requested: u64, available: u64) -> Capacity;
    fn record_refund(&self, owner: u64, amount: u64);
    fn poll_after_refund(&self);
    /// Fast path when the caller already holds the running `Task` pointer
    /// (avoiding redundant non-inlined TLS lookups).
    /// # Safety
    /// `task` is null or the currently executing `tasks::Task` pointer.
    unsafe fn record_refund_with_task(&self, task: *mut (), owner: u64, amount: u64) {
        let _ = task;
        self.record_refund(owner, amount);
    }
    /// # Safety
    /// `task` is null or the currently executing `tasks::Task` pointer.
    unsafe fn poll_after_refund_with_task(&self, task: *mut ()) {
        let _ = task;
        self.poll_after_refund();
    }
    #[cfg(feature = "record")]
    fn before_commit(&self) {}
    #[cfg(any(
        feature = "prof",
        feature = "charge-observation",
        feature = "unit-check"
    ))]
    fn slot(&self, _slot: usize, _available: u64) {}
    #[cfg(any(
        feature = "prof",
        feature = "charge-observation",
        feature = "unit-check"
    ))]
    fn forward(&self, _original: usize, _winner: usize) {}
    #[cfg(any(feature = "unit-check", feature = "charge-observation"))]
    fn sample(&self) {}
    #[cfg(feature = "testing")]
    fn bound_depth(&self) -> usize {
        0
    }
}
