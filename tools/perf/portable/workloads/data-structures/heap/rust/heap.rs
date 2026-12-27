use std::alloc::{Layout, alloc, dealloc, handle_alloc_error, realloc};
use std::ptr;

const SIGN_BIT: u64 = 1u64 << 63;
const CACHE_LINE_ALIGN: usize = 128;

// Encode (key, value) as an order-preserving u128:
// high 64 bits = key ^ SIGN_BIT, low 64 bits = value ^ SIGN_BIT.
// Ordering of u128 matches lexicographical signed (key, value) ordering,
// and (i64::MIN, i64::MIN) maps to 0u128 (used as sentinel at index 0).
#[inline(always)]
fn encode(key: i64, value: i64) -> u128 {
    let k = (key as u64) ^ SIGN_BIT;
    let v = (value as u64) ^ SIGN_BIT;
    ((k as u128) << 64) | (v as u128)
}

#[inline(always)]
fn decode(entry: u128) -> (i64, i64) {
    let k = ((entry >> 64) as u64) ^ SIGN_BIT;
    let v = (entry as u64) ^ SIGN_BIT;
    (k as i64, v as i64)
}

#[inline(always)]
fn buf_layout(cap: usize) -> Layout {
    // 1-based storage: slot 0 is the sentinel 0u128, slots 1..=cap hold entries.
    // Round slot count up to a multiple of 8 (128 bytes = 1 Apple M3 cache line).
    let slots = (cap + 8) & !7;
    let bytes = slots
        .checked_mul(std::mem::size_of::<u128>())
        .expect("heap size overflow");
    Layout::from_size_align(bytes, CACHE_LINE_ALIGN).expect("invalid heap layout")
}

#[inline(always)]
fn copy_encode_slice(dst: &mut [u128], keys: &[i64], values: &[i64]) {
    for ((d, &k), &v) in dst.iter_mut().zip(keys).zip(values) {
        *d = encode(k, v);
    }
}

// Portable software prefetch via a non-trapping 1-byte volatile load on an
// in-bounds, initialized slot. On arm64 this emits a single `ldrb` with no
// consumers, allowing the out-of-order engine to issue DRAM fetches in parallel
// (MLP) while keeping the critical dependency chain moving.
#[inline(always)]
unsafe fn prefetch_read(p: *const u128) {
    let _ = unsafe { ptr::read_volatile(p as *const u8) };
}

#[inline(always)]
unsafe fn sift_up_sentinel(ptr: *mut u128, mut pos: usize, entry: u128) {
    // ptr[0] == 0u128 == encode(i64::MIN, i64::MIN), so `entry < ptr[0]` is always false.
    let mut parent = pos >> 1;
    let mut pval = unsafe { *ptr.add(parent) };
    while entry < pval {
        unsafe { *ptr.add(pos) = pval };
        pos = parent;
        parent = pos >> 1;
        pval = unsafe { *ptr.add(parent) };
    }
    unsafe { *ptr.add(pos) = entry };
}

#[inline(always)]
unsafe fn sift_down_pop(ptr: *mut u128, len: usize, entry: u128) {
    let mut pos: usize = 1;
    let mut left_idx: usize = 2;

    // Stage 1: top 12 levels (64 KB L1D) — branchless Floyd descent, no prefetch overhead.
    let l1_limit = len.min(8192);
    while left_idx < l1_limit {
        let left = unsafe { *ptr.add(left_idx) };
        let right = unsafe { *ptr.add(left_idx + 1) };
        let right_smaller = right < left;
        let child_idx = left_idx + (right_smaller as usize);
        let child_val = if right_smaller { right } else { left };
        unsafe { *ptr.add(pos) = child_val };
        pos = child_idx;
        left_idx = pos << 1;
    }

    // Stage 2: L2 / DRAM levels — prefetch 3 levels ahead (all 8 great-grandchildren
    // live in one single 128-byte cache line because ptr is 128-byte aligned and 1-based).
    if left_idx < len {
        let pf_limit = len >> 3;
        while pos <= pf_limit {
            unsafe { prefetch_read(ptr.add(pos << 3)) };
            let left = unsafe { *ptr.add(left_idx) };
            let right = unsafe { *ptr.add(left_idx + 1) };
            let right_smaller = right < left;
            let child_idx = left_idx + (right_smaller as usize);
            let child_val = if right_smaller { right } else { left };
            unsafe { *ptr.add(pos) = child_val };
            pos = child_idx;
            left_idx = pos << 1;
        }
        while left_idx < len {
            let left = unsafe { *ptr.add(left_idx) };
            let right = unsafe { *ptr.add(left_idx + 1) };
            let right_smaller = right < left;
            let child_idx = left_idx + (right_smaller as usize);
            let child_val = if right_smaller { right } else { left };
            unsafe { *ptr.add(pos) = child_val };
            pos = child_idx;
            left_idx = pos << 1;
        }
    }

    if left_idx == len {
        unsafe { *ptr.add(pos) = *ptr.add(left_idx) };
        pos = left_idx;
    }

    unsafe { sift_up_sentinel(ptr, pos, entry) };
}

#[inline(always)]
unsafe fn sift_down_replace(ptr: *mut u128, len: usize, entry: u128) {
    let mut pos: usize = 1;
    let mut left_idx: usize = 2;

    // Stage 1: top 12 levels (L1D) — pure branchless Floyd descent.
    let l1_limit = len.min(8192);
    while left_idx < l1_limit {
        let left = unsafe { *ptr.add(left_idx) };
        let right = unsafe { *ptr.add(left_idx + 1) };
        let right_smaller = right < left;
        let child_idx = left_idx + (right_smaller as usize);
        let child_val = if right_smaller { right } else { left };
        unsafe { *ptr.add(pos) = child_val };
        pos = child_idx;
        left_idx = pos << 1;
    }

    if left_idx < len {
        // Stage 2: L2 levels (up to 1 MB) — Floyd descent + prefetch 2 levels ahead
        // (stays within L2 so early exits at the DRAM checkpoint never touch DRAM).
        let l2_limit = len.min(65_536);
        let pf2_limit = len >> 2;
        while left_idx < l2_limit {
            if pos <= pf2_limit {
                unsafe { prefetch_read(ptr.add(pos << 2)) };
            }
            let left = unsafe { *ptr.add(left_idx) };
            let right = unsafe { *ptr.add(left_idx + 1) };
            let right_smaller = right < left;
            let child_idx = left_idx + (right_smaller as usize);
            let child_val = if right_smaller { right } else { left };
            unsafe { *ptr.add(pos) = child_val };
            pos = child_idx;
            left_idx = pos << 1;
        }

        // Stage 3: DRAM boundary — avoid DRAM fetches if entry belongs above `pos`,
        // otherwise top-down sift-down to stop as soon as entry <= min_child.
        if left_idx < len {
            if entry < unsafe { *ptr.add(pos >> 1) } {
                unsafe { sift_up_sentinel(ptr, pos, entry) };
                return;
            }
            while left_idx < len {
                let left = unsafe { *ptr.add(left_idx) };
                let right = unsafe { *ptr.add(left_idx + 1) };
                let right_smaller = right < left;
                let child_idx = left_idx + (right_smaller as usize);
                let child_val = if right_smaller { right } else { left };
                if entry <= child_val {
                    unsafe { *ptr.add(pos) = entry };
                    return;
                }
                unsafe { *ptr.add(pos) = child_val };
                pos = child_idx;
                left_idx = pos << 1;
                if pos <= pf2_limit {
                    unsafe { prefetch_read(ptr.add(pos << 2)) };
                }
            }
            if left_idx == len {
                let left = unsafe { *ptr.add(left_idx) };
                if left < entry {
                    unsafe { *ptr.add(pos) = left };
                    pos = left_idx;
                }
            }
            unsafe { *ptr.add(pos) = entry };
            return;
        }
    }

    if left_idx == len {
        unsafe { *ptr.add(pos) = *ptr.add(left_idx) };
        pos = left_idx;
    }

    unsafe { sift_up_sentinel(ptr, pos, entry) };
}

#[inline(always)]
unsafe fn sift_down_floyd_from(ptr: *mut u128, len: usize, start: usize) {
    let entry = unsafe { *ptr.add(start) };
    let mut pos = start;
    let mut left_idx = pos << 1;

    while left_idx < len {
        let left = unsafe { *ptr.add(left_idx) };
        let right = unsafe { *ptr.add(left_idx + 1) };
        let right_smaller = right < left;
        let child_idx = left_idx + (right_smaller as usize);
        let child_val = if right_smaller { right } else { left };
        unsafe { *ptr.add(pos) = child_val };
        pos = child_idx;
        left_idx = pos << 1;
    }
    if left_idx == len {
        unsafe { *ptr.add(pos) = *ptr.add(left_idx) };
        pos = left_idx;
    }

    while pos > start {
        let parent = pos >> 1;
        let pval = unsafe { *ptr.add(parent) };
        if entry < pval {
            unsafe { *ptr.add(pos) = pval };
            pos = parent;
        } else {
            break;
        }
    }
    unsafe { *ptr.add(pos) = entry };
}

#[inline(always)]
unsafe fn sift_down_height1_branchless(ptr: *mut u128, node: usize) {
    let left_idx = node << 1;
    let left = unsafe { *ptr.add(left_idx) };
    let right = unsafe { *ptr.add(left_idx + 1) };
    let right_smaller = right < left;
    let min_idx = left_idx + (right_smaller as usize);
    let min_val = if right_smaller { right } else { left };
    let cur = unsafe { *ptr.add(node) };
    let do_swap = min_val < cur;
    unsafe {
        *ptr.add(node) = if do_swap { min_val } else { cur };
        *ptr.add(min_idx) = if do_swap { cur } else { min_val };
    }
}

pub struct Heap {
    ptr: *mut u128,
    len: usize,
    cap: usize,
}

impl Heap {
    #[inline(always)]
    pub fn new() -> Heap {
        Heap {
            ptr: ptr::null_mut(),
            len: 0,
            cap: 0,
        }
    }

    pub fn build(keys: &[i64], values: &[i64]) -> Heap {
        let n = keys.len();
        assert_eq!(n, values.len());
        if n == 0 {
            return Heap::new();
        }

        let layout = buf_layout(n);
        let ptr = unsafe { alloc(layout) as *mut u128 };
        if ptr.is_null() {
            handle_alloc_error(layout);
        }
        unsafe { *ptr = 0u128 }; // sentinel

        if n < 4096 {
            // Fits in L1D: copy everything in one vectorized pass, then heapify bottom-up.
            let dst = unsafe { std::slice::from_raw_parts_mut(ptr.add(1), n) };
            copy_encode_slice(dst, keys, values);

            if n >= 2 {
                let half = n >> 1;
                if (n & 1) == 0 {
                    unsafe {
                        let p = *ptr.add(half);
                        let c = *ptr.add(n);
                        if c < p {
                            *ptr.add(half) = c;
                            *ptr.add(n) = p;
                        }
                    }
                }
                let full_end = (n - 1) >> 1;
                let h1_start = (n >> 2) + 1;
                let mut node = full_end;
                while node >= h1_start {
                    unsafe { sift_down_height1_branchless(ptr, node) };
                    node -= 1;
                }
                let mut node = h1_start - 1;
                while node >= 1 {
                    unsafe { sift_down_floyd_from(ptr, n, node) };
                    node -= 1;
                }
            }
        } else {
            // Large heap: fused L1D-sized subtree copy + heapify!
            // Choose base level B = 1 << L so each subtree has height ~9 (<= 1023 entries = 16 KB),
            // fitting completely inside the 64 KB L1D cache.
            let depth = (usize::BITS - 1) - n.leading_zeros();
            let base_level = depth - 9;
            let base = 1usize << base_level;
            let half = n >> 1;
            let full_end = (n - 1) >> 1;
            let has_single_child = (n & 1) == 0;

            for r in base..(base << 1) {
                // Step 1: copy all levels of subtree rooted at `r` into L1D.
                let mut levels = 0u32;
                loop {
                    let lo = r << levels;
                    if lo > n {
                        break;
                    }
                    let hi = ((r + 1) << levels).min(n + 1);
                    let count = hi - lo;
                    let dst = unsafe { std::slice::from_raw_parts_mut(ptr.add(lo), count) };
                    unsafe {
                        copy_encode_slice(
                            dst,
                            keys.get_unchecked(lo - 1..hi - 1),
                            values.get_unchecked(lo - 1..hi - 1),
                        );
                    }
                    levels += 1;
                }

                // Step 2: immediately heapify `r`'s subtree while hot in L1D.
                let max_d = levels - 1;
                if max_d >= 1 {
                    // Deepest internal level of this subtree: every node here has height <= 1.
                    let d = max_d - 1;
                    let lo = r << d;
                    let hi = (r + 1) << d;
                    if has_single_child && half >= lo && half < hi {
                        unsafe {
                            let p = *ptr.add(half);
                            let c = *ptr.add(n);
                            if c < p {
                                *ptr.add(half) = c;
                                *ptr.add(n) = p;
                            }
                        }
                    }
                    let end = hi.min(full_end + 1);
                    if end > lo {
                        let mut node = end;
                        while node > lo {
                            node -= 1;
                            unsafe { sift_down_height1_branchless(ptr, node) };
                        }
                    }

                    // Remaining levels of `r`'s subtree (height >= 2).
                    let mut d = max_d - 1;
                    while d > 0 {
                        d -= 1;
                        let lo = r << d;
                        let hi = (r + 1) << d;
                        let mut node = hi;
                        while node > lo {
                            node -= 1;
                            unsafe { sift_down_floyd_from(ptr, n, node) };
                        }
                    }
                }
            }

            // Copy and heapify the top `base - 1` nodes (above all base subtrees).
            let top_count = base - 1;
            let dst = unsafe { std::slice::from_raw_parts_mut(ptr.add(1), top_count) };
            copy_encode_slice(dst, &keys[..top_count], &values[..top_count]);

            let mut node = top_count;
            while node >= 1 {
                unsafe { sift_down_floyd_from(ptr, n, node) };
                node -= 1;
            }
        }

        Heap {
            ptr,
            len: n,
            cap: n,
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let old_cap = self.cap;
        let new_cap = if old_cap < 32 {
            64
        } else {
            old_cap.checked_mul(2).expect("heap capacity overflow")
        };
        let new_layout = buf_layout(new_cap);
        unsafe {
            let new_ptr = if old_cap == 0 {
                let p = alloc(new_layout) as *mut u128;
                if p.is_null() {
                    handle_alloc_error(new_layout);
                }
                *p = 0u128;
                p
            } else {
                let old_layout = buf_layout(old_cap);
                let p = realloc(self.ptr as *mut u8, old_layout, new_layout.size()) as *mut u128;
                if p.is_null() {
                    handle_alloc_error(new_layout);
                }
                p
            };
            self.ptr = new_ptr;
            self.cap = new_cap;
        }
    }

    #[cold]
    #[inline(never)]
    fn push_empty(&mut self, key: i64, value: i64) {
        if self.cap == 0 {
            self.grow();
        }
        self.len = 1;
        unsafe {
            *self.ptr.add(1) = encode(key, value);
        }
    }

    #[inline(always)]
    pub fn push(&mut self, key: i64, value: i64) {
        let entry = encode(key, value);
        let len = self.len;
        if len == self.cap {
            self.grow();
        }
        let pos = len + 1;
        self.len = pos;
        unsafe {
            sift_up_sentinel(self.ptr, pos, entry);
        }
    }

    #[inline(always)]
    pub fn peek(&self) -> Option<(i64, i64)> {
        if self.len == 0 {
            None
        } else {
            unsafe { Some(decode(*self.ptr.add(1))) }
        }
    }

    #[inline(always)]
    pub fn pop(&mut self) -> Option<(i64, i64)> {
        let len = self.len;
        if len == 0 {
            return None;
        }
        let new_len = len - 1;
        self.len = new_len;
        unsafe {
            let ptr = self.ptr;
            let root = *ptr.add(1);
            if new_len > 0 {
                let last = *ptr.add(len);
                sift_down_pop(ptr, new_len, last);
            }
            Some(decode(root))
        }
    }

    #[inline(always)]
    pub fn replace(&mut self, key: i64, value: i64) -> Option<(i64, i64)> {
        let len = self.len;
        if len == 0 {
            self.push_empty(key, value);
            return None;
        }
        let entry = encode(key, value);
        unsafe {
            let ptr = self.ptr;
            let root = *ptr.add(1);
            if entry <= root {
                *ptr.add(1) = entry;
                return Some(decode(root));
            }
            sift_down_replace(ptr, len, entry);
            Some(decode(root))
        }
    }

    #[inline(always)]
    pub fn push_pop(&mut self, key: i64, value: i64) -> (i64, i64) {
        let len = self.len;
        if len == 0 {
            return (key, value);
        }
        let entry = encode(key, value);
        unsafe {
            let ptr = self.ptr;
            let root = *ptr.add(1);
            if entry <= root {
                return (key, value);
            }
            sift_down_replace(ptr, len, entry);
            decode(root)
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn slot(&self, i: usize) -> (i64, i64) {
        debug_assert!(i < self.len);
        unsafe { decode(*self.ptr.add(i + 1)) }
    }
}

impl Drop for Heap {
    fn drop(&mut self) {
        if self.cap != 0 {
            unsafe {
                let layout = buf_layout(self.cap);
                dealloc(self.ptr as *mut u8, layout);
            }
        }
    }
}
