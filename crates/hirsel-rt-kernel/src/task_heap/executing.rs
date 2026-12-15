//! Heap access through the executing task's custody and allocation observers.
pub(crate) mod custody;
pub mod idle;
use crate::{Context, task_heap::Heap};
pub(crate) use idle::idle_wait;
use std::{ptr::NonNull, sync::Arc};

#[cfg(any(
    feature = "prof",
    feature = "unit-check",
    feature = "charge-observation"
))]
struct HeapObservation;
#[cfg(any(
    feature = "prof",
    feature = "unit-check",
    feature = "charge-observation"
))]
impl super::Observation for HeapObservation {
    fn allocated(&self, _pointer: NonNull<u8>, _bytes: usize) {
        #[cfg(feature = "allocation-count")]
        crate::allocation_count::allocated();
        crate::backing_observation::observe!(allocate, _pointer.as_ptr(), _bytes, TaskHeap);
    }
    fn resized(&self, _pointer: NonNull<u8>, #[cfg(feature = "prof")] _old: usize, _bytes: usize) {
        crate::backing_observation::observe!(resize, _pointer.as_ptr(), _old, _bytes);
    }
    fn freed(&self, _pointer: NonNull<u8>, #[cfg(feature = "prof")] _bytes: usize) {
        crate::backing_observation::observe!(free, _pointer.as_ptr(), _bytes);
    }
}

pub fn new_heap() -> Arc<Heap> {
    Arc::new(Heap::new(
        custody::current(),
        #[cfg(any(
            feature = "prof",
            feature = "unit-check",
            feature = "charge-observation"
        ))]
        &HeapObservation,
    ))
}

/// Allocator custody for helper turns in one Place. A heap can still have
/// live slots when its turn ends. Those slots pin their pages and payers.
pub(crate) struct HelperHeaps(std::sync::Mutex<Vec<Arc<Heap>>>);

impl HelperHeaps {
    pub(crate) const fn new() -> Self {
        Self(std::sync::Mutex::new(Vec::new()))
    }

    /// # Safety
    /// All task contexts must detach from the heap before the turn returns.
    pub(crate) unsafe fn with_heap<T>(
        &self,
        workers: usize,
        turn: impl FnOnce(&Arc<Heap>) -> T,
    ) -> T {
        let (entry, expired) = {
            let mut stock = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if stock.iter().any(|h| h.deferred_trim_due().is_some()) {
                let now = crate::tasks::clock::monotonic_ns();
                let mut expired = Vec::new();
                let mut i = 0;
                while i < stock.len() {
                    if stock[i].deferred_trim_due().is_some_and(|due| now >= due) {
                        expired.push(stock.swap_remove(i));
                    } else {
                        i += 1;
                    }
                }
                // Pop the stocked heap with the latest deferred-trim deadline
                // first so every remaining deferred heap stays bounded by a
                // parked helper's armed trim timer.
                let best = stock
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, h)| h.deferred_trim_due().map(|due| (idx, due)))
                    .max_by_key(|&(_, due)| due)
                    .map(|(idx, _)| idx);
                let entry = match best {
                    Some(idx) => Some(stock.swap_remove(idx)),
                    None => stock.pop(),
                };
                (entry, expired)
            } else {
                (stock.pop(), Vec::new())
            }
        };
        let mut expired = expired.into_iter();
        let heap = if let Some(heap) = entry {
            // SAFETY: popped from stock; this turn holds exclusive custody.
            unsafe { heap.cancel_deferred_trim() };
            heap
        } else if let Some(heap) = expired.next() {
            // SAFETY: popped from stock; deadline expired under exclusive custody.
            unsafe { heap.trim() };
            heap
        } else {
            new_heap()
        };
        for other in expired {
            // SAFETY: popped from stock; deadline expired under exclusive custody.
            unsafe { other.trim() };
            let mut stock = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if stock.len() < workers {
                stock.push(other);
            } else {
                drop(stock);
                // SAFETY: exclusive custody; foreign slots keep their pages.
                unsafe { other.close() };
            }
        }
        let result = turn(&heap);
        if heap.deferred_trim_due().is_none() {
            // SAFETY: the turn detached every context and armed no trim timer.
            unsafe {
                heap.cancel_deferred_trim();
                if heap.pending() {
                    heap.trim();
                }
            }
        }
        let mut stock = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if stock.len() < workers {
            stock.push(heap);
        } else {
            drop(stock);
            // SAFETY: the turn returned custody. Foreign slots keep their pages.
            unsafe { heap.close() };
        }
        result
    }
}

impl Drop for HelperHeaps {
    fn drop(&mut self) {
        for heap in self
            .0
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
        {
            // SAFETY: a stocked heap has no dispatcher.
            unsafe { heap.close() };
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn allocate_buffer(
    context: &Context,
    head: Option<usize>,
    size: usize,
) -> Option<NonNull<u8>> {
    // SAFETY: the issuer owns this context and admitted its file buffer before publication.
    let payload = unsafe {
        crate::host::file_buffers::allocate(
            || (context.heap(), unsafe { context.current.payer() }),
            head,
            size,
        )
    }?;
    #[cfg(all(
        feature = "allocation-count",
        not(any(
            feature = "unit-check",
            feature = "charge-observation",
            feature = "prof"
        ))
    ))]
    crate::allocation_count::allocated();
    Some(payload)
}
/// Only Linux backs a file buffer from the file ring's registered range.
#[cfg(not(target_os = "linux"))]
pub(crate) fn allocate_buffer(_: &Context, _: Option<usize>, _: usize) -> Option<NonNull<u8>> {
    None
}
