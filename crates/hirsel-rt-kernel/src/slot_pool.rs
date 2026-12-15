//! Stable native handles. A page stays in its pool after its last live slot
//! ends. Pages share aligned anonymous mappings, trimmed to their alignment,
//! so a fresh page is demand-zero and dirties only what its slots touch.
//! Each optional payload is reserved beside the hot array, so reserving
//! a handle leaves the payload's pages untouched until it is written.
use std::{
    marker::PhantomData,
    mem::MaybeUninit,
    ptr::{self, NonNull},
    sync::Mutex,
};

const PAGE: usize = 64 * 1024;
const END: u16 = u16::MAX;
// Grow a busy pool by at most one MiB of contiguous slots per allocation.
const MAX_BATCH: usize = (1 << 20) / PAGE;

struct Page {
    previous: *mut Page,
    next: *mut Page,
    fresh: u16,
    free: u16,
    live: u16,
}

struct Available {
    head: *mut Page,
    batch: usize,
}
// SAFETY: only the arena mutex grants access to page headers and vacant slots.
// Owners access exclusively claimed hot slots and their corresponding payloads.
unsafe impl Send for Available {}

impl Available {
    unsafe fn refill(&mut self) {
        let pages = loop {
            if let Some(pages) = map_pages(self.batch) {
                break pages;
            }
            if self.batch == 1 {
                crate::run_stop::stop_static(b"HostMemory");
            }
            self.batch /= 2;
        };
        for i in 0..self.batch {
            // SAFETY: each page starts at its required alignment, has room for
            // the header and both slot arrays, and is published under the lock.
            unsafe {
                let page = pages.add(i * PAGE).cast::<Page>();
                page.write(Page {
                    previous: ptr::null_mut(),
                    next: ptr::null_mut(),
                    fresh: 0,
                    free: END,
                    live: 0,
                });
                self.insert(page);
            }
        }
        self.batch = (self.batch * 2).min(MAX_BATCH);
    }

    unsafe fn insert(&mut self, page: *mut Page) {
        // SAFETY: caller holds the lock and this page is outside the list.
        unsafe {
            (*page).previous = ptr::null_mut();
            (*page).next = self.head;
            if !self.head.is_null() {
                (*self.head).previous = page;
            }
            self.head = page;
        }
    }

    unsafe fn remove(&mut self, page: *mut Page) {
        // SAFETY: the lock pins the linked neighbours of this member.
        unsafe {
            let (previous, next) = ((*page).previous, (*page).next);
            if previous.is_null() {
                self.head = next;
            } else {
                (*previous).next = next;
            }
            if !next.is_null() {
                (*next).previous = previous;
            }
        }
    }
}

/// `count` fresh `PAGE`-aligned pages for the life of the process, mapped
/// directly so the alignment costs no allocator padding or header pages.
fn map_pages(count: usize) -> Option<*mut u8> {
    let len = count.checked_mul(PAGE)?;
    let padded = len.checked_add(PAGE)?;
    // SAFETY: a fresh private anonymous mapping; only its aligned `len`
    // bytes are kept, and the unaligned head and tail are returned.
    unsafe {
        let raw = libc::mmap(
            ptr::null_mut(),
            padded,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        );
        if raw == libc::MAP_FAILED {
            return None;
        }
        let raw = raw.cast::<u8>();
        let head = raw.addr().next_multiple_of(PAGE) - raw.addr();
        let tail = PAGE - head;
        if head != 0 {
            libc::munmap(raw.cast(), head);
        }
        if tail != 0 {
            libc::munmap(raw.add(head + len).cast(), tail);
        }
        Some(raw.add(head))
    }
}

/// A process-lived pool of T slots, each with room for one optional Copy payload.
pub struct SlotPool<T, D: Copy = ()> {
    available: Mutex<Available>,
    types: PhantomData<fn() -> (T, D)>,
}

impl<T, D: Copy> SlotPool<T, D> {
    const START: usize = size_of::<Page>().next_multiple_of(align_of::<T>());
    const COUNT: u16 = {
        assert!(align_of::<T>() >= align_of::<u16>() && size_of::<T>() >= size_of::<u16>());
        assert!(PAGE.is_multiple_of(align_of::<T>()) && PAGE.is_multiple_of(align_of::<D>()));
        let n = (PAGE - Self::START) / (size_of::<T>() + size_of::<D>());
        assert!(n > 1 && n < END as usize);
        n as u16
    };

    pub const fn new() -> Self {
        Self {
            available: Mutex::new(Available {
                head: ptr::null_mut(),
                batch: 1,
            }),
            types: PhantomData,
        }
    }

    /// The caller may initialize T in place. Return the slot to this pool
    /// after moving or dropping T, including on abandonment before writing it.
    pub fn reserve(&'static self) -> NonNull<MaybeUninit<T>> {
        #[cfg(feature = "unit-check")]
        crate::lock_count::note();
        let mut list = self
            .available
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: the lock grants exclusive access to the free list and to the
        // claimed vacant slot. The allocation's provenance spans both arrays.
        unsafe {
            if list.head.is_null() {
                list.refill();
            }
            let page = list.head;
            let hot = page.cast::<u8>().add(Self::START).cast::<MaybeUninit<T>>();
            let slot = if (*page).free == END {
                let index = (*page).fresh;
                (*page).fresh += 1;
                hot.add(usize::from(index))
            } else {
                let slot = hot.add(usize::from((*page).free));
                (*page).free = slot.cast::<u16>().read();
                slot
            };
            (*page).live += 1;
            if (*page).live == Self::COUNT {
                list.remove(page);
            }
            NonNull::new_unchecked(slot)
        }
    }

    /// # Safety
    /// The caller owns the live slot from this pool. Its payload remains at
    /// the returned address until release. Read it only after initialization.
    pub unsafe fn payload(slot: NonNull<T>) -> *mut D {
        let page = slot.as_ptr().map_addr(|n| n & !(PAGE - 1)).cast::<u8>();
        // SAFETY: the aligned end of this page follows the hot slots. D is
        // Copy and needs no destruction when its slot is released or reused.
        unsafe {
            let hot = page.add(Self::START).cast::<T>();
            let index = slot.as_ptr().offset_from_unsigned(hot);
            page.add(PAGE)
                .cast::<D>()
                .sub(usize::from(Self::COUNT) - index)
        }
    }

    /// Reserve `out.len()` slots under a single mutex acquisition, amortizing
    /// pool locking across a caller's local free cache.
    pub fn reserve_batch(&'static self, out: &mut [MaybeUninit<NonNull<MaybeUninit<T>>>]) {
        if out.is_empty() {
            return;
        }
        #[cfg(feature = "unit-check")]
        crate::lock_count::note();
        let mut list = self
            .available
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: the lock grants exclusive access to the free lists and
        // claimed vacant slots.
        unsafe {
            for dst in out.iter_mut() {
                if list.head.is_null() {
                    list.refill();
                }
                let page = list.head;
                let hot = page.cast::<u8>().add(Self::START).cast::<MaybeUninit<T>>();
                let slot = if (*page).free == END {
                    let index = (*page).fresh;
                    (*page).fresh += 1;
                    hot.add(usize::from(index))
                } else {
                    let slot = hot.add(usize::from((*page).free));
                    (*page).free = slot.cast::<u16>().read();
                    slot
                };
                (*page).live += 1;
                if (*page).live == Self::COUNT {
                    list.remove(page);
                }
                dst.write(NonNull::new_unchecked(slot));
            }
        }
    }

    /// Return a batch of slots under a single mutex acquisition.
    /// # Safety
    /// Every slot in `slots` satisfies [`Self::release`]'s contract.
    #[inline(never)]
    pub unsafe fn release_batch(&'static self, slots: &[NonNull<MaybeUninit<T>>]) {
        if slots.is_empty() {
            return;
        }
        #[cfg(feature = "unit-check")]
        crate::lock_count::note();
        let mut list = self
            .available
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: each occupied slot pins its page; this lock serializes all
        // free-list and live-count updates.
        unsafe {
            for &slot in slots {
                let page = slot.as_ptr().map_addr(|n| n & !(PAGE - 1)).cast::<Page>();
                let hot = page.cast::<u8>().add(Self::START).cast::<MaybeUninit<T>>();
                let index = slot.as_ptr().offset_from_unsigned(hot) as u16;
                if (*page).live == Self::COUNT {
                    list.insert(page);
                }
                slot.as_ptr().cast::<u16>().write((*page).free);
                (*page).free = index;
                (*page).live -= 1;
            }
        }
    }

    /// # Safety
    /// The caller returns the sole claim after ending every borrow and taking
    /// or dropping any initialized value. A reserved slot may be unwritten.
    #[inline(never)]
    pub unsafe fn release(&'static self, slot: NonNull<MaybeUninit<T>>) {
        let page = slot.as_ptr().map_addr(|n| n & !(PAGE - 1)).cast::<Page>();
        #[cfg(feature = "unit-check")]
        crate::lock_count::note();
        let mut list = self
            .available
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: this occupied slot pins the page. Only this lock changes its
        // membership and live count. No other owner remains at zero.
        unsafe {
            let hot = page.cast::<u8>().add(Self::START).cast::<MaybeUninit<T>>();
            let index = slot.as_ptr().offset_from_unsigned(hot) as u16;
            if (*page).live == Self::COUNT {
                list.insert(page);
            }
            slot.as_ptr().cast::<u16>().write((*page).free);
            (*page).free = index;
            (*page).live -= 1;
        }
    }
}

impl<T, D: Copy> Default for SlotPool<T, D> {
    fn default() -> Self {
        Self::new()
    }
}
