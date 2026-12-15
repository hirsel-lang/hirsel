use super::*;
/// # Safety
/// A live own or resource block allocated by this heap.
#[inline]
pub unsafe fn page_of(payload: NonNull<u8>) -> PagePointer {
    #[cfg(any(feature = "unit-check", feature = "memcheck"))]
    crate::checked_heap::require_live(payload);
    let address = payload.addr().get();
    if address & (SLAB - 1) == 0 {
        return dedicated_page(payload);
    }
    // SAFETY: slab slots share their mapping with its aligned descriptor.
    unsafe { NonNull::new_unchecked(payload.as_ptr().with_addr(address & !(SLAB - 1)).cast()) }
}

/// # Safety
/// A live block whose kind was assigned by the allocator.
pub unsafe fn kind(payload: NonNull<u8>) -> u8 {
    // SAFETY: exclusively owned slots pin the page metadata.
    unsafe { Page::kind(page_of(payload)) }
}

/// # Safety
/// The caller owns the live buffer exclusively and has admitted the full
/// new charge. On success the caller must install the new logical capacity
/// and settle the returned payer with the old charge.
#[cfg(not(feature = "memcheck"))]
pub unsafe fn try_reassign_plain_slab(
    payload: NonNull<u8>,
    payer: Payer,
    bytes: usize,
    align: usize,
) -> Option<Payer> {
    if payload.addr().get() & (SLAB - 1) == 0 {
        return None;
    }
    // SAFETY: the unique live slot pins its slab and owns its payer word.
    unsafe {
        let class = Page::class(page_of(payload));
        // A plain slab slot has only one word of prefix for its payer.
        // Its alignment is at least that large, so padding the prefix to
        // the slot's alignment makes the payload start at that alignment.
        if class.kind != abi_layout::NATIVE_PLAIN
            || class.align < align
            || bytes > class.stride - class.align
        {
            return None;
        }
        let tag = Page::payer_tag(payload, class.payer_offset);
        Some(tag.replace(payer))
    }
}

/// # Safety
/// The caller owns the live buffer exclusively and has already admitted the
/// full new charge. The layout describes the same element type and kind.
pub unsafe fn try_grow_in_place(
    heap: &Arc<Heap>,
    payload: NonNull<u8>,
    payer: Payer,
    bytes: usize,
    align: usize,
    kind: u8,
) -> bool {
    // Dedicated one-slot pages have slab-aligned payloads. A live page
    // stays off the heap's lists, so its sole owner can extend it directly.
    if payload.addr().get() & (SLAB - 1) != 0 {
        return false;
    }
    // SAFETY: the unique live slot pins the header, mapping and payer.
    unsafe {
        let page = page_of(payload);
        let header = page.as_ref();
        if !Arc::ptr_eq(heap, &header.heap) || Page::funding(page, payload) != payer {
            return false;
        }
        let class = Class::dedicated(bytes, align, kind, true).unwrap_or_else(host_memory);
        let Backing::Dedicated(backing) = &header.backing else {
            return false;
        };
        if !backing.extend(payload, class.stride) {
            return false;
        }
        backing.mark_grown();
        let before = backing.backed(payload);
        let after = backing.use_extent(payload, class.stride);
        heap.cache()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .dedicated
            .add_live(before, after, after > before);
        #[cfg(feature = "prof")]
        let old_bytes = (*header.class.get()).stride;
        header.class.get().write(class);
        #[cfg(any(feature = "unit-check", feature = "memcheck"))]
        unsafe {
            crate::checked_heap::resized(payload, bytes.max(1))
        };
        #[cfg(feature = "memcheck")]
        {
            let slots = &mut *header.slots.get();
            allocation_check::resized(payload, slots.checked_bytes, bytes, kind);
            slots.checked_bytes = bytes;
        }
        #[cfg(any(
            feature = "unit-check",
            feature = "charge-observation",
            feature = "prof"
        ))]
        heap.observation.resized(
            payload,
            #[cfg(feature = "prof")]
            old_bytes,
            class.stride,
        );
        true
    }
}

/// # Safety
/// The caller transfers the unique cleaned slot after its logical refund, and
/// `page` is the owning page returned by `page_of(payload)` for that slot.
#[inline(always)]
pub unsafe fn release_page(
    page: PagePointer,
    payload: NonNull<u8>,
    owns_heap: impl FnOnce(&Arc<Heap>) -> bool,
) {
    // SAFETY: the outstanding slot pins its immutable kind.
    let kind = unsafe { Page::kind(page) };
    // SAFETY: forwarded caller contract with the page's exact kind.
    unsafe { release_page_with_kind(page, payload, kind, owns_heap) };
}

/// # Safety
/// As [`release_page`], with `kind == Page::kind(page)` already loaded.
#[inline(always)]
pub unsafe fn release_page_with_kind(
    page: PagePointer,
    payload: NonNull<u8>,
    kind: u8,
    owns_heap: impl FnOnce(&Arc<Heap>) -> bool,
) {
    // SAFETY: the outstanding slot pins the page through publication.
    let header = unsafe { page.as_ref() };
    if kind == abi_layout::NATIVE_PRIVATE_BYTES {
        // SAFETY: this kind reserves an exact length word immediately before
        // its payload. The last owner still holds the whole slot exclusively.
        unsafe {
            let bytes = payload.as_ptr().cast::<usize>().sub(1).read();
            crate::abi::hirsel_core_ct_erase(payload.as_ptr(), bytes as u64);
        }
    }
    header.forget_raw(payload);
    let heap = &header.heap;
    #[cfg(any(
        feature = "unit-check",
        feature = "charge-observation",
        feature = "prof"
    ))]
    heap.observation.freed(
        payload,
        #[cfg(feature = "prof")]
        unsafe { Page::class(page) }.stride,
    );
    #[cfg(any(feature = "unit-check", feature = "memcheck"))]
    if crate::checked_heap::enabled() {
        // SAFETY: the caller transfers this slot and its outstanding page count.
        unsafe { crate::checked_heap::retire(payload, crate::checked_heap::Storage::Task(page)) };
        return;
    }
    #[cfg(feature = "memcheck")]
    // SAFETY: the outstanding slot pins its immutable kind.
    unsafe {
        allocation_check::freed(payload, kind)
    };
    if owns_heap(heap) {
        // SAFETY: this context is the page's custodian and the heap is open.
        unsafe { release_local(Local(heap), page, payload) };
    } else {
        // SAFETY: the publisher owns this slot until its successful CAS.
        unsafe { returns::publish(page, payload) };
    }
}

/// Return a quarantined slot without assuming custody of its original heap.
/// # Safety
/// The quarantine transfers the exclusive slot and its live page count.
#[cfg(any(feature = "unit-check", feature = "memcheck"))]
pub unsafe fn release_quarantined(page: PagePointer, payload: NonNull<u8>) {
    // SAFETY: the retained live count pins the page until publication, even
    // after heap closure. The inbox handles returns to a sealed heap.
    unsafe {
        #[cfg(feature = "memcheck")]
        allocation_check::freed(payload, Page::kind(page));
        returns::publish(page, payload);
    }
}

/// # Safety
/// `local` has exclusive context custody and owns the returned slot.
#[inline(always)]
pub(super) unsafe fn release_local(state: Local<'_>, page: PagePointer, payload: NonNull<u8>) {
    // SAFETY: only the custodian changes slots or recycles pages while open.
    unsafe {
        let slots = &mut *page.as_ref().slots.get();
        // A partial page or the head keeps its queue position, and an emptied
        // head stays as the spare unless it is spread.
        if slots.live > slots.watch && (slots.live != slots.limit || slots.head) {
            slots.live -= 1;
            push_free(slots, payload);
        } else {
            release_slow(state, page, payload);
        }
    }
}

/// # Safety
/// The context custodian owns `slots`; `payload` is one of its slots, no longer live.
#[inline(always)]
pub(super) unsafe fn push_free(slots: &mut Slots, payload: NonNull<u8>) {
    // SAFETY: the released slot holds at least one pointer-sized word.
    unsafe {
        #[cfg(feature = "memcheck")]
        allocation_check::link_access(payload, true);
        payload.cast::<*mut u8>().write(slots.free);
        #[cfg(feature = "memcheck")]
        allocation_check::link_access(payload, false);
    }
    slots.free = payload.as_ptr();
}

impl Spread {
    fn account(&mut self, heap: &Heap, native: usize, listed: usize, spare: usize) {
        heap.listed_bytes.set(
            heap.listed_bytes.get() - usize::from(self.listed_pages) * native + listed * native,
        );
        self.listed_pages = listed as u8;
        self.account_spare(heap, native, spare);
    }

    fn account_spare(&mut self, heap: &Heap, native: usize, spare: usize) {
        heap.spare_bytes
            .set(heap.spare_bytes.get() - usize::from(self.spare_pages) * native + spare * native);
        self.spare_pages = spare as u8;
    }
}

/// # Safety
/// The custodian owns this open slab and its heap's lists.
#[inline(never)]
pub(super) unsafe fn refresh(pages: &mut State, page: PagePointer) {
    // SAFETY: only the custodian changes a slab's frontier, class or membership.
    unsafe {
        let header = page.as_ref();
        let slots = &mut *header.slots.get();
        let spread = &mut *header.spread.get();
        let native = page_bytes();
        let empty = slots.live == 0;
        if empty && crate::unit::untied() {
            header.heap.pending.set(true);
        }
        if !spread.spread {
            debug_assert!(spread.listed.is_none() && spread.listed_pages == 0);
            let extra = spread.touched as usize > native && slots.discarded == 0;
            let spare = if empty { 1 + usize::from(extra) } else { 0 };
            spread.account_spare(&header.heap, native, spare);
            slots.watch = 1;
            slots.take_watch = u16::from(empty);
            return;
        }
        let threshold = watch_for_spread(slots.bump, Page::class(page).stride, native);
        let eligible = slots.live < threshold;
        let non_header = (spread.touched as usize)
            .div_ceil(native)
            .saturating_sub(1 + slots.discarded.count_ones() as usize);
        let listed = if eligible { non_header } else { 0 };
        let spare = if empty { 1 + non_header - listed } else { 0 };
        spread.account(&header.heap, native, listed, spare);
        slots.watch = if listed == 0 { threshold } else { 1 };
        slots.take_watch = if empty {
            1
        } else if listed != 0 {
            threshold as u16
        } else {
            0
        };
        if listed != 0 {
            if spread.listed.is_none() {
                pages.listed.push(page);
                spread.listed = NonZeroUsize::new(pages.listed.len());
            }
            header.heap.pending.set(true);
        } else {
            remove_entry(pages, spread);
        }
    }
}

/// # Safety
/// The custodian owns every slab on the trim list.
unsafe fn remove_entry(pages: &mut State, spread: &mut Spread) {
    if let Some(index) = spread.listed.take() {
        let at = index.get() - 1;
        pages.listed.swap_remove(at);
        if let Some(moved) = pages.listed.get(at) {
            // SAFETY: the moved entry is distinct from the removed slab.
            unsafe { (*moved.as_ref().spread.get()).listed = Some(index) };
        }
    }
}

/// # Safety
/// The custodian is detaching this slab from the open heap.
pub(super) unsafe fn unlist(pages: &mut State, page: PagePointer) {
    // SAFETY: the custodian owns this slab and any moved entry.
    unsafe {
        let spread = &mut *page.as_ref().spread.get();
        spread.account(&page.as_ref().heap, page_bytes(), 0, 0);
        remove_entry(pages, spread);
    }
}

/// Live-slot watch threshold for an unlisted spread page: the exact `live`
/// value whose next release reaches `(bump - live) * stride >= native` (or
/// `live == 0`), triggering `release_slow` to re-list the page for trimming.
#[inline(always)]
pub(super) fn watch_for_spread(bump: usize, stride: usize, native: usize) -> usize {
    let needed = native.div_ceil(stride);
    (bump.saturating_sub(needed) + 1).max(1)
}

/// Thread fresh slots onto an empty free list.
/// # Safety
/// The custodian owns this slab with an empty free list and takes a slot immediately.
#[cold]
#[inline(never)]
#[cfg_attr(hirsel_runtime_size, optimize(size))]
pub(super) unsafe fn extend(page: PagePointer, class: Class) {
    // SAFETY: the context custodian owns the slots. Every threaded slot lies in the
    // page's mapping below `limit`.
    unsafe {
        let slots = &mut *page.as_ref().slots.get();
        let stride = class.stride;
        let header = page.as_ptr().addr();
        let region = slots.first.addr().get() - class.offset();
        let native = page_bytes();
        // A refill changes the frontier or restores lost slots. Account for
        // the new span after the immediately following take.
        slots.take_watch = (slots.live + 1) as u16;
        if slots.bump == slots.limit {
            // Only lost slots remain, and none of them is live.
            for index in (0..slots.limit).rev() {
                let start = region + index * stride - header;
                if overlaps(slots.discarded, start, stride, native) {
                    push_free(slots, slots.first.add(index * stride));
                }
            }
            slots.discarded = 0;
            return;
        }
        let start = region + slots.bump * stride;
        let boundary = (start & !(native - 1)) + native;
        let count = (boundary - start)
            .div_ceil(stride)
            .min(slots.limit - slots.bump);
        for index in (slots.bump..slots.bump + count).rev() {
            push_free(slots, slots.first.add(index * stride));
        }
        slots.bump += count;
        let spread = &mut *page.as_ref().spread.get();
        let end = (region + slots.bump * stride - header) as u32;
        if end > spread.touched {
            spread.touched = end;
            if end as usize > 2 * native {
                spread.spread = true;
            }
        }
    }
}

/// Whether the slot at `start..start + stride` from the header overlaps a
/// native page in `mask`.
fn overlaps(mask: u16, start: usize, stride: usize, native: usize) -> bool {
    let first = start / native;
    let last = (start + stride - 1) / native;
    let span = (u32::MAX >> (31 - (last - first) as u32)) << first;
    u32::from(mask) & span != 0
}

/// Upper bound on bytes `trim_page` can discard from a listed slab page.
/// Returns `0` when `trim_page` would discard nothing.
/// # Safety
/// The context custodian owns this live slab page.
#[cfg(any(test, feature = "unit-check"))]
pub(super) unsafe fn discardable_bytes(page: PagePointer, native: usize) -> usize {
    // SAFETY: the context custodian owns the slots, class and spread record.
    unsafe {
        let class = Page::class(page);
        let slots = &*page.as_ref().slots.get();
        if slots.live != 0 && (slots.bump - slots.live) * class.stride < native {
            return 0;
        }
        let spread = &*page.as_ref().spread.get();
        let pages = (spread.touched as usize)
            .div_ceil(native)
            .min(SLAB / native);
        let non_header = pages.saturating_sub(1);
        let discarded = (slots.discarded.count_ones() as usize).min(non_header);
        non_header.saturating_sub(discarded) * native
    }
}

/// Return a listed page's native pages that hold no live slot, and lower
/// its frontier to just past its highest live slot.
/// # Safety
/// The context custodian owns this live slab page.
#[cfg_attr(hirsel_runtime_size, optimize(size))]
pub(super) unsafe fn trim_page(page: PagePointer) {
    // SAFETY: the context custodian owns the slots, free list and spread record.
    // Free slots are not live, so their native pages may be discarded.
    unsafe {
        let spread = &mut *page.as_ref().spread.get();
        spread.listed = None;
        spread.listed_pages = 0;
        let class = Page::class(page);
        let slots = &mut *page.as_ref().slots.get();
        let native = page_bytes();
        let header = page.as_ptr().addr();
        let stride = class.stride;
        let region = slots.first.addr().get() - class.offset() - header;
        debug_assert!(slots.live == 0 || (slots.bump - slots.live) * stride >= native);
        slots.take_watch = u16::from(slots.live == 0);
        let mut free = [0_u64; SLAB / 8 / 64];
        let mut cursor = slots.free;
        while let Some(slot) = NonNull::new(cursor) {
            let index = (slot.addr().get() - slots.first.addr().get()) / stride;
            free[index / 64] |= 1 << (index % 64);
            #[cfg(feature = "memcheck")]
            allocation_check::link_access(slot, true);
            cursor = slot.cast::<*mut u8>().read();
            #[cfg(feature = "memcheck")]
            allocation_check::link_access(slot, false);
        }
        let is_free = |index: usize| free[index / 64] & (1 << (index % 64)) != 0;
        // Native pages with a live slot, and the header's.
        let mut keep = 1_u32;
        let mut top = 0;
        if slots.live != 0 {
            for index in 0..slots.bump {
                let start = region + index * stride;
                if is_free(index) || overlaps(slots.discarded, start, stride, native) {
                    continue;
                }
                let (first, last) = (start / native, (start + stride - 1) / native);
                keep |= (u32::MAX >> (31 - (last - first) as u32)) << first;
                top = index + 1;
            }
        }
        let live_end = region + top * stride;
        let mut lost = 0_u32;
        let mut run: Option<usize> = None;
        let pages = (spread.touched as usize)
            .div_ceil(native)
            .min(SLAB / native);
        for at in 1..=pages {
            let returned =
                at < pages && keep & (1 << at) == 0 && u32::from(slots.discarded) & (1 << at) == 0;
            if at < pages && keep & (1 << at) == 0 && at * native < live_end {
                lost |= 1 << at;
            }
            match (returned, run) {
                (true, None) => run = Some(at),
                (false, Some(from)) => {
                    discard(header + from * native, (at - from) * native);
                    run = None;
                }
                _ => {}
            }
        }
        // Rebuild the free list in address order from free slots that
        // overlap no returned page.
        slots.free = ptr::null_mut();
        for index in (0..top).rev() {
            if is_free(index) && !overlaps(lost as u16, region + index * stride, stride, native) {
                push_free(slots, slots.first.add(index * stride));
            }
        }
        slots.bump = top;
        slots.discarded = lost as u16;
        spread.touched = (32 - keep.leading_zeros()) * native as u32;
        spread.spread = spread.touched as usize > 2 * native;
        if !spread.spread {
            slots.watch = 1;
        } else {
            slots.watch = watch_for_spread(slots.bump, stride, native);
        }
    }
}

pub(super) fn discard(start: usize, bytes: usize) {
    // SAFETY: whole anonymous native pages of a live slab mapping that hold
    // no live slot; the allocator rewrites a slot before handing it out.
    unsafe {
        crate::host::discard(start, bytes).unwrap_or_else(|_| host_memory());
    }
}

/// The release that fills a full page's first hole, empties a page or
/// lowers a spread page to its trim threshold.
/// # Safety
/// As [`release`], with the page's exclusive heap custody held as `state`.
#[cold]
#[inline(never)]
#[cfg_attr(hirsel_runtime_size, optimize(size))]
unsafe fn release_slow(mut state: Local<'_>, page: PagePointer, payload: NonNull<u8>) {
    // SAFETY: the context custodian owns the free list and page lifecycle.
    unsafe {
        let class = Page::class(page);
        let slots = &mut *page.as_ref().slots.get();
        // A full page is in no list, unless it is the head the inline path filled.
        let was_out = slots.live == slots.limit && !slots.head;
        slots.live -= 1;
        let heap = state.0;
        if payload.addr().get() & (SLAB - 1) == 0 {
            if page.as_ref().backing.is_file() {
                Page::destroy(page);
                return;
            }
            let mut cache = heap
                .cache()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if crate::extent::stock().is_some() {
                cache.dedicated.return_to_pool(page);
            } else {
                cache.dedicated.retain(page);
                cache.list_retaining(&page.as_ref().heap);
            }
            return;
        }
        let pages = state.private_pages();
        push_free(slots, payload);
        if slots.live != 0 {
            if was_out {
                pages.link(page, class);
            }
        } else if !was_out && slots.head {
            // Already the queue head: it stays as the spare until park trim.
        } else if pages.spare(class).is_none() {
            // The emptied page becomes the spare, its key the current list's.
            if !was_out {
                pages.unlink(page, class);
            }
            pages.file_current(class);
            pages.link(page, class);
        } else {
            if !was_out {
                pages.unlink(page, class);
            }
            unlist(pages, page);
            if crate::extent::stock().is_some() {
                Page::destroy(page);
            } else {
                let mut cache = heap
                    .cache()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                cache.slabs.push(page);
                heap.cached_slabs
                    .store(cache.slabs.len(), Ordering::Relaxed);
                cache.list_retaining(&page.as_ref().heap);
                heap.pending.set(true);
            }
            return;
        }
        refresh(pages, page);
    }
}
