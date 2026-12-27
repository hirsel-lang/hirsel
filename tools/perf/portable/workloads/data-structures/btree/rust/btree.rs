use std::mem::MaybeUninit;
use std::ptr;

const T: usize = 16;
const MIN_KEYS: usize = T - 1; // 15
const MAX_KEYS: usize = 2 * T - 1; // 31
const MAX_CHILDREN: usize = 2 * T; // 32
const SPLIT_LEFT: usize = T; // 16
const SPLIT_RIGHT: usize = T - 1; // 15
const NONE: u32 = u32::MAX;
const MAX_HEIGHT: usize = 16;

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    key: i64,
    val: i64,
}

/// 512 bytes = 4 x 128-byte cache lines on Apple M3.
/// `entries[0..len]` hold sorted live entries.
/// `entries[len..32].key` ALWAYS hold `i64::MAX` as sentinel padding.
/// `entries[31].val` stores `len` (in `0..=31`).
#[repr(C, align(128))]
struct LeafNode {
    entries: [Entry; 32],
}

impl LeafNode {
    #[inline(always)]
    fn len(&self) -> usize {
        unsafe { self.entries.get_unchecked(31).val as usize }
    }

    #[inline(always)]
    fn set_len(&mut self, len: usize) {
        unsafe {
            self.entries.get_unchecked_mut(31).val = len as i64;
        }
    }

    #[inline(always)]
    fn init_sentinel_tail(&mut self, from: usize, len: usize) {
        let mut i = from;
        while i < MAX_KEYS {
            unsafe {
                *self.entries.get_unchecked_mut(i) = Entry {
                    key: i64::MAX,
                    val: 0,
                };
            }
            i += 1;
        }
        unsafe {
            *self.entries.get_unchecked_mut(31) = Entry {
                key: i64::MAX,
                val: len as i64,
            };
        }
    }

    #[inline(always)]
    fn clear_sentinels(&mut self, from: usize, to: usize) {
        let mut i = from;
        while i < to {
            unsafe {
                self.entries.get_unchecked_mut(i).key = i64::MAX;
            }
            i += 1;
        }
    }
}

/// 640 bytes = 5 x 128-byte cache lines on Apple M3.
/// Hot descent lines (CL0..CL2 = 384 bytes): `keys`, `len`, `children`.
/// Cold value lines (CL3..CL4 = 256 bytes): `vals`, only touched on internal hit/edit.
/// `keys[len..31]` ALWAYS hold `i64::MAX` as sentinel padding.
#[repr(C, align(128))]
struct InternalNode {
    keys: [i64; MAX_KEYS],
    len: u32,
    _pad: u32,
    children: [u32; MAX_CHILDREN],
    vals: [i64; MAX_KEYS],
    _pad2: u64,
}

impl InternalNode {
    #[inline(always)]
    fn fill_sentinels(&mut self, from: usize, to: usize) {
        let mut i = from;
        while i < to {
            unsafe {
                *self.keys.get_unchecked_mut(i) = i64::MAX;
            }
            i += 1;
        }
    }
}

/// Arena pool with intrusive LIFO free list stored in freed slots.
struct Pool<T> {
    slots: Vec<MaybeUninit<T>>,
    free_head: u32,
}

impl<T> Pool<T> {
    #[inline(always)]
    fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_head: NONE,
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let idx = self.slots.len();
        let new_cap = if idx == 0 { 16 } else { idx * 2 };
        self.slots.reserve_exact(new_cap - idx);
    }

    #[inline(always)]
    fn alloc_raw(&mut self) -> (u32, bool) {
        let head = self.free_head;
        if head != NONE {
            unsafe {
                let ptr = self.slots.as_ptr().add(head as usize) as *const u32;
                self.free_head = *ptr;
            }
            return (head, false);
        }
        let idx = self.slots.len();
        if idx == self.slots.capacity() {
            self.grow();
        }
        unsafe {
            self.slots.set_len(idx + 1);
        }
        (idx as u32, true)
    }

    #[inline(always)]
    fn alloc_leaf(&mut self) -> u32 {
        self.alloc_raw().0
    }

    #[inline(always)]
    fn alloc_internal(&mut self) -> u32 {
        let (idx, fresh) = self.alloc_raw();
        if fresh {
            unsafe {
                ptr::write_bytes(self.slots.as_mut_ptr().add(idx as usize), 0, 1);
            }
        }
        idx
    }

    #[inline(always)]
    fn free(&mut self, idx: u32) {
        unsafe {
            let ptr = self.slots.as_mut_ptr().add(idx as usize) as *mut u32;
            *ptr = self.free_head;
        }
        self.free_head = idx;
    }

    #[inline(always)]
    fn as_ptr(&self) -> *const T {
        self.slots.as_ptr() as *const T
    }

    #[inline(always)]
    fn as_mut_ptr(&mut self) -> *mut T {
        self.slots.as_mut_ptr() as *mut T
    }

    #[inline(always)]
    unsafe fn get_ref(&self, idx: u32) -> &T {
        unsafe { &*self.as_ptr().add(idx as usize) }
    }

    #[inline(always)]
    unsafe fn get_mut(&mut self, idx: u32) -> &mut T {
        unsafe { &mut *self.as_mut_ptr().add(idx as usize) }
    }
}

/// Branchless linear count of keys strictly less than `key` in an internal node.
/// Auto-vectorizes cleanly to 128-bit NEON on Apple M3; touches CL0 and CL1 in parallel.
#[inline(always)]
fn search_internal_keys(keys: &[i64; MAX_KEYS], key: i64) -> usize {
    let mut count = 0usize;
    for &k in keys {
        count += (k < key) as usize;
    }
    count
}

/// Branchless 4-way parallel count of entries with `e.key < key` in a leaf node.
/// Issues loads to all 4 cache lines (CL0..CL3) in parallel, avoiding a second serial
/// DRAM miss when reading `entries[idx].val` or shifting entries on insert/delete.
/// Always returns a value in `0..=31` because `entries[31].key == i64::MAX`.
#[inline(always)]
fn search_leaf_entries(entries: &[Entry; 32], key: i64) -> usize {
    let mut c0 = 0usize;
    let mut c1 = 0usize;
    let mut c2 = 0usize;
    let mut c3 = 0usize;
    let mut i = 0;
    while i < 32 {
        unsafe {
            c0 += (entries.get_unchecked(i).key < key) as usize;
            c1 += (entries.get_unchecked(i + 1).key < key) as usize;
            c2 += (entries.get_unchecked(i + 2).key < key) as usize;
            c3 += (entries.get_unchecked(i + 3).key < key) as usize;
        }
        i += 4;
    }
    (c0 + c1) + (c2 + c3)
}

/// De-interleave `Entry` slice into separate `dst_k` and `dst_v` slices with full
/// Rust `noalias` guarantees so LLVM emits ARM64 NEON `ld2` + `str` without alias checks.
#[inline(always)]
fn copy_entries_split(src: &[Entry], dst_k: &mut [i64], dst_v: &mut [i64]) {
    let n = src.len();
    let mut i = 0;
    while i < n {
        unsafe {
            let e = *src.get_unchecked(i);
            *dst_k.get_unchecked_mut(i) = e.key;
            *dst_v.get_unchecked_mut(i) = e.val;
        }
        i += 1;
    }
}

#[derive(Clone, Copy)]
struct PathFrame {
    node: u32,
    pos: u32,
}

pub struct BTree {
    leaves: Pool<LeafNode>,
    internals: Pool<InternalNode>,
    root: u32,
    height: u32,
    len: usize,
}

impl BTree {
    pub fn new() -> Self {
        Self {
            leaves: Pool::new(),
            internals: Pool::new(),
            root: NONE,
            height: 0,
            len: 0,
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn height(&self) -> usize {
        self.height as usize
    }

    pub fn get(&self, key: i64) -> Option<i64> {
        let mut rem = self.height;
        if rem == 0 {
            return None;
        }
        let internals = self.internals.as_ptr();
        let leaves = self.leaves.as_ptr();
        let mut node_idx = self.root;

        while rem > 1 {
            let node = unsafe { &*internals.add(node_idx as usize) };
            let idx = search_internal_keys(&node.keys, key);
            if idx < MAX_KEYS && unsafe { *node.keys.get_unchecked(idx) } == key {
                if key != i64::MAX || idx < node.len as usize {
                    return Some(unsafe { *node.vals.get_unchecked(idx) });
                }
            }
            node_idx = unsafe { *node.children.get_unchecked(idx) };
            rem -= 1;
        }

        let leaf = unsafe { &*leaves.add(node_idx as usize) };
        let idx = search_leaf_entries(&leaf.entries, key);
        let k = unsafe { leaf.entries.get_unchecked(idx).key };
        if k == key && (key != i64::MAX || idx < leaf.len()) {
            Some(unsafe { leaf.entries.get_unchecked(idx).val })
        } else {
            None
        }
    }

    pub fn insert(&mut self, key: i64, value: i64) -> bool {
        if self.height == 0 {
            let leaf_idx = self.leaves.alloc_leaf();
            let leaf = unsafe { self.leaves.get_mut(leaf_idx) };
            unsafe {
                *leaf.entries.get_unchecked_mut(0) = Entry { key, val: value };
            }
            leaf.init_sentinel_tail(1, 1);
            self.root = leaf_idx;
            self.height = 1;
            self.len = 1;
            return true;
        }

        let mut path = [PathFrame { node: 0, pos: 0 }; MAX_HEIGHT];
        let mut depth = 0usize;
        let mut node_idx = self.root;
        let mut rem = self.height;
        let mut rightmost = true;

        let internals = self.internals.as_mut_ptr();
        while rem > 1 {
            let node = unsafe { &mut *internals.add(node_idx as usize) };
            let n = node.len as usize;
            let idx = if rightmost && key > unsafe { *node.keys.get_unchecked(n - 1) } {
                n
            } else {
                rightmost = false;
                let idx = search_internal_keys(&node.keys, key);
                if idx < MAX_KEYS && unsafe { *node.keys.get_unchecked(idx) } == key {
                    if key != i64::MAX || idx < n {
                        unsafe {
                            *node.vals.get_unchecked_mut(idx) = value;
                        }
                        return false;
                    }
                }
                idx
            };
            unsafe {
                *path.get_unchecked_mut(depth) = PathFrame {
                    node: node_idx,
                    pos: idx as u32,
                };
            }
            depth += 1;
            node_idx = unsafe { *node.children.get_unchecked(idx) };
            rem -= 1;
        }

        // At leaf
        let leaf = unsafe { self.leaves.get_mut(node_idx) };
        let n = leaf.len();
        let idx = if rightmost && key > unsafe { leaf.entries.get_unchecked(n - 1).key } {
            n
        } else {
            let idx = search_leaf_entries(&leaf.entries, key);
            let k = unsafe { leaf.entries.get_unchecked(idx).key };
            if k == key && (key != i64::MAX || idx < n) {
                unsafe {
                    leaf.entries.get_unchecked_mut(idx).val = value;
                }
                return false;
            }
            idx
        };

        self.len += 1;

        if n < MAX_KEYS {
            unsafe {
                let base = leaf.entries.as_mut_ptr();
                if idx < n {
                    ptr::copy(base.add(idx), base.add(idx + 1), n - idx);
                }
                *base.add(idx) = Entry { key, val: value };
            }
            leaf.set_len(n + 1);
            return true;
        }

        self.insert_split_leaf(&path, depth, node_idx, idx, key, value);
        true
    }

    #[cold]
    #[inline(never)]
    fn insert_split_leaf(
        &mut self,
        path: &[PathFrame; MAX_HEIGHT],
        mut depth: usize,
        leaf_idx: u32,
        idx: usize,
        key: i64,
        value: i64,
    ) {
        // Leaf is full (n == 31): split 16 left + 1 median + 15 right.
        let right_idx = self.leaves.alloc_leaf();
        let (mut promote_key, mut promote_val) = unsafe {
            let base = self.leaves.as_mut_ptr();
            let left = &mut *base.add(leaf_idx as usize);
            let right = &mut *base.add(right_idx as usize);
            let lp = left.entries.as_mut_ptr();
            let rp = right.entries.as_mut_ptr();

            let med = if idx < SPLIT_LEFT {
                let med = *lp.add(SPLIT_LEFT - 1);
                ptr::copy_nonoverlapping(lp.add(SPLIT_LEFT), rp, SPLIT_RIGHT);
                if idx < SPLIT_LEFT - 1 {
                    ptr::copy(lp.add(idx), lp.add(idx + 1), SPLIT_LEFT - 1 - idx);
                }
                *lp.add(idx) = Entry { key, val: value };
                med
            } else if idx == SPLIT_LEFT {
                ptr::copy_nonoverlapping(lp.add(SPLIT_LEFT), rp, SPLIT_RIGHT);
                Entry { key, val: value }
            } else {
                let med = *lp.add(SPLIT_LEFT);
                let rpos = idx - (SPLIT_LEFT + 1);
                if rpos > 0 {
                    ptr::copy_nonoverlapping(lp.add(SPLIT_LEFT + 1), rp, rpos);
                }
                *rp.add(rpos) = Entry { key, val: value };
                let tail = MAX_KEYS - idx;
                if tail > 0 {
                    ptr::copy_nonoverlapping(lp.add(idx), rp.add(rpos + 1), tail);
                }
                med
            };

            left.clear_sentinels(SPLIT_LEFT, MAX_KEYS);
            left.set_len(SPLIT_LEFT);
            right.init_sentinel_tail(SPLIT_RIGHT, SPLIT_RIGHT);
            (med.key, med.val)
        };
        let mut promote_right = right_idx;

        // Propagate splits upward.
        while depth > 0 {
            depth -= 1;
            let frame = unsafe { *path.get_unchecked(depth) };
            let p_idx = frame.node;
            let pos = frame.pos as usize;
            let parent = unsafe { self.internals.get_mut(p_idx) };
            let pn = parent.len as usize;

            if pn < MAX_KEYS {
                unsafe {
                    let kp = parent.keys.as_mut_ptr();
                    let vp = parent.vals.as_mut_ptr();
                    let cp = parent.children.as_mut_ptr();
                    if pos < pn {
                        ptr::copy(kp.add(pos), kp.add(pos + 1), pn - pos);
                        ptr::copy(vp.add(pos), vp.add(pos + 1), pn - pos);
                        ptr::copy(cp.add(pos + 1), cp.add(pos + 2), pn - pos);
                    }
                    *kp.add(pos) = promote_key;
                    *vp.add(pos) = promote_val;
                    *cp.add(pos + 1) = promote_right;
                }
                parent.len = (pn + 1) as u32;
                return;
            }

            // Parent internal node is full (pn == 31): split 16 left + 1 median + 15 right.
            let new_right_idx = self.internals.alloc_internal();
            let (next_k, next_v) = unsafe {
                let base = self.internals.as_mut_ptr();
                let left = &mut *base.add(p_idx as usize);
                let right = &mut *base.add(new_right_idx as usize);

                let lkp = left.keys.as_mut_ptr();
                let lvp = left.vals.as_mut_ptr();
                let lcp = left.children.as_mut_ptr();
                let rkp = right.keys.as_mut_ptr();
                let rvp = right.vals.as_mut_ptr();
                let rcp = right.children.as_mut_ptr();

                let (mk, mv) = if pos < SPLIT_LEFT {
                    let mk = *lkp.add(SPLIT_LEFT - 1);
                    let mv = *lvp.add(SPLIT_LEFT - 1);
                    ptr::copy_nonoverlapping(lkp.add(SPLIT_LEFT), rkp, SPLIT_RIGHT);
                    ptr::copy_nonoverlapping(lvp.add(SPLIT_LEFT), rvp, SPLIT_RIGHT);
                    ptr::copy_nonoverlapping(lcp.add(SPLIT_LEFT), rcp, SPLIT_RIGHT + 1);

                    if pos < SPLIT_LEFT - 1 {
                        ptr::copy(lkp.add(pos), lkp.add(pos + 1), SPLIT_LEFT - 1 - pos);
                        ptr::copy(lvp.add(pos), lvp.add(pos + 1), SPLIT_LEFT - 1 - pos);
                    }
                    ptr::copy(lcp.add(pos + 1), lcp.add(pos + 2), SPLIT_LEFT - 1 - pos);
                    *lkp.add(pos) = promote_key;
                    *lvp.add(pos) = promote_val;
                    *lcp.add(pos + 1) = promote_right;
                    (mk, mv)
                } else if pos == SPLIT_LEFT {
                    ptr::copy_nonoverlapping(lkp.add(SPLIT_LEFT), rkp, SPLIT_RIGHT);
                    ptr::copy_nonoverlapping(lvp.add(SPLIT_LEFT), rvp, SPLIT_RIGHT);
                    *rcp = promote_right;
                    ptr::copy_nonoverlapping(lcp.add(SPLIT_LEFT + 1), rcp.add(1), SPLIT_RIGHT);
                    (promote_key, promote_val)
                } else {
                    let mk = *lkp.add(SPLIT_LEFT);
                    let mv = *lvp.add(SPLIT_LEFT);
                    let rpos = pos - (SPLIT_LEFT + 1);
                    if rpos > 0 {
                        ptr::copy_nonoverlapping(lkp.add(SPLIT_LEFT + 1), rkp, rpos);
                        ptr::copy_nonoverlapping(lvp.add(SPLIT_LEFT + 1), rvp, rpos);
                    }
                    *rkp.add(rpos) = promote_key;
                    *rvp.add(rpos) = promote_val;
                    let tail = MAX_KEYS - pos;
                    if tail > 0 {
                        ptr::copy_nonoverlapping(lkp.add(pos), rkp.add(rpos + 1), tail);
                        ptr::copy_nonoverlapping(lvp.add(pos), rvp.add(rpos + 1), tail);
                    }
                    ptr::copy_nonoverlapping(lcp.add(SPLIT_LEFT + 1), rcp, rpos + 1);
                    *rcp.add(rpos + 1) = promote_right;
                    if tail > 0 {
                        ptr::copy_nonoverlapping(lcp.add(pos + 1), rcp.add(rpos + 2), tail);
                    }
                    (mk, mv)
                };

                left.fill_sentinels(SPLIT_LEFT, MAX_KEYS);
                left.len = SPLIT_LEFT as u32;
                right.fill_sentinels(SPLIT_RIGHT, MAX_KEYS);
                right.len = SPLIT_RIGHT as u32;
                (mk, mv)
            };

            promote_key = next_k;
            promote_val = next_v;
            promote_right = new_right_idx;
        }

        // Split reached root: create a new root internal node.
        let new_root_idx = self.internals.alloc_internal();
        let new_root = unsafe { self.internals.get_mut(new_root_idx) };
        unsafe {
            *new_root.keys.get_unchecked_mut(0) = promote_key;
            *new_root.vals.get_unchecked_mut(0) = promote_val;
            *new_root.children.get_unchecked_mut(0) = self.root;
            *new_root.children.get_unchecked_mut(1) = promote_right;
        }
        new_root.fill_sentinels(1, MAX_KEYS);
        new_root.len = 1;
        self.root = new_root_idx;
        self.height += 1;
    }

    pub fn remove(&mut self, key: i64) -> bool {
        if self.height == 0 {
            return false;
        }

        let mut path = [PathFrame { node: 0, pos: 0 }; MAX_HEIGHT];
        let mut depth = 0usize;
        let mut node_idx = self.root;
        let mut rem = self.height;
        let mut leftmost = true;

        let internals = self.internals.as_ptr();
        while rem > 1 {
            let node = unsafe { &*internals.add(node_idx as usize) };
            let idx = if leftmost && key < unsafe { *node.keys.get_unchecked(0) } {
                0
            } else {
                leftmost = false;
                let idx = search_internal_keys(&node.keys, key);
                if idx < MAX_KEYS && unsafe { *node.keys.get_unchecked(idx) } == key {
                    if key != i64::MAX || idx < node.len as usize {
                        self.remove_from_internal(&mut path, depth, node_idx, idx, rem);
                        return true;
                    }
                }
                idx
            };

            unsafe {
                *path.get_unchecked_mut(depth) = PathFrame {
                    node: node_idx,
                    pos: idx as u32,
                };
            }
            depth += 1;
            node_idx = unsafe { *node.children.get_unchecked(idx) };
            rem -= 1;
        }

        // At leaf
        let leaf = unsafe { self.leaves.get_mut(node_idx) };
        let n = leaf.len();
        let idx = if leftmost && unsafe { leaf.entries.get_unchecked(0).key } == key {
            0
        } else {
            let idx = search_leaf_entries(&leaf.entries, key);
            let k = unsafe { leaf.entries.get_unchecked(idx).key };
            if k != key || (key == i64::MAX && idx >= n) {
                return false;
            }
            idx
        };

        // Remove entry at `idx` from leaf.
        unsafe {
            let base = leaf.entries.as_mut_ptr();
            if idx + 1 < n {
                ptr::copy(base.add(idx + 1), base.add(idx), n - 1 - idx);
            }
            (*base.add(n - 1)).key = i64::MAX;
        }
        leaf.set_len(n - 1);
        self.len -= 1;

        if depth == 0 {
            // Root is a leaf.
            if n - 1 == 0 {
                self.leaves.free(node_idx);
                self.root = NONE;
                self.height = 0;
            }
            return true;
        }

        if n - 1 < MIN_KEYS {
            self.rebalance_after_leaf_underflow(&path, depth, node_idx);
        }
        true
    }

    #[cold]
    #[inline(never)]
    fn remove_from_internal(
        &mut self,
        path: &mut [PathFrame; MAX_HEIGHT],
        mut depth: usize,
        node_idx: u32,
        idx: usize,
        rem: u32,
    ) {
        // Replace with in-order predecessor (rightmost entry of `children[idx]`),
        // then pop that last entry from its leaf with zero shifting.
        unsafe {
            *path.get_unchecked_mut(depth) = PathFrame {
                node: node_idx,
                pos: idx as u32,
            };
        }
        depth += 1;

        let internals = self.internals.as_ptr();
        let mut cur = unsafe { *(*internals.add(node_idx as usize)).children.get_unchecked(idx) };
        let mut sub_rem = rem - 1;
        while sub_rem > 1 {
            let sub = unsafe { &*internals.add(cur as usize) };
            let last_child_pos = sub.len;
            unsafe {
                *path.get_unchecked_mut(depth) = PathFrame {
                    node: cur,
                    pos: last_child_pos,
                };
            }
            depth += 1;
            cur = unsafe { *sub.children.get_unchecked(last_child_pos as usize) };
            sub_rem -= 1;
        }

        let pred_leaf = unsafe { self.leaves.get_mut(cur) };
        let ln = pred_leaf.len();
        let pred = unsafe { *pred_leaf.entries.get_unchecked(ln - 1) };
        unsafe {
            pred_leaf.entries.get_unchecked_mut(ln - 1).key = i64::MAX;
        }
        pred_leaf.set_len(ln - 1);

        let target = unsafe { self.internals.get_mut(node_idx) };
        unsafe {
            *target.keys.get_unchecked_mut(idx) = pred.key;
            *target.vals.get_unchecked_mut(idx) = pred.val;
        }
        self.len -= 1;

        if ln - 1 < MIN_KEYS {
            self.rebalance_after_leaf_underflow(path, depth, cur);
        }
    }

    #[cold]
    #[inline(never)]
    fn rebalance_after_leaf_underflow(
        &mut self,
        path: &[PathFrame; MAX_HEIGHT],
        mut depth: usize,
        under_leaf: u32,
    ) {
        // Step 1: Fix leaf underflow (`under_leaf` has MIN_KEYS - 1 = 14 entries).
        depth -= 1;
        let frame = unsafe { *path.get_unchecked(depth) };
        let p_idx = frame.node;
        let pos = frame.pos as usize;

        let merged_removed_sep = unsafe {
            let parent = self.internals.get_mut(p_idx);
            let lbase = self.leaves.as_mut_ptr();

            if pos > 0 {
                let left_idx = *parent.children.get_unchecked(pos - 1);
                let left = &mut *lbase.add(left_idx as usize);
                let right = &mut *lbase.add(under_leaf as usize);
                let s_len = left.len();

                if s_len > MIN_KEYS {
                    // Borrow `shift` entries from left leaf sibling.
                    let shift = (s_len - (MIN_KEYS - 1)) >> 1;
                    let lp = left.entries.as_mut_ptr();
                    let rp = right.entries.as_mut_ptr();

                    ptr::copy(rp, rp.add(shift), MIN_KEYS - 1);
                    *rp.add(shift - 1) = Entry {
                        key: *parent.keys.get_unchecked(pos - 1),
                        val: *parent.vals.get_unchecked(pos - 1),
                    };
                    if shift > 1 {
                        ptr::copy_nonoverlapping(lp.add(s_len - shift + 1), rp, shift - 1);
                    }
                    let new_sep = *lp.add(s_len - shift);
                    *parent.keys.get_unchecked_mut(pos - 1) = new_sep.key;
                    *parent.vals.get_unchecked_mut(pos - 1) = new_sep.val;

                    left.clear_sentinels(s_len - shift, s_len);
                    left.set_len(s_len - shift);
                    right.set_len((MIN_KEYS - 1) + shift);
                    return;
                } else {
                    // Merge left (15) + sep (1) + right (14) into left (30), free right.
                    let lp = left.entries.as_mut_ptr();
                    let rp = right.entries.as_ptr();
                    *lp.add(MIN_KEYS) = Entry {
                        key: *parent.keys.get_unchecked(pos - 1),
                        val: *parent.vals.get_unchecked(pos - 1),
                    };
                    ptr::copy_nonoverlapping(rp, lp.add(MIN_KEYS + 1), MIN_KEYS - 1);
                    left.set_len(2 * MIN_KEYS);
                    self.leaves.free(under_leaf);
                    pos - 1
                }
            } else {
                // pos == 0: check right leaf sibling (`children[1]`).
                let right_idx = *parent.children.get_unchecked(1);
                let left = &mut *lbase.add(under_leaf as usize);
                let right = &mut *lbase.add(right_idx as usize);
                let s_len = right.len();

                if s_len > MIN_KEYS {
                    // Borrow `shift` entries from right leaf sibling.
                    let shift = (s_len - (MIN_KEYS - 1)) >> 1;
                    let lp = left.entries.as_mut_ptr();
                    let rp = right.entries.as_mut_ptr();

                    *lp.add(MIN_KEYS - 1) = Entry {
                        key: *parent.keys.get_unchecked(0),
                        val: *parent.vals.get_unchecked(0),
                    };
                    if shift > 1 {
                        ptr::copy_nonoverlapping(rp, lp.add(MIN_KEYS), shift - 1);
                    }
                    let new_sep = *rp.add(shift - 1);
                    *parent.keys.get_unchecked_mut(0) = new_sep.key;
                    *parent.vals.get_unchecked_mut(0) = new_sep.val;

                    ptr::copy(rp.add(shift), rp, s_len - shift);
                    right.clear_sentinels(s_len - shift, s_len);
                    left.set_len((MIN_KEYS - 1) + shift);
                    right.set_len(s_len - shift);
                    return;
                } else {
                    // Merge left (14) + sep (1) + right (15) into left (30), free right.
                    let lp = left.entries.as_mut_ptr();
                    let rp = right.entries.as_ptr();
                    *lp.add(MIN_KEYS - 1) = Entry {
                        key: *parent.keys.get_unchecked(0),
                        val: *parent.vals.get_unchecked(0),
                    };
                    ptr::copy_nonoverlapping(rp, lp.add(MIN_KEYS), MIN_KEYS);
                    left.set_len(2 * MIN_KEYS);
                    self.leaves.free(right_idx);
                    0
                }
            }
        };

        // Remove separator `merged_removed_sep` and `children[merged_removed_sep + 1]` from `p_idx`,
        // then fix internal underflows upward if needed.
        let mut cur_idx = p_idx;
        let mut rem_sep = merged_removed_sep;

        loop {
            let new_len = unsafe {
                let node = self.internals.get_mut(cur_idx);
                let pn = node.len as usize;
                let kp = node.keys.as_mut_ptr();
                let vp = node.vals.as_mut_ptr();
                let cp = node.children.as_mut_ptr();
                if rem_sep + 1 < pn {
                    ptr::copy(kp.add(rem_sep + 1), kp.add(rem_sep), pn - 1 - rem_sep);
                    ptr::copy(vp.add(rem_sep + 1), vp.add(rem_sep), pn - 1 - rem_sep);
                    ptr::copy(cp.add(rem_sep + 2), cp.add(rem_sep + 1), pn - 1 - rem_sep);
                }
                *kp.add(pn - 1) = i64::MAX;
                node.len = (pn - 1) as u32;
                pn - 1
            };

            if depth == 0 {
                // `cur_idx` is the root internal node.
                if new_len == 0 {
                    let only_child =
                        unsafe { *self.internals.get_ref(cur_idx).children.get_unchecked(0) };
                    self.internals.free(cur_idx);
                    self.root = only_child;
                    self.height -= 1;
                }
                return;
            }

            if new_len >= MIN_KEYS {
                return;
            }

            // Internal node `cur_idx` underflowed (new_len == 14).
            depth -= 1;
            let pframe = unsafe { *path.get_unchecked(depth) };
            let parent_idx = pframe.node;
            let pos = pframe.pos as usize;

            let ibase = self.internals.as_mut_ptr();
            rem_sep = unsafe {
                let parent = &mut *ibase.add(parent_idx as usize);

                if pos > 0 {
                    let left_idx = *parent.children.get_unchecked(pos - 1);
                    let left = &mut *ibase.add(left_idx as usize);
                    let right = &mut *ibase.add(cur_idx as usize);
                    let s_len = left.len as usize;

                    if s_len > MIN_KEYS {
                        let shift = (s_len - (MIN_KEYS - 1)) >> 1;
                        let lkp = left.keys.as_mut_ptr();
                        let lvp = left.vals.as_mut_ptr();
                        let lcp = left.children.as_mut_ptr();
                        let rkp = right.keys.as_mut_ptr();
                        let rvp = right.vals.as_mut_ptr();
                        let rcp = right.children.as_mut_ptr();

                        ptr::copy(rkp, rkp.add(shift), MIN_KEYS - 1);
                        ptr::copy(rvp, rvp.add(shift), MIN_KEYS - 1);
                        ptr::copy(rcp, rcp.add(shift), MIN_KEYS);

                        *rkp.add(shift - 1) = *parent.keys.get_unchecked(pos - 1);
                        *rvp.add(shift - 1) = *parent.vals.get_unchecked(pos - 1);
                        if shift > 1 {
                            ptr::copy_nonoverlapping(lkp.add(s_len - shift + 1), rkp, shift - 1);
                            ptr::copy_nonoverlapping(lvp.add(s_len - shift + 1), rvp, shift - 1);
                        }
                        ptr::copy_nonoverlapping(lcp.add(s_len - shift + 1), rcp, shift);

                        *parent.keys.get_unchecked_mut(pos - 1) = *lkp.add(s_len - shift);
                        *parent.vals.get_unchecked_mut(pos - 1) = *lvp.add(s_len - shift);

                        left.fill_sentinels(s_len - shift, s_len);
                        left.len = (s_len - shift) as u32;
                        right.len = ((MIN_KEYS - 1) + shift) as u32;
                        return;
                    } else {
                        // Merge left (15) + sep (1) + right (14) into left (30), free right (`cur_idx`).
                        let lkp = left.keys.as_mut_ptr();
                        let lvp = left.vals.as_mut_ptr();
                        let lcp = left.children.as_mut_ptr();
                        let rkp = right.keys.as_ptr();
                        let rvp = right.vals.as_ptr();
                        let rcp = right.children.as_ptr();

                        *lkp.add(MIN_KEYS) = *parent.keys.get_unchecked(pos - 1);
                        *lvp.add(MIN_KEYS) = *parent.vals.get_unchecked(pos - 1);
                        ptr::copy_nonoverlapping(rkp, lkp.add(MIN_KEYS + 1), MIN_KEYS - 1);
                        ptr::copy_nonoverlapping(rvp, lvp.add(MIN_KEYS + 1), MIN_KEYS - 1);
                        ptr::copy_nonoverlapping(rcp, lcp.add(MIN_KEYS + 1), MIN_KEYS);
                        left.len = (2 * MIN_KEYS) as u32;
                        self.internals.free(cur_idx);
                        pos - 1
                    }
                } else {
                    let right_idx = *parent.children.get_unchecked(1);
                    let left = &mut *ibase.add(cur_idx as usize);
                    let right = &mut *ibase.add(right_idx as usize);
                    let s_len = right.len as usize;

                    if s_len > MIN_KEYS {
                        let shift = (s_len - (MIN_KEYS - 1)) >> 1;
                        let lkp = left.keys.as_mut_ptr();
                        let lvp = left.vals.as_mut_ptr();
                        let lcp = left.children.as_mut_ptr();
                        let rkp = right.keys.as_mut_ptr();
                        let rvp = right.vals.as_mut_ptr();
                        let rcp = right.children.as_mut_ptr();

                        *lkp.add(MIN_KEYS - 1) = *parent.keys.get_unchecked(0);
                        *lvp.add(MIN_KEYS - 1) = *parent.vals.get_unchecked(0);
                        if shift > 1 {
                            ptr::copy_nonoverlapping(rkp, lkp.add(MIN_KEYS), shift - 1);
                            ptr::copy_nonoverlapping(rvp, lvp.add(MIN_KEYS), shift - 1);
                        }
                        ptr::copy_nonoverlapping(rcp, lcp.add(MIN_KEYS), shift);

                        *parent.keys.get_unchecked_mut(0) = *rkp.add(shift - 1);
                        *parent.vals.get_unchecked_mut(0) = *rvp.add(shift - 1);

                        ptr::copy(rkp.add(shift), rkp, s_len - shift);
                        ptr::copy(rvp.add(shift), rvp, s_len - shift);
                        ptr::copy(rcp.add(shift), rcp, s_len + 1 - shift);

                        right.fill_sentinels(s_len - shift, s_len);
                        left.len = ((MIN_KEYS - 1) + shift) as u32;
                        right.len = (s_len - shift) as u32;
                        return;
                    } else {
                        // Merge left (14) + sep (1) + right (15) into left (30), free right.
                        let lkp = left.keys.as_mut_ptr();
                        let lvp = left.vals.as_mut_ptr();
                        let lcp = left.children.as_mut_ptr();
                        let rkp = right.keys.as_ptr();
                        let rvp = right.vals.as_ptr();
                        let rcp = right.children.as_ptr();

                        *lkp.add(MIN_KEYS - 1) = *parent.keys.get_unchecked(0);
                        *lvp.add(MIN_KEYS - 1) = *parent.vals.get_unchecked(0);
                        ptr::copy_nonoverlapping(rkp, lkp.add(MIN_KEYS), MIN_KEYS);
                        ptr::copy_nonoverlapping(rvp, lvp.add(MIN_KEYS), MIN_KEYS);
                        ptr::copy_nonoverlapping(rcp, lcp.add(MIN_KEYS), MIN_KEYS + 1);
                        left.len = (2 * MIN_KEYS) as u32;
                        self.internals.free(right_idx);
                        0
                    }
                }
            };

            cur_idx = parent_idx;
        }
    }

    pub fn range(&self, lo: i64, hi: i64, out_keys: &mut [i64], out_vals: &mut [i64]) -> usize {
        let limit = out_keys.len().min(out_vals.len());
        if limit == 0 || lo > hi || self.height == 0 {
            return 0;
        }
        let mut ctx = RangeCtx {
            internals: self.internals.as_ptr(),
            leaves: self.leaves.as_ptr(),
            out_k: out_keys.as_mut_ptr(),
            out_v: out_vals.as_mut_ptr(),
            written: 0,
            limit,
        };
        unsafe {
            ctx.range_start(self.root, self.height - 1, lo, hi);
        }
        ctx.written
    }
}

struct RangeCtx {
    internals: *const InternalNode,
    leaves: *const LeafNode,
    out_k: *mut i64,
    out_v: *mut i64,
    written: usize,
    limit: usize,
}

impl RangeCtx {
    #[inline(always)]
    unsafe fn emit_leaf_all(&mut self, leaf_idx: u32) -> bool {
        unsafe {
            let leaf = &*self.leaves.add(leaf_idx as usize);
            let n = leaf.len();
            let rem = self.limit - self.written;
            let take = if n < rem { n } else { rem };
            let src = std::slice::from_raw_parts(leaf.entries.as_ptr(), take);
            let dst_k = std::slice::from_raw_parts_mut(self.out_k.add(self.written), take);
            let dst_v = std::slice::from_raw_parts_mut(self.out_v.add(self.written), take);
            copy_entries_split(src, dst_k, dst_v);
            self.written += take;
            self.written == self.limit
        }
    }

    #[inline(always)]
    unsafe fn emit_leaf_hi(&mut self, leaf_idx: u32, hi: i64) -> bool {
        unsafe {
            let leaf = &*self.leaves.add(leaf_idx as usize);
            let n = leaf.len();
            let ep = leaf.entries.as_ptr();
            if (*ep.add(n - 1)).key <= hi {
                return self.emit_leaf_all(leaf_idx);
            }
            let ok = self.out_k.add(self.written);
            let ov = self.out_v.add(self.written);
            let rem = self.limit - self.written;
            let max_i = if n < rem { n } else { rem };
            let mut i = 0;
            while i < max_i {
                let e = *ep.add(i);
                if e.key > hi {
                    self.written += i;
                    return true;
                }
                *ok.add(i) = e.key;
                *ov.add(i) = e.val;
                i += 1;
            }
            self.written += i;
            true
        }
    }

    /// Emit all entries in a subtree whose keys are guaranteed within `[lo, hi]`.
    /// Returns `true` if `limit` was reached.
    unsafe fn range_all(&mut self, node_idx: u32, level: u32) -> bool {
        unsafe {
            if level == 0 {
                return self.emit_leaf_all(node_idx);
            }
            let node = &*self.internals.add(node_idx as usize);
            let n = node.len as usize;
            if level == 1 {
                for j in 0..n {
                    if self.emit_leaf_all(*node.children.get_unchecked(j)) {
                        return true;
                    }
                    *self.out_k.add(self.written) = *node.keys.get_unchecked(j);
                    *self.out_v.add(self.written) = *node.vals.get_unchecked(j);
                    self.written += 1;
                    if self.written == self.limit {
                        return true;
                    }
                }
                return self.emit_leaf_all(*node.children.get_unchecked(n));
            }
            for j in 0..n {
                if self.range_all(*node.children.get_unchecked(j), level - 1) {
                    return true;
                }
                *self.out_k.add(self.written) = *node.keys.get_unchecked(j);
                *self.out_v.add(self.written) = *node.vals.get_unchecked(j);
                self.written += 1;
                if self.written == self.limit {
                    return true;
                }
            }
            self.range_all(*node.children.get_unchecked(n), level - 1)
        }
    }

    /// Emit entries `<= hi` in a subtree whose keys are all guaranteed `>= lo`.
    /// Returns `true` if `hi` was exceeded or `limit` was reached.
    unsafe fn range_hi(&mut self, node_idx: u32, level: u32, hi: i64) -> bool {
        unsafe {
            if level == 0 {
                return self.emit_leaf_hi(node_idx, hi);
            }
            let node = &*self.internals.add(node_idx as usize);
            let n = node.len as usize;
            if level == 1 {
                for j in 0..n {
                    let k = *node.keys.get_unchecked(j);
                    if k <= hi {
                        if self.emit_leaf_all(*node.children.get_unchecked(j)) {
                            return true;
                        }
                        *self.out_k.add(self.written) = k;
                        *self.out_v.add(self.written) = *node.vals.get_unchecked(j);
                        self.written += 1;
                        if self.written == self.limit {
                            return true;
                        }
                    } else {
                        self.emit_leaf_hi(*node.children.get_unchecked(j), hi);
                        return true;
                    }
                }
                return self.emit_leaf_hi(*node.children.get_unchecked(n), hi);
            }
            for j in 0..n {
                let k = *node.keys.get_unchecked(j);
                if k <= hi {
                    if self.range_all(*node.children.get_unchecked(j), level - 1) {
                        return true;
                    }
                    *self.out_k.add(self.written) = k;
                    *self.out_v.add(self.written) = *node.vals.get_unchecked(j);
                    self.written += 1;
                    if self.written == self.limit {
                        return true;
                    }
                } else {
                    self.range_hi(*node.children.get_unchecked(j), level - 1, hi);
                    return true;
                }
            }
            self.range_hi(*node.children.get_unchecked(n), level - 1, hi)
        }
    }

    /// Initial descent finding `lo`, emitting entries in `[lo, hi]`.
    /// Returns `true` if `hi` was exceeded or `limit` was reached.
    unsafe fn range_start(&mut self, node_idx: u32, level: u32, lo: i64, hi: i64) -> bool {
        unsafe {
            if level == 0 {
                let leaf = &*self.leaves.add(node_idx as usize);
                let n = leaf.len();
                let start = search_leaf_entries(&leaf.entries, lo);
                if start >= n {
                    return false;
                }
                let ep = leaf.entries.as_ptr();
                let rem = self.limit - self.written;
                let avail = n - start;
                let max_i = if avail < rem { avail } else { rem };
                if (*ep.add(n - 1)).key <= hi {
                    let src = std::slice::from_raw_parts(ep.add(start), max_i);
                    let dst_k =
                        std::slice::from_raw_parts_mut(self.out_k.add(self.written), max_i);
                    let dst_v =
                        std::slice::from_raw_parts_mut(self.out_v.add(self.written), max_i);
                    copy_entries_split(src, dst_k, dst_v);
                    self.written += max_i;
                    return self.written == self.limit;
                }
                let ok = self.out_k.add(self.written);
                let ov = self.out_v.add(self.written);
                let mut i = 0;
                while i < max_i {
                    let e = *ep.add(start + i);
                    if e.key > hi {
                        self.written += i;
                        return true;
                    }
                    *ok.add(i) = e.key;
                    *ov.add(i) = e.val;
                    i += 1;
                }
                self.written += i;
                return true;
            }

            let node = &*self.internals.add(node_idx as usize);
            let n = node.len as usize;
            let start = search_internal_keys(&node.keys, lo);

            // Only descend into `children[start]` if `keys[start] != lo`
            // (if `keys[start] == lo`, all keys in `children[start]` are `< lo`).
            if start == n || *node.keys.get_unchecked(start) != lo {
                if self.range_start(*node.children.get_unchecked(start), level - 1, lo, hi) {
                    return true;
                }
            }

            for j in start..n {
                let k = *node.keys.get_unchecked(j);
                if k > hi {
                    return true;
                }
                *self.out_k.add(self.written) = k;
                *self.out_v.add(self.written) = *node.vals.get_unchecked(j);
                self.written += 1;
                if self.written == self.limit {
                    return true;
                }
                let child = *node.children.get_unchecked(j + 1);
                if j + 1 < n && *node.keys.get_unchecked(j + 1) <= hi {
                    if self.range_all(child, level - 1) {
                        return true;
                    }
                } else {
                    if self.range_hi(child, level - 1, hi) {
                        return true;
                    }
                }
            }
            false
        }
    }
}
