//! Stable native handles. A page stays in its pool after its last live slot
//! ends. Fresh pages are demand-zero and dirty only what their slots touch.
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
    first_mapping: Option<NonNull<u8>>,
}
// SAFETY: only the arena mutex grants access to page headers and vacant slots.
// Owners access exclusively claimed hot slots and their corresponding payloads.
unsafe impl Send for Available {}

impl Available {
    unsafe fn refill(&mut self) {
        // Leave the first page's alignment padding demand-zero while
        // the pool fits in one page. Release it before asking for more.
        if let Some(raw) = self.first_mapping.take() {
            // SAFETY: this pool owns the original two-page mapping. Its
            // aligned middle page can still have live slots.
            unsafe { trim_padding(raw, PAGE) };
        }
        let first = self.batch == 1;
        let pages = loop {
            if let Some(raw) = map_pages(self.batch) {
                let pages = raw.as_ptr().map_addr(|addr| addr.next_multiple_of(PAGE));
                if first {
                    self.first_mapping = Some(raw);
                } else {
                    // SAFETY: the fresh mapping includes one page of padding.
                    unsafe { trim_padding(raw, self.batch * PAGE) };
                }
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

/// A fresh mapping with room for an aligned run of `count` pages.
fn map_pages(count: usize) -> Option<NonNull<u8>> {
    let padded = count.checked_add(1)?.checked_mul(PAGE)?;
    // SAFETY: request a fresh private anonymous mapping.
    let raw = unsafe {
        libc::mmap(
            ptr::null_mut(),
            padded,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if raw == libc::MAP_FAILED {
        None
    } else if let Some(base) = NonNull::new(raw.cast()) {
        Some(base)
    } else {
        // SAFETY: a successful mapping at address zero cannot hold a Rust page.
        unsafe { libc::munmap(raw, padded) };
        None
    }
}

/// # Safety
/// The caller owns a fresh `len + PAGE` mapping from `map_pages`. Only
/// the aligned `len` bytes starting at the first page boundary may be live.
unsafe fn trim_padding(raw: NonNull<u8>, len: usize) {
    let head = raw.as_ptr().align_offset(PAGE);
    let tail = PAGE - head;
    // SAFETY: head and tail are disjoint from the aligned page run.
    unsafe {
        libc::munmap(raw.as_ptr().add(head + len).cast(), tail);
        if head != 0 {
            libc::munmap(raw.as_ptr().cast(), head);
        }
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
                first_mapping: None,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_pools_keep_disjoint_slots_and_payloads_across_refills() {
        type Pool = SlotPool<u64, [u64; 8]>;
        static A: Pool = Pool::new();
        static B: Pool = Pool::new();
        let mut slots = Vec::new();
        for index in 0..=u64::from(Pool::COUNT) {
            for (pool, value) in [(&A, 2 * index), (&B, 2 * index + 1)] {
                let slot = pool.reserve();
                let pending = pool.available.lock().expect("pool lock").first_mapping;
                assert_eq!(pending.is_some(), index < u64::from(Pool::COUNT));
                // SAFETY: this test exclusively owns the slot and its payload.
                unsafe {
                    slot.cast::<u64>().write(value);
                    Pool::payload(slot.cast()).write([!value; 8]);
                }
                slots.push((pool, slot, value));
            }
        }
        for (pool, slot, value) in slots {
            // SAFETY: both arrays were initialized before the subsequent refills.
            unsafe {
                assert_eq!(slot.cast::<u64>().read(), value);
                assert_eq!(Pool::payload(slot.cast()).read(), [!value; 8]);
                pool.release(slot);
            }
        }
    }
}
