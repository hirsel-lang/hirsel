use std::alloc::{self, Layout};
use std::mem::{align_of, offset_of, size_of};

#[repr(C, align(16))]
struct Node {
    next: u32,
    prev: u32,
    val: i64,
}

const _: () = {
    assert!(size_of::<Node>() == 16);
    assert!(align_of::<Node>() == 16);
    assert!(offset_of!(Node, next) == 0);
    assert!(offset_of!(Node, prev) == 4);
    assert!(offset_of!(Node, val) == 8);
};

// Node handles and links are byte offsets into the contiguous node pool (always
// a multiple of 16). Offset 0 is the circular sentinel node:
//   sentinel.next == front (0 when empty)
//   sentinel.prev == back  (0 when empty)
// Every live element has a non-zero offset >= 16, so 0 unambiguously means
// "no node" for front/back/next/prev while making all link/unlink operations
// branchless at both ends of the list.
const NODE_STRIDE: u32 = 16;
const INITIAL_CAP_BYTES: u32 = 64 * NODE_STRIDE; // 1 KiB (64 slots)
const FAST_GROW_LIMIT: u32 = 16 * 1024 * 1024;   // 4x growth up to 64 MiB (4M nodes), 2x above
const MAX_CAP_BYTES: u32 = u32::MAX & !(NODE_STRIDE - 1);

pub struct DList {
    ptr: *mut Node,
    len: usize,
    bump: u32,
    cap_bytes: u32,
    free_head: u32,
}

impl DList {
    pub fn new() -> DList {
        let layout =
            Layout::from_size_align(INITIAL_CAP_BYTES as usize, align_of::<Node>()).unwrap();
        let raw = unsafe { alloc::alloc(layout) };
        if raw.is_null() {
            alloc::handle_alloc_error(layout);
        }
        let ptr = raw.cast::<Node>();
        unsafe {
            ptr.write(Node { next: 0, prev: 0, val: 0 });
        }
        DList {
            ptr,
            len: 0,
            bump: NODE_STRIDE,
            cap_bytes: INITIAL_CAP_BYTES,
            free_head: 0,
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let old_bytes = self.cap_bytes as usize;
        let new_bytes = if self.cap_bytes <= FAST_GROW_LIMIT {
            old_bytes * 4
        } else {
            let doubled = old_bytes.saturating_mul(2);
            if doubled > MAX_CAP_BYTES as usize {
                if old_bytes >= MAX_CAP_BYTES as usize {
                    panic!("DList capacity overflow");
                }
                MAX_CAP_BYTES as usize
            } else {
                doubled
            }
        };
        let old_layout = Layout::from_size_align(old_bytes, align_of::<Node>()).unwrap();
        let new_raw = unsafe { alloc::realloc(self.ptr.cast::<u8>(), old_layout, new_bytes) };
        if new_raw.is_null() {
            let new_layout = Layout::from_size_align(new_bytes, align_of::<Node>()).unwrap();
            alloc::handle_alloc_error(new_layout);
        }
        self.ptr = new_raw.cast::<Node>();
        self.cap_bytes = new_bytes as u32;
    }

    #[inline(always)]
    fn alloc_node(&mut self) -> u32 {
        let f = self.free_head;
        if f != 0 {
            unsafe {
                self.free_head = *self.ptr.cast::<u8>().add(f as usize).cast::<u32>();
            }
            return f;
        }
        let idx = self.bump;
        if idx == self.cap_bytes {
            self.grow();
        }
        self.bump = idx.wrapping_add(NODE_STRIDE);
        idx
    }

    #[inline(always)]
    unsafe fn set_next(&mut self, node: u32, next: u32) {
        unsafe {
            *self.ptr.cast::<u8>().add(node as usize).cast::<u32>() = next;
        }
    }

    #[inline(always)]
    unsafe fn set_prev(&mut self, node: u32, prev: u32) {
        unsafe {
            *self.ptr.cast::<u8>().add(4).add(node as usize).cast::<u32>() = prev;
        }
    }

    #[inline(always)]
    pub fn push_front(&mut self, value: i64) -> u64 {
        let idx = self.alloc_node();
        unsafe {
            let head = (*self.ptr).next;
            self.ptr
                .byte_add(idx as usize)
                .write(Node { next: head, prev: 0, val: value });
            self.set_prev(head, idx);
            (*self.ptr).next = idx;
        }
        self.len += 1;
        idx as u64
    }

    #[inline(always)]
    pub fn push_back(&mut self, value: i64) -> u64 {
        let idx = self.alloc_node();
        unsafe {
            let tail = (*self.ptr).prev;
            self.ptr
                .byte_add(idx as usize)
                .write(Node { next: 0, prev: tail, val: value });
            self.set_next(tail, idx);
            (*self.ptr).prev = idx;
        }
        self.len += 1;
        idx as u64
    }

    #[inline(always)]
    pub fn insert_before(&mut self, node: u64, value: i64) -> u64 {
        let idx = self.alloc_node();
        unsafe {
            let x = node as u32;
            let xp = self.ptr.byte_add(x as usize);
            let p = (*xp).prev;
            self.ptr
                .byte_add(idx as usize)
                .write(Node { next: x, prev: p, val: value });
            self.set_next(p, idx);
            (*xp).prev = idx;
        }
        self.len += 1;
        idx as u64
    }

    #[inline(always)]
    pub fn insert_after(&mut self, node: u64, value: i64) -> u64 {
        let idx = self.alloc_node();
        unsafe {
            let x = node as u32;
            let xp = self.ptr.byte_add(x as usize);
            let n = (*xp).next;
            self.ptr
                .byte_add(idx as usize)
                .write(Node { next: n, prev: x, val: value });
            self.set_prev(n, idx);
            (*xp).next = idx;
        }
        self.len += 1;
        idx as u64
    }

    #[inline(always)]
    pub fn remove(&mut self, node: u64) -> i64 {
        unsafe {
            let x = node as u32;
            let xp = self.ptr.byte_add(x as usize);
            let n = (*xp).next;
            let p = (*xp).prev;
            let val = (*xp).val;
            (*xp).next = self.free_head;
            self.free_head = x;
            self.set_next(p, n);
            self.set_prev(n, p);
            self.len -= 1;
            val
        }
    }

    #[inline(always)]
    pub fn pop_front(&mut self) -> Option<i64> {
        unsafe {
            let h = (*self.ptr).next;
            if h == 0 {
                return None;
            }
            let hp = self.ptr.byte_add(h as usize);
            let n = (*hp).next;
            let val = (*hp).val;
            (*hp).next = self.free_head;
            self.free_head = h;
            (*self.ptr).next = n;
            self.set_prev(n, 0);
            self.len -= 1;
            Some(val)
        }
    }

    #[inline(always)]
    pub fn pop_back(&mut self) -> Option<i64> {
        unsafe {
            let t = (*self.ptr).prev;
            if t == 0 {
                return None;
            }
            let tp = self.ptr.byte_add(t as usize);
            let p = (*tp).prev;
            let val = (*tp).val;
            (*tp).next = self.free_head;
            self.free_head = t;
            (*self.ptr).prev = p;
            self.set_next(p, 0);
            self.len -= 1;
            Some(val)
        }
    }

    #[inline(always)]
    pub fn move_to_front(&mut self, node: u64) {
        unsafe {
            let x = node as u32;
            let head = (*self.ptr).next;
            if x == head {
                return;
            }
            let xp = self.ptr.byte_add(x as usize);
            let n = (*xp).next;
            let p = (*xp).prev;
            (*xp).next = head;
            (*xp).prev = 0;
            self.set_next(p, n);
            self.set_prev(n, p);
            self.set_prev(head, x);
            (*self.ptr).next = x;
        }
    }

    #[inline(always)]
    pub fn front(&self) -> u64 {
        unsafe { (*self.ptr).next as u64 }
    }

    #[inline(always)]
    pub fn back(&self) -> u64 {
        unsafe { (*self.ptr).prev as u64 }
    }

    #[inline(always)]
    pub fn next(&self, node: u64) -> u64 {
        unsafe { *self.ptr.cast::<u8>().add(node as usize).cast::<u32>() as u64 }
    }

    #[inline(always)]
    pub fn prev(&self, node: u64) -> u64 {
        unsafe { *self.ptr.cast::<u8>().add(4).add(node as usize).cast::<u32>() as u64 }
    }

    #[inline(always)]
    pub fn get(&self, node: u64) -> i64 {
        unsafe { *self.ptr.cast::<u8>().add(8).add(node as usize).cast::<i64>() }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }
}

impl Default for DList {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DList {
    fn drop(&mut self) {
        let layout = Layout::from_size_align(self.cap_bytes as usize, align_of::<Node>()).unwrap();
        unsafe {
            alloc::dealloc(self.ptr.cast::<u8>(), layout);
        }
    }
}
