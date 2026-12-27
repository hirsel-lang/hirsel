use std::alloc::{self, Layout};
use std::mem::MaybeUninit;
use std::ptr;

// Tower height parameters:
// p = 3/8 (within [1/8, 1/2], close to theoretical optimum 1/e ≈ 0.368)
// MAX_HEIGHT = 24: (8/3)^24 ≈ 1.64e10 >= 2^32, and <= 64.
const MAX_HEIGHT: usize = 24;

// Cache-line alignment for slab allocations on Apple M3 (128-byte cache lines).
const SLAB_ALIGN: usize = 128;

// Node header layout:
//   offset  0: val: i64
//   offset  8: key: i64
//   offset 16: next: [*mut Node; height]  (variable-length inline tower)
//
// Placing `key` directly adjacent to `next[0..]` minimizes cache-line straddling
// during search traversals while keeping `val` in the same 24-byte footprint as
// `key` and `next[0]` for single-miss point hits and range scans.
//
// IMPORTANT: Never form `&Node` or `&mut Node` references, as their provenance
// would be limited to `size_of::<Node>()` (16 bytes). All accesses go through
// raw pointers (`*const Node` / `*mut Node`).
#[repr(C)]
struct Node {
    val: i64,
    key: i64,
}

const NODE_NEXT_OFFSET: usize = 16;

#[repr(C)]
struct HeaderNode {
    val: i64,
    key: i64,
    next: [*mut Node; MAX_HEIGHT],
}

#[inline(always)]
unsafe fn node_val(node: *const Node) -> i64 {
    unsafe { ptr::addr_of!((*node).val).read() }
}

#[inline(always)]
unsafe fn node_set_val(node: *mut Node, val: i64) {
    unsafe { ptr::addr_of_mut!((*node).val).write(val) }
}

#[inline(always)]
unsafe fn node_key(node: *const Node) -> i64 {
    unsafe { ptr::addr_of!((*node).key).read() }
}

#[inline(always)]
unsafe fn node_set_key(node: *mut Node, key: i64) {
    unsafe { ptr::addr_of_mut!((*node).key).write(key) }
}

#[inline(always)]
unsafe fn node_next(node: *const Node, lvl: usize) -> *mut Node {
    unsafe {
        let links = (node as *const u8).add(NODE_NEXT_OFFSET) as *const *mut Node;
        links.add(lvl).read()
    }
}

#[inline(always)]
unsafe fn node_next_const(node: *const Node, lvl: usize) -> *const Node {
    unsafe { node_next(node, lvl).cast_const() }
}

#[inline(always)]
unsafe fn node_set_next(node: *mut Node, lvl: usize, next: *mut Node) {
    unsafe {
        let links = (node as *mut u8).add(NODE_NEXT_OFFSET) as *mut *mut Node;
        links.add(lvl).write(next);
    }
}

// Self-contained WyRand 64-bit PRNG seeded with a fixed constant.
struct Rng {
    state: u64,
}

impl Rng {
    #[inline(always)]
    const fn new() -> Self {
        Self {
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    #[inline(always)]
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0xA076_1D64_78BD_642F);
        let t = (self.state as u128)
            .wrapping_mul((self.state ^ 0xE703_7ED1_A0B4_28DB) as u128);
        ((t >> 64) as u64) ^ (t as u64)
    }

    // Draw tower height from Geometric(p = 3/8), starting at 1, capped at MAX_HEIGHT.
    // Processes 16 independent 3-bit trials in parallel across 4-bit nibbles without
    // carries or branches on the 99.999985% fast path.
    #[inline(always)]
    fn random_height(&mut self) -> usize {
        const NIB0: u64 = 0x1111_1111_1111_1111;
        let r = self.next_u64();
        // For each 4-bit lane, low 3 bits (b2, b1, b0) satisfy value >= 3 iff b2 | (b1 & b0).
        // That bit is 1 with probability 5/8 (stop) and 0 with probability 3/8 (promote).
        let stop = ((r >> 2) | ((r >> 1) & r)) & NIB0;
        if stop != 0 {
            1 + (stop.trailing_zeros() >> 2) as usize
        } else {
            self.random_height_tall()
        }
    }

    #[cold]
    #[inline(never)]
    fn random_height_tall(&mut self) -> usize {
        const NIB0: u64 = 0x1111_1111_1111_1111;
        let r = self.next_u64();
        let stop = ((r >> 2) | ((r >> 1) & r)) & NIB0;
        let extra = (stop.trailing_zeros() >> 2) as usize;
        (17 + extra).min(MAX_HEIGHT)
    }
}

// Segregated slab allocator for nodes of a single exact tower height.
//
// Keeping each height class in its own contiguous slabs prevents the numerous
// height-1 and height-2 nodes from polluting the cache lines of tall nodes
// (height >= 4 fit wholly inside the 4 MB L2 cache at N = 1.25M).
//
// Freed nodes are recycled in LIFO order via an intrusive singly-linked free list
// stored in the first 8 bytes of each free slot.
struct HeightPool {
    free_head: *mut Node,
    bump_ptr: *mut Node,
    bump_end: *mut Node,
    slabs: Vec<(*mut u8, Layout)>,
    next_cap: u32,
    max_cap: u32,
    stride: u16,
}

impl HeightPool {
    fn new(height: usize) -> Self {
        let stride = NODE_NEXT_OFFSET + height * size_of::<*mut Node>();
        let max_cap = match height {
            1 => 65_536,
            2 => 32_768,
            3 => 16_384,
            _ => 4_096,
        };
        Self {
            free_head: ptr::null_mut(),
            bump_ptr: ptr::null_mut(),
            bump_end: ptr::null_mut(),
            slabs: Vec::new(),
            next_cap: 16,
            max_cap,
            stride: stride as u16,
        }
    }

    #[inline(always)]
    fn alloc(&mut self) -> *mut Node {
        if !self.free_head.is_null() {
            let node = self.free_head;
            self.free_head = unsafe { *(node as *const *mut Node) };
            return node;
        }
        if self.bump_ptr != self.bump_end {
            let node = self.bump_ptr;
            self.bump_ptr = unsafe { (node as *mut u8).add(self.stride as usize) as *mut Node };
            return node;
        }
        self.alloc_slow()
    }

    #[cold]
    #[inline(never)]
    fn alloc_slow(&mut self) -> *mut Node {
        let cap = self.next_cap as usize;
        let stride = self.stride as usize;
        let bytes = cap * stride;
        let layout = Layout::from_size_align(bytes, SLAB_ALIGN).unwrap();
        let ptr = unsafe { alloc::alloc(layout) };
        if ptr.is_null() {
            alloc::handle_alloc_error(layout);
        }
        self.slabs.push((ptr, layout));
        self.next_cap = (self.next_cap.saturating_mul(2)).min(self.max_cap);
        self.bump_ptr = unsafe { ptr.add(stride) as *mut Node };
        self.bump_end = unsafe { ptr.add(bytes) as *mut Node };
        ptr as *mut Node
    }

    #[inline(always)]
    fn free(&mut self, node: *mut Node) {
        unsafe {
            *(node as *mut *mut Node) = self.free_head;
        }
        self.free_head = node;
    }
}

impl Drop for HeightPool {
    fn drop(&mut self) {
        for &(ptr, layout) in &self.slabs {
            unsafe { alloc::dealloc(ptr, layout) };
        }
    }
}

pub struct SkipList {
    height: usize,
    len: usize,
    rng: Rng,
    header: HeaderNode,
    pools: [HeightPool; MAX_HEIGHT],
}

impl SkipList {
    pub fn new() -> Self {
        Self {
            height: 0,
            len: 0,
            rng: Rng::new(),
            header: HeaderNode {
                val: 0,
                key: 0,
                next: [ptr::null_mut(); MAX_HEIGHT],
            },
            pools: std::array::from_fn(|i| HeightPool::new(i + 1)),
        }
    }

    #[inline]
    pub fn insert(&mut self, key: i64, value: i64) -> bool {
        let old_height = self.height;
        let header_ptr = ptr::addr_of_mut!(self.header) as *mut Node;

        if old_height == 0 {
            let new_h = self.rng.random_height();
            let new_node = self.pools[new_h - 1].alloc();
            unsafe {
                node_set_val(new_node, value);
                node_set_key(new_node, key);
                for lvl in 0..new_h {
                    node_set_next(new_node, lvl, ptr::null_mut());
                    node_set_next(header_ptr, lvl, new_node);
                }
            }
            self.height = new_h;
            self.len = 1;
            return true;
        }

        let mut update = [MaybeUninit::<*mut Node>::uninit(); MAX_HEIGHT];
        let mut curr = header_ptr;
        let mut fence: *mut Node = ptr::null_mut();

        // Upper levels (old_height - 1 down to 1).
        for lvl in (1..old_height).rev() {
            loop {
                let next = unsafe { node_next(curr, lvl) };
                if next == fence {
                    break;
                }
                let k = unsafe { node_key(next) };
                if k < key {
                    curr = next;
                } else {
                    if k == key {
                        unsafe { node_set_val(next, value) };
                        return false;
                    }
                    fence = next;
                    break;
                }
            }
            update[lvl].write(curr);
        }

        // Level 0 (constant-offset link access; `curr` is update[0] and `fence` is curr.next[0]).
        loop {
            let next = unsafe { node_next(curr, 0) };
            if next == fence {
                break;
            }
            let k = unsafe { node_key(next) };
            if k < key {
                curr = next;
            } else {
                if k == key {
                    unsafe { node_set_val(next, value) };
                    return false;
                }
                fence = next;
                break;
            }
        }

        let new_h = self.rng.random_height();
        let new_node = self.pools[new_h - 1].alloc();
        unsafe {
            node_set_val(new_node, value);
            node_set_key(new_node, key);
            node_set_next(new_node, 0, fence);
            node_set_next(curr, 0, new_node);
        }

        if new_h > 1 {
            let shared = new_h.min(old_height);
            for lvl in 1..shared {
                let pred = unsafe { update[lvl].assume_init() };
                unsafe {
                    let old_next = node_next(pred, lvl);
                    node_set_next(new_node, lvl, old_next);
                    node_set_next(pred, lvl, new_node);
                }
            }
            if new_h > old_height {
                for lvl in old_height..new_h {
                    unsafe {
                        node_set_next(new_node, lvl, ptr::null_mut());
                        node_set_next(header_ptr, lvl, new_node);
                    }
                }
                self.height = new_h;
            }
        }

        self.len += 1;
        true
    }

    #[inline]
    pub fn get(&self, key: i64) -> Option<i64> {
        let h = self.height;
        if h == 0 {
            return None;
        }
        let mut curr = ptr::addr_of!(self.header) as *const Node;
        let mut fence: *const Node = ptr::null();

        for lvl in (1..h).rev() {
            loop {
                let next = unsafe { node_next_const(curr, lvl) };
                if next == fence {
                    break;
                }
                let k = unsafe { node_key(next) };
                if k < key {
                    curr = next;
                } else {
                    if k == key {
                        return Some(unsafe { node_val(next) });
                    }
                    fence = next;
                    break;
                }
            }
        }

        loop {
            let next = unsafe { node_next_const(curr, 0) };
            if next == fence {
                return None;
            }
            let k = unsafe { node_key(next) };
            if k < key {
                curr = next;
            } else {
                if k == key {
                    return Some(unsafe { node_val(next) });
                }
                return None;
            }
        }
    }

    #[inline]
    pub fn remove(&mut self, key: i64) -> bool {
        let old_height = self.height;
        if old_height == 0 {
            return false;
        }
        let header_ptr = ptr::addr_of_mut!(self.header) as *mut Node;

        // Direct head check: if `key` is <= the minimum key in the list, we either
        // know immediately it is absent or unlink the head node directly from header.
        let first = unsafe { node_next(header_ptr, 0) };
        let first_key = unsafe { node_key(first) };
        if key <= first_key {
            if key < first_key {
                return false;
            }
            let mut lvl = 0usize;
            while lvl < old_height && unsafe { node_next(header_ptr, lvl) } == first {
                unsafe {
                    node_set_next(header_ptr, lvl, node_next(first, lvl));
                }
                lvl += 1;
            }
            if lvl == old_height {
                let mut h = old_height;
                while h > 0 && unsafe { node_next(header_ptr, h - 1) }.is_null() {
                    h -= 1;
                }
                self.height = h;
            }
            self.len -= 1;
            self.pools[lvl - 1].free(first);
            return true;
        }

        let mut update = [MaybeUninit::<*mut Node>::uninit(); MAX_HEIGHT];
        let mut curr = header_ptr;
        let mut fence: *mut Node = ptr::null_mut();
        let mut found: *mut Node = ptr::null_mut();
        let mut found_height: usize = 0;

        for lvl in (1..old_height).rev() {
            loop {
                let next = unsafe { node_next(curr, lvl) };
                if next == fence {
                    break;
                }
                let k = unsafe { node_key(next) };
                if k < key {
                    curr = next;
                } else {
                    if k == key {
                        found = next;
                        found_height = lvl + 1;
                    }
                    fence = next;
                    break;
                }
            }
            update[lvl].write(curr);
        }

        loop {
            let next = unsafe { node_next(curr, 0) };
            if next == fence {
                break;
            }
            let k = unsafe { node_key(next) };
            if k < key {
                curr = next;
            } else {
                if k == key {
                    found = next;
                    found_height = 1;
                }
                break;
            }
        }

        if found.is_null() {
            return false;
        }

        unsafe {
            node_set_next(curr, 0, node_next(found, 0));
        }

        if found_height > 1 {
            for lvl in 1..found_height {
                let pred = unsafe { update[lvl].assume_init() };
                unsafe {
                    node_set_next(pred, lvl, node_next(found, lvl));
                }
            }
        }

        if found_height == old_height {
            let mut h = old_height;
            while h > 0 && unsafe { node_next(header_ptr, h - 1) }.is_null() {
                h -= 1;
            }
            self.height = h;
        }

        self.len -= 1;
        self.pools[found_height - 1].free(found);
        true
    }

    #[inline]
    pub fn range(&self, lo: i64, hi: i64, out_keys: &mut [i64], out_vals: &mut [i64]) -> usize {
        let limit = out_keys.len().min(out_vals.len());
        let h = self.height;
        if limit == 0 || lo > hi || h == 0 {
            return 0;
        }

        let mut curr = ptr::addr_of!(self.header) as *const Node;
        let mut fence: *const Node = ptr::null();

        'search: {
            for lvl in (1..h).rev() {
                loop {
                    let next = unsafe { node_next_const(curr, lvl) };
                    if next == fence {
                        break;
                    }
                    let k = unsafe { node_key(next) };
                    if k < lo {
                        curr = next;
                    } else {
                        fence = next;
                        if k == lo {
                            break 'search;
                        }
                        break;
                    }
                }
            }

            loop {
                let next = unsafe { node_next_const(curr, 0) };
                if next == fence {
                    break;
                }
                if unsafe { node_key(next) } < lo {
                    curr = next;
                } else {
                    fence = next;
                    break;
                }
            }
        }

        let mut node = fence;
        let mut count = 0usize;
        let keys_ptr = out_keys.as_mut_ptr();
        let vals_ptr = out_vals.as_mut_ptr();

        while !node.is_null() && count < limit {
            let k = unsafe { node_key(node) };
            if k > hi {
                break;
            }
            let next = unsafe { node_next_const(node, 0) };
            let v = unsafe { node_val(node) };
            unsafe {
                keys_ptr.add(count).write(k);
                vals_ptr.add(count).write(v);
            }
            count += 1;
            node = next;
        }

        count
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn height(&self) -> usize {
        self.height
    }

    pub fn level_count(&self, level: usize) -> usize {
        if level >= self.height {
            return 0;
        }
        let header_ptr = ptr::addr_of!(self.header) as *const Node;
        let mut curr = unsafe { node_next(header_ptr, level) };
        let mut count = 0usize;
        while !curr.is_null() {
            count += 1;
            curr = unsafe { node_next(curr, level) };
        }
        count
    }
}
