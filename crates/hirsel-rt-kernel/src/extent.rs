//! Unit pool and page-cache ownership of slab and extent claims.

use crate::{
    heap::{Mapping, PageSize, SLAB},
    shards::{Slab, Span},
};
use std::{cell::Cell, ptr::NonNull};

/// Cross-worker stock of empty slab and dedicated page claims.
/// # Safety
/// Return only exclusively owned, empty mappings with at least the requested
/// size, alignment and prefix. A returned mapping must cover the complete claim.
pub unsafe trait HeapStock: Sync {
    fn rearm_idle_purge(&self);
    fn take_slab(&self) -> Option<Slab>;
    fn put_slab(&self, slab: Slab);
    fn dispose_slab(&self, slab: Slab);
    fn take_page(&self, granules: usize, align: usize, prefix: usize) -> Option<Extent>;
    fn put_page(&self, page: Extent);
    fn map_range(&self, granules: usize, align: usize, prefix: usize) -> Option<Mapping>;
}

static STOCK: std::sync::OnceLock<fn() -> Option<std::sync::Arc<dyn HeapStock>>> =
    std::sync::OnceLock::new();
pub(crate) fn install_stock(lookup: fn() -> Option<std::sync::Arc<dyn HeapStock>>) {
    let _ = STOCK.set(lookup);
}
pub fn stock() -> Option<std::sync::Arc<dyn HeapStock>> {
    crate::unit::untied()
        .then(|| STOCK.get())
        .flatten()
        .and_then(|lookup| lookup())
}

#[cfg(feature = "unit-check")]
thread_local! {pub static MAP_REQUESTS: Cell<usize> = const { Cell::new(0) };}
#[cold]
pub(crate) fn host_memory<T>() -> T {
    crate::run_stop::stop_static(b"HostMemory")
}

pub(crate) fn reserve_range(granules: usize, align: usize, prefix: usize) -> Option<Mapping> {
    Mapping::reserve(granules, align, prefix, native_page_size(), || {
        #[cfg(feature = "unit-check")]
        MAP_REQUESTS.with(|count| count.set(count.get() + 1));
    })
}

fn map_for_unit(
    memory: Option<&dyn HeapStock>,
    count: usize,
    align: usize,
    prefix: usize,
) -> Option<Mapping> {
    if let Some(memory) = memory {
        memory.map_range(count, align, prefix)
    } else {
        reserve_range(count, align, prefix)
    }
}

pub fn allocate_slab(shard: usize) -> (Slab, NonNull<u8>) {
    if let Err(stop) = crate::worker_fault::room(crate::worker_fault::RUNTIME_ROOM) {
        crate::run_stop::raise(stop);
    }
    let stock = stock();
    let memory = stock.as_deref();
    let slab = memory
        .and_then(|memory| memory.take_slab())
        .or_else(|| Slab::claim(shard, |count| map_for_unit(memory, count, SLAB, 0)).ok());
    drop(stock);
    let slab = slab.unwrap_or_else(host_memory);
    let start = slab.start();
    (slab, start)
}
/// A multi-granule dedicated extent carved from a shard's geometric range.
pub struct Extent {
    span: std::mem::ManuallyDrop<Span>,
    /// `0` when no ownership prefix precedes the payload, or `SLAB` so the
    /// payload stays `SLAB`-aligned with a full leading granule for its prefix.
    prefix: usize,
    /// Payload extent that may have been touched since the last purge.
    used: Cell<usize>,
    /// Starting stride of the last live allocation, before in-place growth.
    born: Cell<usize>,
    /// Whether a live block grew in place since the last purge.
    grown: Cell<bool>,
    reused: Cell<bool>,
}

impl Extent {
    pub(crate) fn start_allocation(&self, stride: usize) {
        self.reused.set(self.born.get() != 0);
        if !self.grown.get() {
            self.born.set(stride);
        }
    }
    pub(crate) fn mark_grown(&self) {
        self.grown.set(true);
    }
    pub(crate) fn retention_key(&self) -> (usize, usize, bool) {
        (self.born.get(), self.used.get(), self.grown.get())
    }

    pub(crate) fn first_use(&self) -> bool {
        !self.reused.get() && !self.grown.get()
    }

    pub(crate) fn split_plain(&self, keep: usize) -> Self {
        assert!(self.prefix == 0 && !self.grown.get() && keep < self.used.get());
        let span = self.span.split_off(keep / SLAB);
        Self {
            span: std::mem::ManuallyDrop::new(span),
            prefix: 0,
            used: Cell::new(self.used.replace(keep) - keep),
            born: self.born.clone(),
            grown: Cell::new(false),
            reused: Cell::new(true),
        }
    }

    pub(crate) fn rejoin(&self, tail: Self) {
        let mut tail = std::mem::ManuallyDrop::new(tail);
        // SAFETY: the two disjoint claims become one. Only the head releases it.
        self.span
            .rejoin(unsafe { std::mem::ManuallyDrop::take(&mut tail.span) });
        self.used.set(self.used.get() + tail.used.get());
        if !self.grown.get() {
            self.born.set(tail.born.get());
        }
    }

    /// # Safety
    /// A positive payload size and a prefix of zero or SLAB describe a valid page.
    pub unsafe fn allocate(
        shard: usize,
        bytes: usize,
        align: usize,
        prefix: usize,
    ) -> (Self, NonNull<u8>) {
        if let Err(stop) = crate::worker_fault::room(crate::worker_fault::RUNTIME_ROOM) {
            crate::run_stop::raise(stop);
        }
        let bytes = bytes
            .checked_next_multiple_of(page_bytes())
            .unwrap_or_else(host_memory);
        let total = bytes.checked_add(prefix).unwrap_or_else(host_memory);
        let granules = total.div_ceil(SLAB);
        let align = align.max(SLAB);
        let stock = stock();
        let memory = stock.as_deref();
        if let Some(extent) = memory.and_then(|memory| memory.take_page(granules, align, prefix)) {
            if extent.granules() == granules {
                extent.born.set(0);
                extent.grown.set(false);
            }
            // SAFETY: `prefix` lies inside the extent.
            let payload = unsafe { extent.span.base().add(prefix) };
            return (extent, payload);
        }
        let span = Span::claim(shard, granules, align, prefix, |count| {
            map_for_unit(memory, count, align, prefix)
        });
        drop(stock);
        let span = span.unwrap_or_else(|_| host_memory());
        // SAFETY: the returned extent covers the requested payload and its prefix.
        let payload = unsafe { span.base().add(prefix) };
        let extent = Self {
            span: std::mem::ManuallyDrop::new(span),
            prefix,
            used: Cell::new(0),
            born: Cell::new(0),
            grown: Cell::new(false),
            reused: Cell::new(false),
        };
        (extent, payload)
    }

    pub(crate) fn granules(&self) -> usize {
        self.span.granules()
    }

    pub fn prefix(&self) -> usize {
        self.prefix
    }

    pub(crate) fn payload_aligned(&self, align: usize) -> bool {
        (self.span.base().addr().get() + self.prefix) & (align - 1) == 0
    }

    /// Whether this empty extent can serve a request for `granules` with this
    /// alignment and prefix: an exact fit, or a reservation born at that size
    /// that grew in place. The second case keeps a repeated growth sequence on
    /// its resident extent; an exact-only match would miss it every time and
    /// claim fresh granules that grow into another extent the stock keeps.
    pub(crate) fn serves(&self, granules: usize, align: usize, prefix: usize) -> bool {
        if self.prefix != prefix || !self.payload_aligned(align) {
            return false;
        }
        if self.granules() == granules {
            return true;
        }
        if !self.grown.get() || self.granules() < granules {
            return false;
        }
        let born = self.born.get();
        let born_granules = (born != 0)
            .then(|| born.checked_next_multiple_of(page_bytes()))
            .flatten()
            .and_then(|bytes| bytes.checked_add(self.prefix))
            .map(|total| total.div_ceil(SLAB));
        born_granules == Some(granules)
    }

    pub fn committed_bytes(&self) -> usize {
        self.span.granules() * SLAB
    }

    #[cfg(feature = "unit-check")]
    pub(crate) fn raw_span(&self) -> (NonNull<u8>, usize) {
        (self.span.base(), self.committed_bytes())
    }

    pub fn headroom(&self, payload: NonNull<u8>) -> usize {
        debug_assert_eq!(
            payload.addr().get() - self.span.base().addr().get(),
            self.prefix
        );
        self.prefix
    }

    fn touched_prefix(&self) -> usize {
        if self.prefix == 0 { 0 } else { page_bytes() }
    }

    pub fn extent(&self, _payload: NonNull<u8>) -> usize {
        self.committed_bytes() - self.prefix
    }

    #[inline(never)]
    pub fn extend(&self, _payload: NonNull<u8>, bytes: usize) -> bool {
        let Some(end) = bytes.checked_next_multiple_of(page_bytes()) else {
            return false;
        };
        let Some(total) = end.checked_add(self.prefix) else {
            return false;
        };
        let needed = total.div_ceil(SLAB);
        self.span.extend(needed)
    }

    pub(crate) fn backed(&self, _payload: NonNull<u8>) -> usize {
        let used = self.used.get();
        if used == 0 {
            0
        } else {
            self.touched_prefix() + used
        }
    }

    #[inline(never)]
    pub(crate) fn use_extent(&self, payload: NonNull<u8>, bytes: usize) -> usize {
        self.used
            .set(self.used.get().max(bytes.next_multiple_of(page_bytes())));
        self.backed(payload)
    }
}

impl Drop for Extent {
    fn drop(&mut self) {
        // SAFETY: Drop has unique access and consumes the span exactly once.
        unsafe { std::mem::ManuallyDrop::take(&mut self.span) }
            .release()
            .unwrap_or_else(|_| host_memory());
    }
}

fn native_page_size() -> PageSize {
    PageSize::native().unwrap_or_else(|| crate::run_stop::stop_static(b"PageSize"))
}

pub fn page_bytes() -> usize {
    native_page_size().bytes()
}
