use super::*;

/// Maximum discardable bytes whose park-time trim may be deferred process-wide.
/// Fits inside PACK-18 G8a's 64 MiB growth budget alongside 50,000 parked Units
/// even if measured before `RELEASE_DELAY_MS` expires.
pub const DEFERRED_TRIM_CAP_BYTES: usize = 16 << 20;

/// Process-wide count of discardable bytes currently deferred by parked heaps.
static DEFERRED_TRIM_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Current process-wide deferred discardable bytes held by parked heaps.
pub fn deferred_trim_bytes() -> usize {
    DEFERRED_TRIM_BYTES.load(Ordering::Acquire)
}

pub fn has_retaining() -> bool {
    crate::shards::retaining()
        || returns::orphaned_pending()
        || RETAINING_HEAPS.load(Ordering::Relaxed) != 0
}

/// Return every retained slab's and dedicated page's native pages to the
/// host. A worker calls this after an `idle_wait` that found nothing, or
/// before it parks without a poller.
#[cfg_attr(hirsel_runtime_size, optimize(size))]
pub fn purge() {
    returns::purge();
    if RETAINING_HEAPS.load(Ordering::Relaxed) != 0 {
        let heaps = std::mem::take(
            &mut *RETAINING
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        RETAINING_HEAPS.fetch_sub(heaps.len(), Ordering::Relaxed);
        // Returns list the heap while holding its page cache, so release
        // the list lock before taking any cache lock.
        for heap in heaps {
            let mut cache = heap
                .cache()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.listed = false;
            cache.purge_slabs();
            heap.cached_slabs.store(0, Ordering::Relaxed);
            while let Some(oldest) = cache.dedicated.remove_oldest() {
                cache.dedicated.purge(oldest);
            }
        }
    }
    crate::shards::purge().unwrap_or_else(|_| host_memory());
}

impl Heap {
    /// Release any deferred-trim byte reservation held by this heap.
    ///
    /// # Safety
    /// The caller has exclusive custody of this heap (or owns it during drop).
    #[inline]
    pub unsafe fn cancel_deferred_trim(&self) {
        self.deferred_trim_due.set(None);
        let held = self.deferred_trim.replace(0);
        if held != 0 {
            let prev = DEFERRED_TRIM_BYTES.fetch_sub(held, Ordering::AcqRel);
            debug_assert!(prev >= held, "deferred trim byte counter underflow");
        }
    }

    /// Monotonic deadline (ns) at which a parked custodian must execute a
    /// deferred trim, if one is currently armed for this heap.
    #[inline]
    pub fn deferred_trim_due(&self) -> Option<u64> {
        self.deferred_trim_due.get()
    }

    /// Decide at park time whether to trim now or defer under the process-wide
    /// [`DEFERRED_TRIM_CAP_BYTES`] budget.
    ///
    /// Returns `Some(release_ns)` when discardable bytes were reserved under
    /// the cap and the caller must arm a park deadline no later than
    /// `release_ns`; returns `None` when there was nothing to trim or the heap
    /// was trimmed immediately because adding its pending bytes would exceed
    /// the cap.
    ///
    /// # Safety
    /// The caller has exclusive context custody. The heap is open.
    #[inline]
    pub unsafe fn park_trim(&self) -> Option<u64> {
        // SAFETY: caller has exclusive custody of the open heap.
        unsafe {
            if !self.pending() {
                self.cancel_deferred_trim();
                return None;
            }
            self.park_trim_slow()
        }
    }

    /// Complete a deferred park-time trim on wake: trim once if the deadline
    /// expired, otherwise release the reservation and keep hot pages resident.
    ///
    /// # Safety
    /// The caller has exclusive context custody. The heap is open.
    #[inline]
    pub unsafe fn finish_park_trim(&self) {
        if let Some(due) = self.deferred_trim_due.get() {
            // SAFETY: caller has exclusive custody of the open heap.
            unsafe {
                if crate::tasks::clock::HostDeadline::expired(due) {
                    self.trim();
                } else {
                    self.cancel_deferred_trim();
                }
            }
        }
    }

    /// Complete a deferred park-time trim against an already-sampled monotonic timestamp.
    ///
    /// # Safety
    /// The caller has exclusive context custody. The heap is open.
    #[inline]
    pub unsafe fn finish_park_trim_at(&self, now: u64) {
        if let Some(due) = self.deferred_trim_due.get() {
            // SAFETY: caller has exclusive custody of the open heap.
            unsafe {
                if crate::tasks::clock::HostDeadline::expired_at(due, now) {
                    self.trim();
                } else {
                    self.cancel_deferred_trim();
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    unsafe fn park_trim_slow(&self) -> Option<u64> {
        // SAFETY: caller has exclusive custody of the open heap.
        unsafe {
            self.cancel_deferred_trim();
            self.collect_returns();
            let bytes = self.pending_discardable_bytes();
            if bytes == 0 {
                self.clear_noop_pending();
                return None;
            }
            if bytes <= DEFERRED_TRIM_CAP_BYTES
                && DEFERRED_TRIM_BYTES
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                        used.checked_add(bytes)
                            .filter(|&next| next <= DEFERRED_TRIM_CAP_BYTES)
                    })
                    .is_ok()
            {
                let due = crate::tasks::clock::turn_monotonic_ns()
                    .saturating_add(RELEASE_DELAY_MS as u64 * 1_000_000);
                self.deferred_trim.set(bytes);
                self.deferred_trim_due.set(Some(due));
                return Some(due);
            }
            self.trim();
            None
        }
    }

    /// Upper bound on native-page bytes `trim()` can currently discard, pruning
    /// listed pages that currently have nothing discardable (and arming their
    /// `slots.watch` threshold so `release_slow` re-lists them as soon as a
    /// native page can be freed again).
    /// # Safety
    /// Caller has exclusive custody of the open heap and already collected returns.
    unsafe fn pending_discardable_bytes(&self) -> usize {
        let mut local = Local(self);
        let Some(state) = local.pages() else {
            return 0;
        };
        let native = page_bytes();
        let mut total = 0usize;
        let mut i = 0usize;
        while i < state.listed.len() {
            let page = state.listed[i];
            // SAFETY: every listed page is a live slab owned by this heap.
            let bytes = unsafe { release::discardable_bytes(page, native) };
            if bytes == 0 {
                state.listed.swap_remove(i);
                // SAFETY: custodian owns both the removed page and any moved entry.
                unsafe {
                    if let Some(&moved) = state.listed.get(i) {
                        (*moved.as_ref().spread.get()).listed = NonZeroUsize::new(i + 1);
                    }
                    let spread = &mut *page.as_ref().spread.get();
                    spread.listed = None;
                    if spread.spread {
                        let slots = &mut *page.as_ref().slots.get();
                        slots.watch =
                            release::watch_for_spread(slots.bump, Page::class(page).stride, native);
                    }
                }
            } else {
                total = total.saturating_add(bytes);
                i += 1;
            }
        }
        if crate::unit::untied() {
            for head in state.heads.as_flattened() {
                if let Some(page) = *head {
                    // SAFETY: every head is a live slab owned by this heap.
                    unsafe {
                        let slots = &*page.as_ref().slots.get();
                        if slots.live == 0 {
                            let spread = &*page.as_ref().spread.get();
                            if spread.listed.is_some() {
                                // Non-header pages were already counted in `state.listed`.
                                total = total.saturating_add(native);
                            } else {
                                let pages = (spread.touched as usize)
                                    .div_ceil(native)
                                    .clamp(1, SLAB / native);
                                let discarded = (slots.discarded.count_ones() as usize)
                                    .min(pages.saturating_sub(1));
                                total =
                                    total.saturating_add(pages.saturating_sub(discarded) * native);
                            }
                        }
                    }
                }
            }
            let slabs = self.cached_slabs.load(Ordering::Relaxed);
            total = total.saturating_add(slabs.saturating_mul(SLAB));
        }
        total
    }

    /// Clear listed entries that have no discardable native pages without
    /// issuing any discard syscalls.
    /// # Safety
    /// Caller has exclusive custody of the open heap.
    unsafe fn clear_noop_pending(&self) {
        self.pending.set(false);
        let mut local = Local(self);
        if let Some(state) = local.pages() {
            for page in state.listed.drain(..) {
                // SAFETY: every listed page is a live slab owned by this heap.
                unsafe { (*page.as_ref().spread.get()).listed = None };
            }
        }
    }

    /// Collect foreign returns and discard native pages holding no live slot.
    ///
    /// # Safety
    /// The caller has exclusive context custody. The heap is open.
    #[cold]
    #[inline(never)]
    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    pub unsafe fn trim(&self) {
        // SAFETY: the dispatcher owns this heap throughout the trim.
        unsafe {
            self.cancel_deferred_trim();
            self.collect_returns();
        }
        let mut local = Local(self);
        self.pending.set(false);
        let Some(state) = local.pages() else {
            return;
        };
        // Untied units trim via the park-time deferred-bytes cap / deadline
        // rather than the tied worker's idle purge.
        if crate::unit::untied() {
            let native = page_bytes();
            for kind in 0..NATIVE_KINDS {
                for bin in 0..SLAB_BINS {
                    // SAFETY: an empty head has no outstanding slots, including
                    // foreign returns. Detach it from both lists before disposal.
                    unsafe {
                        if let Some(page) = state.heads[kind][bin]
                            && (*page.as_ref().slots.get()).live == 0
                        {
                            let touched =
                                ((*page.as_ref().spread.get()).touched as usize).min(SLAB);
                            release::unlist(state, page);
                            state.unlink(page, Page::class(page));
                            if touched > native {
                                let bytes = (touched - native).next_multiple_of(native);
                                release::discard(page.as_ptr().addr() + native, bytes);
                            }
                            Page::dispose(page);
                        }
                    }
                }
            }
            if self.cached_slabs.load(Ordering::Relaxed) != 0
                && let Some(cache) = self.cache.get()
            {
                cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .purge_slabs();
                self.cached_slabs.store(0, Ordering::Relaxed);
            }
        }
        let mut listed = std::mem::take(&mut state.listed);
        for page in listed.drain(..) {
            // SAFETY: listed pages are live slab pages owned by this heap;
            // close empties the list before destroying any of them.
            unsafe { trim_page(page) };
        }
        state.listed = listed;
    }

    /// Return attached size-class spares when the worker releases its idle caches.
    ///
    /// # Safety
    /// The caller has exclusive context custody. The heap is open.
    pub unsafe fn release_spares(&self) {
        // SAFETY: only this custodian consumes returns or changes the head lists.
        unsafe { self.collect_returns() };
        let mut local = Local(self);
        let Some(state) = local.pages() else {
            return;
        };
        for kind in 0..NATIVE_KINDS {
            for bin in 0..SLAB_BINS {
                // SAFETY: an empty head has no outstanding slots, including
                // foreign returns. Detach it from both lists before disposal.
                unsafe {
                    if let Some(page) = state.heads[kind][bin]
                        && (*page.as_ref().slots.get()).live == 0
                    {
                        release::unlist(state, page);
                        state.unlink(page, Page::class(page));
                        Page::dispose(page);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "deferred_trim_tests.rs"]
mod deferred_trim_tests;
