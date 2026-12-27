use std::mem::{MaybeUninit, size_of};
use std::ptr;

// ============================================================================
// NodeRef: 32-bit tagged index (3-bit tag + 29-bit arena index)
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
#[repr(transparent)]
struct NodeRef(u32);

const TAG_SHIFT: u32 = 29;
const IDX_MASK: u32 = (1u32 << TAG_SHIFT) - 1;

const TAG_LEAF: u32 = 0;
const TAG_N2: u32 = 1;
const TAG_N8: u32 = 2;
const TAG_N16: u32 = 3;
const TAG_N48: u32 = 4;
const TAG_N256: u32 = 5;

const NONE: NodeRef = NodeRef(u32::MAX);

impl NodeRef {
    #[inline(always)]
    const fn new(tag: u32, idx: u32) -> Self {
        Self((tag << TAG_SHIFT) | idx)
    }

    #[inline(always)]
    const fn tag(self) -> u32 {
        self.0 >> TAG_SHIFT
    }

    #[inline(always)]
    const fn idx(self) -> usize {
        (self.0 & IDX_MASK) as usize
    }

    #[inline(always)]
    const fn idx_u32(self) -> u32 {
        self.0 & IDX_MASK
    }
}

// ============================================================================
// LabelSlot & LabelPool: inline up to 7 tail bytes (= 8-byte edge labels),
// spilled to size-classed slab pools with O(1) intrusive freelists for 8..=254
// ============================================================================

const INLINE_CAP: usize = 7;

#[derive(Copy, Clone)]
#[repr(C)]
struct LabelSlot {
    // If len <= 7: data[0..len] stores label[1..] inline.
    // If len > 7:  data[0..4] stores u32 slot index in the LabelPool class for `len`.
    data: [u8; 7],
    len: u8,
}

const _: () = assert!(size_of::<LabelSlot>() == 8);

impl LabelSlot {
    #[inline(always)]
    const fn empty() -> Self {
        Self { data: [0; 7], len: 0 }
    }

    #[inline(always)]
    fn handle(&self) -> u32 {
        u32::from_ne_bytes([self.data[0], self.data[1], self.data[2], self.data[3]])
    }

    #[inline(always)]
    fn from_inline(bytes: &[u8]) -> Self {
        let mut s = Self { data: [0; 7], len: bytes.len() as u8 };
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), s.data.as_mut_ptr(), bytes.len());
        }
        s
    }

    #[inline(always)]
    fn from_spilled(handle: u32, len: usize) -> Self {
        let h = handle.to_ne_bytes();
        Self {
            data: [h[0], h[1], h[2], h[3], 0, 0, 0],
            len: len as u8,
        }
    }
}

struct SlabPool<const N: usize> {
    items: Vec<[u8; N]>,
    free_head: u32,
}

impl<const N: usize> SlabPool<N> {
    #[inline]
    fn new() -> Self {
        Self { items: Vec::new(), free_head: u32::MAX }
    }

    #[inline]
    fn alloc(&mut self, bytes: &[u8]) -> u32 {
        let idx = if self.free_head != u32::MAX {
            let i = self.free_head;
            unsafe {
                let slot = self.items.as_mut_ptr().add(i as usize);
                self.free_head = u32::from_ne_bytes([
                    (*slot)[0],
                    (*slot)[1],
                    (*slot)[2],
                    (*slot)[3],
                ]);
                ptr::copy_nonoverlapping(bytes.as_ptr(), (*slot).as_mut_ptr(), bytes.len());
            }
            i
        } else {
            let i = self.items.len() as u32;
            let mut buf = [0u8; N];
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), buf.as_mut_ptr(), bytes.len());
            }
            self.items.push(buf);
            i
        };
        idx
    }

    #[inline]
    fn free(&mut self, idx: u32) {
        let h = self.free_head.to_ne_bytes();
        unsafe {
            let slot = self.items.get_unchecked_mut(idx as usize);
            slot[0] = h[0];
            slot[1] = h[1];
            slot[2] = h[2];
            slot[3] = h[3];
        }
        self.free_head = idx;
    }

    #[inline(always)]
    unsafe fn ptr(&self, idx: u32) -> *const u8 {
        unsafe { self.items.as_ptr().add(idx as usize) as *const u8 }
    }
}

struct LabelPool {
    p16: SlabPool<16>,
    p32: SlabPool<32>,
    p64: SlabPool<64>,
    p128: SlabPool<128>,
    p256: SlabPool<256>,
}

impl LabelPool {
    fn new() -> Self {
        Self {
            p16: SlabPool::new(),
            p32: SlabPool::new(),
            p64: SlabPool::new(),
            p128: SlabPool::new(),
            p256: SlabPool::new(),
        }
    }

    #[inline(always)]
    fn make(&mut self, bytes: &[u8]) -> LabelSlot {
        let len = bytes.len();
        if len <= INLINE_CAP {
            LabelSlot::from_inline(bytes)
        } else {
            self.make_spilled(bytes)
        }
    }

    #[cold]
    #[inline(never)]
    fn make_spilled(&mut self, bytes: &[u8]) -> LabelSlot {
        let len = bytes.len();
        let handle = if len <= 16 {
            self.p16.alloc(bytes)
        } else if len <= 32 {
            self.p32.alloc(bytes)
        } else if len <= 64 {
            self.p64.alloc(bytes)
        } else if len <= 128 {
            self.p128.alloc(bytes)
        } else {
            self.p256.alloc(bytes)
        };
        LabelSlot::from_spilled(handle, len)
    }

    #[inline(always)]
    fn release(&mut self, slot: LabelSlot) {
        if slot.len as usize > INLINE_CAP {
            self.release_spilled(slot);
        }
    }

    #[cold]
    #[inline(never)]
    fn release_spilled(&mut self, slot: LabelSlot) {
        let len = slot.len as usize;
        let handle = slot.handle();
        if len <= 16 {
            self.p16.free(handle);
        } else if len <= 32 {
            self.p32.free(handle);
        } else if len <= 64 {
            self.p64.free(handle);
        } else if len <= 128 {
            self.p128.free(handle);
        } else {
            self.p256.free(handle);
        }
    }

    #[cold]
    #[inline(never)]
    fn spilled_ptr(&self, slot: &LabelSlot) -> *const u8 {
        let len = slot.len as usize;
        let handle = slot.handle();
        unsafe {
            if len <= 16 {
                self.p16.ptr(handle)
            } else if len <= 32 {
                self.p32.ptr(handle)
            } else if len <= 64 {
                self.p64.ptr(handle)
            } else if len <= 128 {
                self.p128.ptr(handle)
            } else {
                self.p256.ptr(handle)
            }
        }
    }

    #[inline(always)]
    fn label_ptr<'a>(&'a self, slot: &'a LabelSlot) -> *const u8 {
        if slot.len as usize <= INLINE_CAP {
            slot.data.as_ptr()
        } else {
            self.spilled_ptr(slot)
        }
    }
}

// ============================================================================
// Fast byte comparisons (no external calls for short inline tails)
// ============================================================================

#[inline(always)]
unsafe fn bytes_eq_short(a: *const u8, b: *const u8, len: usize) -> bool {
    // Precondition: 1 <= len <= 7.
    unsafe {
        if len >= 4 {
            let a0 = (a as *const u32).read_unaligned();
            let b0 = (b as *const u32).read_unaligned();
            let a1 = (a.add(len - 4) as *const u32).read_unaligned();
            let b1 = (b.add(len - 4) as *const u32).read_unaligned();
            return (a0 ^ b0) | (a1 ^ b1) == 0;
        }
        if len >= 2 {
            let a0 = (a as *const u16).read_unaligned();
            let b0 = (b as *const u16).read_unaligned();
            let a1 = *a.add(len - 1);
            let b1 = *b.add(len - 1);
            return a0 == b0 && a1 == b1;
        }
        *a == *b
    }
}

#[cold]
#[inline(never)]
unsafe fn bytes_eq_long(a: *const u8, b: *const u8, len: usize) -> bool {
    // Precondition: len >= 8.
    unsafe {
        let mut i = 0;
        while i + 8 <= len {
            let x = (a.add(i) as *const u64).read_unaligned();
            let y = (b.add(i) as *const u64).read_unaligned();
            if x != y {
                return false;
            }
            i += 8;
        }
        let x = (a.add(len - 8) as *const u64).read_unaligned();
        let y = (b.add(len - 8) as *const u64).read_unaligned();
        x == y
    }
}

impl LabelPool {
    #[inline(always)]
    unsafe fn eq_nonzero(&self, slot: &LabelSlot, other: *const u8, len: usize) -> bool {
        // Precondition: 1 <= len <= slot.len as usize.
        unsafe {
            if slot.len as usize <= INLINE_CAP {
                bytes_eq_short(slot.data.as_ptr(), other, len)
            } else {
                self.eq_spilled(slot, other, len)
            }
        }
    }

    #[cold]
    #[inline(never)]
    unsafe fn eq_spilled(&self, slot: &LabelSlot, other: *const u8, len: usize) -> bool {
        unsafe {
            let p = self.spilled_ptr(slot);
            if len <= INLINE_CAP {
                bytes_eq_short(p, other, len)
            } else {
                bytes_eq_long(p, other, len)
            }
        }
    }

    #[inline(always)]
    unsafe fn lcp_nonzero(&self, slot: &LabelSlot, other: *const u8, max_len: usize) -> usize {
        // Precondition: max_len >= 1 && max_len <= slot.len as usize.
        unsafe {
            if slot.len as usize <= INLINE_CAP {
                let a = slot.data.as_ptr();
                let mut i = 0;
                while i < max_len && *a.add(i) == *other.add(i) {
                    i += 1;
                }
                i
            } else {
                self.lcp_spilled(slot, other, max_len)
            }
        }
    }

    #[cold]
    #[inline(never)]
    unsafe fn lcp_spilled(&self, slot: &LabelSlot, other: *const u8, max_len: usize) -> usize {
        unsafe { common_prefix_len_ptr(self.spilled_ptr(slot), other, max_len) }
    }
}

#[inline(always)]
unsafe fn common_prefix_len_ptr(a: *const u8, b: *const u8, n: usize) -> usize {
    unsafe {
        let mut i = 0;
        while i + 8 <= n {
            let x = u64::from_le_bytes((a.add(i) as *const [u8; 8]).read_unaligned());
            let y = u64::from_le_bytes((b.add(i) as *const [u8; 8]).read_unaligned());
            let diff = x ^ y;
            if diff != 0 {
                return i + (diff.trailing_zeros() as usize >> 3);
            }
            i += 8;
        }
        while i < n && *a.add(i) == *b.add(i) {
            i += 1;
        }
        i
    }
}

// ============================================================================
// Node Arenas with Intrusive Freelists (zero extra memory on free)
// ============================================================================

struct NodePool<T> {
    items: Vec<T>,
    free_head: u32,
}

impl<T> NodePool<T> {
    #[inline]
    fn new() -> Self {
        Self { items: Vec::new(), free_head: u32::MAX }
    }

    #[inline(always)]
    fn alloc(&mut self, val: T) -> u32 {
        if self.free_head != u32::MAX {
            let idx = self.free_head;
            unsafe {
                let slot = self.items.as_mut_ptr().add(idx as usize);
                self.free_head = *(slot as *const u32);
                ptr::write(slot, val);
            }
            idx
        } else {
            let idx = self.items.len() as u32;
            self.items.push(val);
            idx
        }
    }

    #[inline(always)]
    fn free(&mut self, idx: u32) {
        unsafe {
            let slot = self.items.as_mut_ptr().add(idx as usize) as *mut u32;
            *slot = self.free_head;
        }
        self.free_head = idx;
    }

    #[inline(always)]
    unsafe fn get_unchecked(&self, idx: usize) -> &T {
        unsafe { self.items.get_unchecked(idx) }
    }

    #[inline(always)]
    unsafe fn get_unchecked_mut(&mut self, idx: usize) -> &mut T {
        unsafe { self.items.get_unchecked_mut(idx) }
    }
}

// ============================================================================
// Node Classes (Cache-line aligned for Apple M3 128-byte cache lines)
// ============================================================================

// Leaf: 0 children, always has_val = true, subtree_count = 1.
// 16 bytes -> 8 per cache line, zero straddling.
#[repr(C, align(16))]
struct Leaf {
    val: i64,
    label: LabelSlot,
}
const _: () = assert!(size_of::<Leaf>() == 16);

// Node2: 1 or 2 children. When num_children == 1, keys[1] == keys[0] for branch-minimal lookup.
// 32 bytes -> 4 per cache line, zero straddling.
#[repr(C, align(32))]
struct Node2 {
    val: i64,
    children: [NodeRef; 2],
    subtree_count: u32,
    label: LabelSlot,
    keys: [u8; 2],
    num_children: u8,
    has_val: u8,
}
const _: () = assert!(size_of::<Node2>() == 32);

impl Node2 {
    #[inline(always)]
    fn find_child(&self, byte: u8) -> NodeRef {
        if self.keys[0] == byte {
            self.children[0]
        } else if self.keys[1] == byte {
            self.children[1]
        } else {
            NONE
        }
    }

    #[inline(always)]
    fn replace_child(&mut self, byte: u8, new_child: NodeRef) {
        if self.keys[0] == byte {
            self.children[0] = new_child;
        } else {
            self.children[1] = new_child;
        }
    }
}

// Node8: 2..=8 children. Sorted keys padded with 0xFF for branchless lower_bound.
// 64 bytes -> 2 per cache line, zero straddling.
#[repr(C, align(64))]
struct Node8 {
    val: i64,
    children: [NodeRef; 8],
    keys: [u8; 8],
    subtree_count: u32,
    label: LabelSlot,
    num_children: u8,
    has_val: u8,
    _pad: [u8; 2],
}
const _: () = assert!(size_of::<Node8>() == 64);

#[inline(always)]
fn lower_bound_8(keys: &[u8; 8], byte: u8) -> usize {
    let mut pos: u8 = 0;
    let mut i = 0;
    while i < 8 {
        pos += (keys[i] < byte) as u8;
        i += 1;
    }
    pos as usize
}

impl Node8 {
    #[inline(always)]
    fn find_child(&self, byte: u8) -> NodeRef {
        let pos = lower_bound_8(&self.keys, byte);
        if pos < self.num_children as usize && unsafe { *self.keys.get_unchecked(pos) } == byte {
            unsafe { *self.children.get_unchecked(pos) }
        } else {
            NONE
        }
    }

    #[inline(always)]
    fn replace_child(&mut self, byte: u8, new_child: NodeRef) {
        let pos = lower_bound_8(&self.keys, byte);
        unsafe {
            *self.children.get_unchecked_mut(pos) = new_child;
        }
    }

    #[inline(always)]
    fn insert_child(&mut self, byte: u8, child: NodeRef) {
        let cnt = self.num_children as usize;
        let pos = lower_bound_8(&self.keys, byte);
        unsafe {
            ptr::copy(self.keys.as_ptr().add(pos), self.keys.as_mut_ptr().add(pos + 1), cnt - pos);
            ptr::copy(
                self.children.as_ptr().add(pos),
                self.children.as_mut_ptr().add(pos + 1),
                cnt - pos,
            );
            *self.keys.get_unchecked_mut(pos) = byte;
            *self.children.get_unchecked_mut(pos) = child;
        }
        self.num_children = (cnt + 1) as u8;
    }

    #[inline(always)]
    fn remove_child(&mut self, byte: u8) {
        let cnt = self.num_children as usize;
        let pos = lower_bound_8(&self.keys, byte);
        unsafe {
            ptr::copy(
                self.keys.as_ptr().add(pos + 1),
                self.keys.as_mut_ptr().add(pos),
                cnt - 1 - pos,
            );
            ptr::copy(
                self.children.as_ptr().add(pos + 1),
                self.children.as_mut_ptr().add(pos),
                cnt - 1 - pos,
            );
            *self.keys.get_unchecked_mut(cnt - 1) = 0xFF;
        }
        self.num_children = (cnt - 1) as u8;
    }
}

// Node16: 7..=16 children. Sorted keys padded with 0xFF for auto-vectorized lower_bound.
// 128 bytes -> 1 per cache line, zero straddling.
#[repr(C, align(128))]
struct Node16 {
    val: i64,
    subtree_count: u32,
    num_children: u8,
    has_val: u8,
    _pad0: [u8; 2],
    keys: [u8; 16],
    children: [NodeRef; 16],
    label: LabelSlot,
    _pad1: [u8; 24],
}
const _: () = assert!(size_of::<Node16>() == 128);

#[inline(always)]
fn lower_bound_16(keys: &[u8; 16], byte: u8) -> usize {
    let mut pos: u8 = 0;
    let mut i = 0;
    while i < 16 {
        pos += (keys[i] < byte) as u8;
        i += 1;
    }
    pos as usize
}

impl Node16 {
    #[inline(always)]
    fn find_child(&self, byte: u8) -> NodeRef {
        let pos = lower_bound_16(&self.keys, byte);
        if pos < self.num_children as usize && unsafe { *self.keys.get_unchecked(pos) } == byte {
            unsafe { *self.children.get_unchecked(pos) }
        } else {
            NONE
        }
    }

    #[inline(always)]
    fn replace_child(&mut self, byte: u8, new_child: NodeRef) {
        let pos = lower_bound_16(&self.keys, byte);
        unsafe {
            *self.children.get_unchecked_mut(pos) = new_child;
        }
    }

    #[inline(always)]
    fn insert_child(&mut self, byte: u8, child: NodeRef) {
        let cnt = self.num_children as usize;
        let pos = lower_bound_16(&self.keys, byte);
        unsafe {
            ptr::copy(self.keys.as_ptr().add(pos), self.keys.as_mut_ptr().add(pos + 1), cnt - pos);
            ptr::copy(
                self.children.as_ptr().add(pos),
                self.children.as_mut_ptr().add(pos + 1),
                cnt - pos,
            );
            *self.keys.get_unchecked_mut(pos) = byte;
            *self.children.get_unchecked_mut(pos) = child;
        }
        self.num_children = (cnt + 1) as u8;
    }

    #[inline(always)]
    fn remove_child(&mut self, byte: u8) {
        let cnt = self.num_children as usize;
        let pos = lower_bound_16(&self.keys, byte);
        unsafe {
            ptr::copy(
                self.keys.as_ptr().add(pos + 1),
                self.keys.as_mut_ptr().add(pos),
                cnt - 1 - pos,
            );
            ptr::copy(
                self.children.as_ptr().add(pos + 1),
                self.children.as_mut_ptr().add(pos),
                cnt - 1 - pos,
            );
            *self.keys.get_unchecked_mut(cnt - 1) = 0xFF;
        }
        self.num_children = (cnt - 1) as u8;
    }
}

// Node48: 13..=48 children. Direct O(1) index table + 256-bit presence bitmap + 48-bit free slot mask.
// 512 bytes -> 4 cache lines.
const MASK_48: u64 = (1u64 << 48) - 1;

#[repr(C, align(64))]
struct Node48 {
    val: i64,
    slot_mask: u64,
    present: [u64; 4],
    subtree_count: u32,
    label: LabelSlot,
    num_children: u8,
    has_val: u8,
    _pad: [u8; 2],
    children: [NodeRef; 48],
    index: [u8; 256],
}
const _: () = assert!(size_of::<Node48>() == 512);

impl Node48 {
    #[inline(always)]
    fn find_child(&self, byte: u8) -> NodeRef {
        let slot = self.index[byte as usize];
        if slot != 0xFF {
            unsafe { *self.children.get_unchecked(slot as usize) }
        } else {
            NONE
        }
    }

    #[inline(always)]
    fn replace_child(&mut self, byte: u8, new_child: NodeRef) {
        let slot = self.index[byte as usize] as usize;
        unsafe {
            *self.children.get_unchecked_mut(slot) = new_child;
        }
    }

    #[inline(always)]
    fn insert_child(&mut self, byte: u8, child: NodeRef) {
        let slot = self.slot_mask.trailing_zeros() as usize;
        self.slot_mask &= self.slot_mask - 1;
        unsafe {
            *self.children.get_unchecked_mut(slot) = child;
        }
        self.index[byte as usize] = slot as u8;
        self.present[(byte >> 6) as usize] |= 1u64 << (byte & 63);
        self.num_children += 1;
    }

    #[inline(always)]
    fn remove_child(&mut self, byte: u8) {
        let slot = self.index[byte as usize] as usize;
        self.index[byte as usize] = 0xFF;
        self.slot_mask |= 1u64 << slot;
        self.present[(byte >> 6) as usize] &= !(1u64 << (byte & 63));
        self.num_children -= 1;
    }
}

// Node256: 37..=256 children. Direct O(1) child table + 256-bit presence bitmap.
// 1088 bytes.
#[repr(C, align(64))]
struct Node256 {
    val: i64,
    present: [u64; 4],
    subtree_count: u32,
    label: LabelSlot,
    num_children: u16,
    has_val: u8,
    _pad: [u8; 9],
    children: [NodeRef; 256],
}
const _: () = assert!(size_of::<Node256>() == 1088);

impl Node256 {
    #[inline(always)]
    fn find_child(&self, byte: u8) -> NodeRef {
        self.children[byte as usize]
    }

    #[inline(always)]
    fn replace_child(&mut self, byte: u8, new_child: NodeRef) {
        self.children[byte as usize] = new_child;
    }

    #[inline(always)]
    fn insert_child(&mut self, byte: u8, child: NodeRef) {
        self.children[byte as usize] = child;
        self.present[(byte >> 6) as usize] |= 1u64 << (byte & 63);
        self.num_children += 1;
    }

    #[inline(always)]
    fn remove_child(&mut self, byte: u8) {
        self.children[byte as usize] = NONE;
        self.present[(byte >> 6) as usize] &= !(1u64 << (byte & 63));
        self.num_children -= 1;
    }
}

// ============================================================================
// RadixTree
// ============================================================================

pub struct RadixTree {
    // Root is stored inline as a direct-indexed 256-entry table (always in L1d).
    root_children: [NodeRef; 256],
    root_present: [u64; 4],
    root_val: i64,
    len: u32,
    root_num_children: u16,
    root_has_val: bool,

    // Typed node arenas
    leaves: NodePool<Leaf>,
    n2: NodePool<Node2>,
    n8: NodePool<Node8>,
    n16: NodePool<Node16>,
    n48: NodePool<Node48>,
    n256: NodePool<Node256>,

    // Spilled label storage (for edge labels >= 9 bytes, i.e., tail_len >= 8)
    labels: LabelPool,
}

impl RadixTree {
    pub fn new() -> Self {
        Self {
            root_children: [NONE; 256],
            root_present: [0; 4],
            root_val: 0,
            len: 0,
            root_num_children: 0,
            root_has_val: false,
            leaves: NodePool::new(),
            n2: NodePool::new(),
            n8: NodePool::new(),
            n16: NodePool::new(),
            n48: NodePool::new(),
            n256: NodePool::new(),
            labels: LabelPool::new(),
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    // ------------------------------------------------------------------------
    // Helpers for accessing node fields by tagged NodeRef
    // ------------------------------------------------------------------------

    #[inline(always)]
    fn node_label(&self, r: NodeRef) -> LabelSlot {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_LEAF => self.leaves.get_unchecked(idx).label,
                TAG_N2 => self.n2.get_unchecked(idx).label,
                TAG_N8 => self.n8.get_unchecked(idx).label,
                TAG_N16 => self.n16.get_unchecked(idx).label,
                TAG_N48 => self.n48.get_unchecked(idx).label,
                _ => self.n256.get_unchecked(idx).label,
            }
        }
    }

    #[inline(always)]
    fn set_node_label(&mut self, r: NodeRef, label: LabelSlot) {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_LEAF => self.leaves.get_unchecked_mut(idx).label = label,
                TAG_N2 => self.n2.get_unchecked_mut(idx).label = label,
                TAG_N8 => self.n8.get_unchecked_mut(idx).label = label,
                TAG_N16 => self.n16.get_unchecked_mut(idx).label = label,
                TAG_N48 => self.n48.get_unchecked_mut(idx).label = label,
                _ => self.n256.get_unchecked_mut(idx).label = label,
            }
        }
    }

    #[inline(always)]
    fn node_subtree_count(&self, r: NodeRef) -> u32 {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_LEAF => 1,
                TAG_N2 => self.n2.get_unchecked(idx).subtree_count,
                TAG_N8 => self.n8.get_unchecked(idx).subtree_count,
                TAG_N16 => self.n16.get_unchecked(idx).subtree_count,
                TAG_N48 => self.n48.get_unchecked(idx).subtree_count,
                _ => self.n256.get_unchecked(idx).subtree_count,
            }
        }
    }

    #[inline(always)]
    fn inc_subtree_count(&mut self, r: NodeRef) {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_N2 => self.n2.get_unchecked_mut(idx).subtree_count += 1,
                TAG_N8 => self.n8.get_unchecked_mut(idx).subtree_count += 1,
                TAG_N16 => self.n16.get_unchecked_mut(idx).subtree_count += 1,
                TAG_N48 => self.n48.get_unchecked_mut(idx).subtree_count += 1,
                _ => self.n256.get_unchecked_mut(idx).subtree_count += 1,
            }
        }
    }

    #[inline(always)]
    fn dec_subtree_count(&mut self, r: NodeRef) {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_N2 => self.n2.get_unchecked_mut(idx).subtree_count -= 1,
                TAG_N8 => self.n8.get_unchecked_mut(idx).subtree_count -= 1,
                TAG_N16 => self.n16.get_unchecked_mut(idx).subtree_count -= 1,
                TAG_N48 => self.n48.get_unchecked_mut(idx).subtree_count -= 1,
                _ => self.n256.get_unchecked_mut(idx).subtree_count -= 1,
            }
        }
    }

    #[inline(always)]
    fn replace_in_parent(
        &mut self,
        depth: usize,
        b0: u8,
        path_nodes: &[MaybeUninit<NodeRef>; 256],
        path_bytes: &[MaybeUninit<u8>; 256],
        new_child: NodeRef,
    ) {
        if depth == 0 {
            self.root_children[b0 as usize] = new_child;
        } else {
            unsafe {
                let p = path_nodes.get_unchecked(depth - 1).assume_init();
                let pb = path_bytes.get_unchecked(depth - 1).assume_init();
                self.replace_node_child(p, pb, new_child);
            }
        }
    }

    #[inline(always)]
    fn replace_node_child(&mut self, parent: NodeRef, byte: u8, new_child: NodeRef) {
        let idx = parent.idx();
        unsafe {
            match parent.tag() {
                TAG_N2 => self.n2.get_unchecked_mut(idx).replace_child(byte, new_child),
                TAG_N8 => self.n8.get_unchecked_mut(idx).replace_child(byte, new_child),
                TAG_N16 => self.n16.get_unchecked_mut(idx).replace_child(byte, new_child),
                TAG_N48 => self.n48.get_unchecked_mut(idx).replace_child(byte, new_child),
                _ => self.n256.get_unchecked_mut(idx).replace_child(byte, new_child),
            }
        }
    }

    #[inline(always)]
    fn alloc_leaf(&mut self, val: i64, tail: &[u8]) -> NodeRef {
        let label = self.labels.make(tail);
        let idx = self.leaves.alloc(Leaf { val, label });
        NodeRef::new(TAG_LEAF, idx)
    }

    // ------------------------------------------------------------------------
    // get
    // ------------------------------------------------------------------------

    pub fn get(&self, key: &[u8]) -> Option<i64> {
        let klen = key.len();
        if klen == 0 {
            return if self.root_has_val { Some(self.root_val) } else { None };
        }
        let kptr = key.as_ptr();
        let mut cur = unsafe { *self.root_children.get_unchecked(*kptr as usize) };
        if cur == NONE {
            return None;
        }
        let mut pos = 1usize;
        loop {
            let idx = cur.idx();
            match cur.tag() {
                TAG_LEAF => {
                    let leaf = unsafe { self.leaves.get_unchecked(idx) };
                    let tlen = leaf.label.len as usize;
                    if klen - pos != tlen {
                        return None;
                    }
                    if tlen == 0 || unsafe { self.labels.eq_nonzero(&leaf.label, kptr.add(pos), tlen) } {
                        return Some(leaf.val);
                    }
                    return None;
                }
                TAG_N2 => {
                    let n = unsafe { self.n2.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return None;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        return if n.has_val != 0 { Some(n.val) } else { None };
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return None;
                    }
                }
                TAG_N8 => {
                    let n = unsafe { self.n8.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return None;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        return if n.has_val != 0 { Some(n.val) } else { None };
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return None;
                    }
                }
                TAG_N16 => {
                    let n = unsafe { self.n16.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return None;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        return if n.has_val != 0 { Some(n.val) } else { None };
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return None;
                    }
                }
                TAG_N48 => {
                    let n = unsafe { self.n48.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return None;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        return if n.has_val != 0 { Some(n.val) } else { None };
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return None;
                    }
                }
                _ => {
                    let n = unsafe { self.n256.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return None;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        return if n.has_val != 0 { Some(n.val) } else { None };
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return None;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // longest_prefix
    // ------------------------------------------------------------------------

    pub fn longest_prefix(&self, key: &[u8]) -> Option<(usize, i64)> {
        let mut best_len = usize::MAX;
        let mut best_val = 0i64;
        if self.root_has_val {
            best_len = 0;
            best_val = self.root_val;
        }
        let klen = key.len();
        if klen == 0 {
            return if best_len != usize::MAX { Some((best_len, best_val)) } else { None };
        }
        let kptr = key.as_ptr();
        let mut cur = unsafe { *self.root_children.get_unchecked(*kptr as usize) };
        if cur == NONE {
            return if best_len != usize::MAX { Some((best_len, best_val)) } else { None };
        }
        let mut pos = 1usize;
        loop {
            let idx = cur.idx();
            match cur.tag() {
                TAG_LEAF => {
                    let leaf = unsafe { self.leaves.get_unchecked(idx) };
                    let tlen = leaf.label.len as usize;
                    if klen - pos >= tlen
                        && (tlen == 0
                            || unsafe { self.labels.eq_nonzero(&leaf.label, kptr.add(pos), tlen) })
                    {
                        return Some((pos + tlen, leaf.val));
                    }
                    break;
                }
                TAG_N2 => {
                    let n = unsafe { self.n2.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            break;
                        }
                        pos += tlen;
                    }
                    if n.has_val != 0 {
                        best_len = pos;
                        best_val = n.val;
                    }
                    if pos == klen {
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        break;
                    }
                }
                TAG_N8 => {
                    let n = unsafe { self.n8.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            break;
                        }
                        pos += tlen;
                    }
                    if n.has_val != 0 {
                        best_len = pos;
                        best_val = n.val;
                    }
                    if pos == klen {
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        break;
                    }
                }
                TAG_N16 => {
                    let n = unsafe { self.n16.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            break;
                        }
                        pos += tlen;
                    }
                    if n.has_val != 0 {
                        best_len = pos;
                        best_val = n.val;
                    }
                    if pos == klen {
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        break;
                    }
                }
                TAG_N48 => {
                    let n = unsafe { self.n48.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            break;
                        }
                        pos += tlen;
                    }
                    if n.has_val != 0 {
                        best_len = pos;
                        best_val = n.val;
                    }
                    if pos == klen {
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        break;
                    }
                }
                _ => {
                    let n = unsafe { self.n256.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            break;
                        }
                        pos += tlen;
                    }
                    if n.has_val != 0 {
                        best_len = pos;
                        best_val = n.val;
                    }
                    if pos == klen {
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        break;
                    }
                }
            }
        }
        if best_len != usize::MAX {
            Some((best_len, best_val))
        } else {
            None
        }
    }

    // ------------------------------------------------------------------------
    // Shared prefix lookup helper (for non-empty prefix)
    // ------------------------------------------------------------------------

    #[inline(always)]
    fn find_prefix_node(&self, prefix: &[u8]) -> NodeRef {
        let plen = prefix.len();
        let pptr = prefix.as_ptr();
        let mut cur = unsafe { *self.root_children.get_unchecked(*pptr as usize) };
        if cur == NONE {
            return NONE;
        }
        let mut pos = 1usize;
        loop {
            let rem = plen - pos;
            if rem == 0 {
                return cur;
            }
            let idx = cur.idx();
            match cur.tag() {
                TAG_LEAF => {
                    let leaf = unsafe { self.leaves.get_unchecked(idx) };
                    let tlen = leaf.label.len as usize;
                    if rem <= tlen
                        && unsafe { self.labels.eq_nonzero(&leaf.label, pptr.add(pos), rem) }
                    {
                        return cur;
                    }
                    return NONE;
                }
                TAG_N2 => {
                    let n = unsafe { self.n2.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if rem <= tlen {
                            return if unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), rem) } {
                                cur
                            } else {
                                NONE
                            };
                        }
                        if !unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), tlen) } {
                            return NONE;
                        }
                        pos += tlen;
                    }
                    let b = unsafe { *pptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return NONE;
                    }
                }
                TAG_N8 => {
                    let n = unsafe { self.n8.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if rem <= tlen {
                            return if unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), rem) } {
                                cur
                            } else {
                                NONE
                            };
                        }
                        if !unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), tlen) } {
                            return NONE;
                        }
                        pos += tlen;
                    }
                    let b = unsafe { *pptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return NONE;
                    }
                }
                TAG_N16 => {
                    let n = unsafe { self.n16.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if rem <= tlen {
                            return if unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), rem) } {
                                cur
                            } else {
                                NONE
                            };
                        }
                        if !unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), tlen) } {
                            return NONE;
                        }
                        pos += tlen;
                    }
                    let b = unsafe { *pptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return NONE;
                    }
                }
                TAG_N48 => {
                    let n = unsafe { self.n48.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if rem <= tlen {
                            return if unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), rem) } {
                                cur
                            } else {
                                NONE
                            };
                        }
                        if !unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), tlen) } {
                            return NONE;
                        }
                        pos += tlen;
                    }
                    let b = unsafe { *pptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return NONE;
                    }
                }
                _ => {
                    let n = unsafe { self.n256.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if rem <= tlen {
                            return if unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), rem) } {
                                cur
                            } else {
                                NONE
                            };
                        }
                        if !unsafe { self.labels.eq_nonzero(&n.label, pptr.add(pos), tlen) } {
                            return NONE;
                        }
                        pos += tlen;
                    }
                    let b = unsafe { *pptr.add(pos) };
                    pos += 1;
                    cur = n.find_child(b);
                    if cur == NONE {
                        return NONE;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // prefix_count
    // ------------------------------------------------------------------------

    pub fn prefix_count(&self, prefix: &[u8]) -> usize {
        if prefix.is_empty() {
            return self.len as usize;
        }
        let node = self.find_prefix_node(prefix);
        if node == NONE {
            0
        } else {
            self.node_subtree_count(node) as usize
        }
    }

    // ------------------------------------------------------------------------
    // prefix_values: specialized unchecked scan (when limit >= subtree_count)
    // and bounded walk (when limit < subtree_count)
    // ------------------------------------------------------------------------

    pub fn prefix_values(&self, prefix: &[u8], out_values: &mut [i64]) -> usize {
        let limit = out_values.len();
        if limit == 0 || self.len == 0 {
            return 0;
        }
        let start = out_values.as_mut_ptr();
        if prefix.is_empty() {
            let mut out = start;
            if limit >= self.len as usize {
                unsafe {
                    if self.root_has_val {
                        *out = self.root_val;
                        out = out.add(1);
                    }
                    for wi in 0..4 {
                        let mut w = self.root_present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let c = *self.root_children.get_unchecked(b);
                            if c.tag() == TAG_LEAF {
                                *out = self.leaves.get_unchecked(c.idx()).val;
                                out = out.add(1);
                            } else {
                                out = self.collect_all_internal(c, out);
                            }
                        }
                    }
                    return out.offset_from(start) as usize;
                }
            } else {
                unsafe {
                    let end = start.add(limit);
                    if self.root_has_val {
                        *out = self.root_val;
                        out = out.add(1);
                        if out == end {
                            return limit;
                        }
                    }
                    for wi in 0..4 {
                        let mut w = self.root_present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let c = *self.root_children.get_unchecked(b);
                            if c.tag() == TAG_LEAF {
                                *out = self.leaves.get_unchecked(c.idx()).val;
                                out = out.add(1);
                            } else {
                                out = self.collect_limited_internal(c, out, end);
                            }
                            if out == end {
                                return limit;
                            }
                        }
                    }
                    return out.offset_from(start) as usize;
                }
            }
        }

        let node = self.find_prefix_node(prefix);
        if node == NONE {
            return 0;
        }
        if node.tag() == TAG_LEAF {
            unsafe {
                *start = self.leaves.get_unchecked(node.idx()).val;
            }
            return 1;
        }
        let cnt = self.node_subtree_count(node) as usize;
        unsafe {
            if limit >= cnt {
                let end_out = self.collect_all_internal(node, start);
                end_out.offset_from(start) as usize
            } else {
                let end = start.add(limit);
                let end_out = self.collect_limited_internal(node, start, end);
                end_out.offset_from(start) as usize
            }
        }
    }

    // Unchecked DFS for non-leaf node when out buffer has room for the entire subtree.
    unsafe fn collect_all_internal(&self, r: NodeRef, mut out: *mut i64) -> *mut i64 {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_N2 => {
                    let n = self.n2.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                    }
                    let c0 = n.children[0];
                    if c0.tag() == TAG_LEAF {
                        *out = self.leaves.get_unchecked(c0.idx()).val;
                        out = out.add(1);
                    } else {
                        out = self.collect_all_internal(c0, out);
                    }
                    if n.num_children == 2 {
                        let c1 = n.children[1];
                        if c1.tag() == TAG_LEAF {
                            *out = self.leaves.get_unchecked(c1.idx()).val;
                            out = out.add(1);
                        } else {
                            out = self.collect_all_internal(c1, out);
                        }
                    }
                    out
                }
                TAG_N8 => {
                    let n = self.n8.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                    }
                    let cnt = n.num_children as usize;
                    let mut i = 0;
                    while i < cnt {
                        let c = *n.children.get_unchecked(i);
                        if c.tag() == TAG_LEAF {
                            *out = self.leaves.get_unchecked(c.idx()).val;
                            out = out.add(1);
                        } else {
                            out = self.collect_all_internal(c, out);
                        }
                        i += 1;
                    }
                    out
                }
                TAG_N16 => {
                    let n = self.n16.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                    }
                    let cnt = n.num_children as usize;
                    let mut i = 0;
                    while i < cnt {
                        let c = *n.children.get_unchecked(i);
                        if c.tag() == TAG_LEAF {
                            *out = self.leaves.get_unchecked(c.idx()).val;
                            out = out.add(1);
                        } else {
                            out = self.collect_all_internal(c, out);
                        }
                        i += 1;
                    }
                    out
                }
                TAG_N48 => {
                    let n = self.n48.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                    }
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let slot = *n.index.get_unchecked(b) as usize;
                            let c = *n.children.get_unchecked(slot);
                            if c.tag() == TAG_LEAF {
                                *out = self.leaves.get_unchecked(c.idx()).val;
                                out = out.add(1);
                            } else {
                                out = self.collect_all_internal(c, out);
                            }
                        }
                    }
                    out
                }
                _ => {
                    let n = self.n256.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                    }
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let c = *n.children.get_unchecked(b);
                            if c.tag() == TAG_LEAF {
                                *out = self.leaves.get_unchecked(c.idx()).val;
                                out = out.add(1);
                            } else {
                                out = self.collect_all_internal(c, out);
                            }
                        }
                    }
                    out
                }
            }
        }
    }

    // Bounded DFS for non-leaf node; caller guarantees `out < end`.
    unsafe fn collect_limited_internal(
        &self,
        r: NodeRef,
        mut out: *mut i64,
        end: *mut i64,
    ) -> *mut i64 {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_N2 => {
                    let n = self.n2.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                        if out == end {
                            return out;
                        }
                    }
                    let c0 = n.children[0];
                    if c0.tag() == TAG_LEAF {
                        *out = self.leaves.get_unchecked(c0.idx()).val;
                        out = out.add(1);
                    } else {
                        out = self.collect_limited_internal(c0, out, end);
                    }
                    if out == end || n.num_children != 2 {
                        return out;
                    }
                    let c1 = n.children[1];
                    if c1.tag() == TAG_LEAF {
                        *out = self.leaves.get_unchecked(c1.idx()).val;
                        out = out.add(1);
                    } else {
                        out = self.collect_limited_internal(c1, out, end);
                    }
                    out
                }
                TAG_N8 => {
                    let n = self.n8.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                        if out == end {
                            return out;
                        }
                    }
                    let cnt = n.num_children as usize;
                    let mut i = 0;
                    while i < cnt {
                        let c = *n.children.get_unchecked(i);
                        if c.tag() == TAG_LEAF {
                            *out = self.leaves.get_unchecked(c.idx()).val;
                            out = out.add(1);
                        } else {
                            out = self.collect_limited_internal(c, out, end);
                        }
                        if out == end {
                            return out;
                        }
                        i += 1;
                    }
                    out
                }
                TAG_N16 => {
                    let n = self.n16.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                        if out == end {
                            return out;
                        }
                    }
                    let cnt = n.num_children as usize;
                    let mut i = 0;
                    while i < cnt {
                        let c = *n.children.get_unchecked(i);
                        if c.tag() == TAG_LEAF {
                            *out = self.leaves.get_unchecked(c.idx()).val;
                            out = out.add(1);
                        } else {
                            out = self.collect_limited_internal(c, out, end);
                        }
                        if out == end {
                            return out;
                        }
                        i += 1;
                    }
                    out
                }
                TAG_N48 => {
                    let n = self.n48.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                        if out == end {
                            return out;
                        }
                    }
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let slot = *n.index.get_unchecked(b) as usize;
                            let c = *n.children.get_unchecked(slot);
                            if c.tag() == TAG_LEAF {
                                *out = self.leaves.get_unchecked(c.idx()).val;
                                out = out.add(1);
                            } else {
                                out = self.collect_limited_internal(c, out, end);
                            }
                            if out == end {
                                return out;
                            }
                        }
                    }
                    out
                }
                _ => {
                    let n = self.n256.get_unchecked(idx);
                    if n.has_val != 0 {
                        *out = n.val;
                        out = out.add(1);
                        if out == end {
                            return out;
                        }
                    }
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let c = *n.children.get_unchecked(b);
                            if c.tag() == TAG_LEAF {
                                *out = self.leaves.get_unchecked(c.idx()).val;
                                out = out.add(1);
                            } else {
                                out = self.collect_limited_internal(c, out, end);
                            }
                            if out == end {
                                return out;
                            }
                        }
                    }
                    out
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // insert
    // ------------------------------------------------------------------------

    pub fn insert(&mut self, key: &[u8], value: i64) -> bool {
        let klen = key.len();
        if klen == 0 {
            self.root_val = value;
            if self.root_has_val {
                return false;
            }
            self.root_has_val = true;
            self.len += 1;
            return true;
        }

        let b0 = key[0];
        let mut cur = self.root_children[b0 as usize];
        if cur == NONE {
            let leaf = self.alloc_leaf(value, &key[1..]);
            self.root_children[b0 as usize] = leaf;
            self.root_present[(b0 >> 6) as usize] |= 1u64 << (b0 & 63);
            self.root_num_children += 1;
            self.len += 1;
            return true;
        }

        let mut path_nodes: [MaybeUninit<NodeRef>; 256] =
            unsafe { MaybeUninit::uninit().assume_init() };
        let mut path_bytes: [MaybeUninit<u8>; 256] =
            unsafe { MaybeUninit::uninit().assume_init() };
        let mut depth = 0usize;
        let mut pos = 1usize;
        let kptr = key.as_ptr();

        loop {
            let idx = cur.idx();
            let (label, next_or_done) = match cur.tag() {
                TAG_LEAF => {
                    let leaf = unsafe { self.leaves.get_unchecked_mut(idx) };
                    let label = leaf.label;
                    let tlen = label.len as usize;
                    if tlen != 0 {
                        let n = (klen - pos).min(tlen);
                        let lcp = if n == 0 {
                            0
                        } else {
                            unsafe { self.labels.lcp_nonzero(&label, kptr.add(pos), n) }
                        };
                        if lcp < tlen {
                            self.split_edge(
                                cur,
                                label,
                                lcp,
                                key,
                                pos,
                                value,
                                depth,
                                b0,
                                &path_nodes,
                                &path_bytes,
                            );
                            return true;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        leaf.val = value;
                        return false;
                    }
                    let next_b = unsafe { *kptr.add(pos) };
                    let old_leaf_val = leaf.val;
                    let new_leaf = self.alloc_leaf(value, &key[pos + 1..]);
                    self.leaves.free(cur.idx_u32());
                    let n2_idx = self.n2.alloc(Node2 {
                        val: old_leaf_val,
                        children: [new_leaf, new_leaf],
                        subtree_count: 2,
                        label,
                        keys: [next_b, next_b],
                        num_children: 1,
                        has_val: 1,
                    });
                    let upgraded = NodeRef::new(TAG_N2, n2_idx);
                    self.replace_in_parent(depth, b0, &path_nodes, &path_bytes, upgraded);
                    for d in 0..depth {
                        let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                        self.inc_subtree_count(anc);
                    }
                    self.len += 1;
                    return true;
                }
                TAG_N2 => {
                    let n = unsafe { self.n2.get_unchecked_mut(idx) };
                    let label = n.label;
                    let tlen = label.len as usize;
                    if tlen != 0 {
                        let m = (klen - pos).min(tlen);
                        let lcp = if m == 0 {
                            0
                        } else {
                            unsafe { self.labels.lcp_nonzero(&label, kptr.add(pos), m) }
                        };
                        if lcp < tlen {
                            self.split_edge(
                                cur,
                                label,
                                lcp,
                                key,
                                pos,
                                value,
                                depth,
                                b0,
                                &path_nodes,
                                &path_bytes,
                            );
                            return true;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        n.val = value;
                        if n.has_val != 0 {
                            return false;
                        }
                        n.has_val = 1;
                        n.subtree_count += 1;
                        for d in 0..depth {
                            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                            self.inc_subtree_count(anc);
                        }
                        self.len += 1;
                        return true;
                    }
                    let next_b = unsafe { *kptr.add(pos) };
                    (next_b, n.find_child(next_b))
                }
                TAG_N8 => {
                    let n = unsafe { self.n8.get_unchecked_mut(idx) };
                    let label = n.label;
                    let tlen = label.len as usize;
                    if tlen != 0 {
                        let m = (klen - pos).min(tlen);
                        let lcp = if m == 0 {
                            0
                        } else {
                            unsafe { self.labels.lcp_nonzero(&label, kptr.add(pos), m) }
                        };
                        if lcp < tlen {
                            self.split_edge(
                                cur,
                                label,
                                lcp,
                                key,
                                pos,
                                value,
                                depth,
                                b0,
                                &path_nodes,
                                &path_bytes,
                            );
                            return true;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        n.val = value;
                        if n.has_val != 0 {
                            return false;
                        }
                        n.has_val = 1;
                        n.subtree_count += 1;
                        for d in 0..depth {
                            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                            self.inc_subtree_count(anc);
                        }
                        self.len += 1;
                        return true;
                    }
                    let next_b = unsafe { *kptr.add(pos) };
                    (next_b, n.find_child(next_b))
                }
                TAG_N16 => {
                    let n = unsafe { self.n16.get_unchecked_mut(idx) };
                    let label = n.label;
                    let tlen = label.len as usize;
                    if tlen != 0 {
                        let m = (klen - pos).min(tlen);
                        let lcp = if m == 0 {
                            0
                        } else {
                            unsafe { self.labels.lcp_nonzero(&label, kptr.add(pos), m) }
                        };
                        if lcp < tlen {
                            self.split_edge(
                                cur,
                                label,
                                lcp,
                                key,
                                pos,
                                value,
                                depth,
                                b0,
                                &path_nodes,
                                &path_bytes,
                            );
                            return true;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        n.val = value;
                        if n.has_val != 0 {
                            return false;
                        }
                        n.has_val = 1;
                        n.subtree_count += 1;
                        for d in 0..depth {
                            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                            self.inc_subtree_count(anc);
                        }
                        self.len += 1;
                        return true;
                    }
                    let next_b = unsafe { *kptr.add(pos) };
                    (next_b, n.find_child(next_b))
                }
                TAG_N48 => {
                    let n = unsafe { self.n48.get_unchecked_mut(idx) };
                    let label = n.label;
                    let tlen = label.len as usize;
                    if tlen != 0 {
                        let m = (klen - pos).min(tlen);
                        let lcp = if m == 0 {
                            0
                        } else {
                            unsafe { self.labels.lcp_nonzero(&label, kptr.add(pos), m) }
                        };
                        if lcp < tlen {
                            self.split_edge(
                                cur,
                                label,
                                lcp,
                                key,
                                pos,
                                value,
                                depth,
                                b0,
                                &path_nodes,
                                &path_bytes,
                            );
                            return true;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        n.val = value;
                        if n.has_val != 0 {
                            return false;
                        }
                        n.has_val = 1;
                        n.subtree_count += 1;
                        for d in 0..depth {
                            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                            self.inc_subtree_count(anc);
                        }
                        self.len += 1;
                        return true;
                    }
                    let next_b = unsafe { *kptr.add(pos) };
                    (next_b, n.find_child(next_b))
                }
                _ => {
                    let n = unsafe { self.n256.get_unchecked_mut(idx) };
                    let label = n.label;
                    let tlen = label.len as usize;
                    if tlen != 0 {
                        let m = (klen - pos).min(tlen);
                        let lcp = if m == 0 {
                            0
                        } else {
                            unsafe { self.labels.lcp_nonzero(&label, kptr.add(pos), m) }
                        };
                        if lcp < tlen {
                            self.split_edge(
                                cur,
                                label,
                                lcp,
                                key,
                                pos,
                                value,
                                depth,
                                b0,
                                &path_nodes,
                                &path_bytes,
                            );
                            return true;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        n.val = value;
                        if n.has_val != 0 {
                            return false;
                        }
                        n.has_val = 1;
                        n.subtree_count += 1;
                        for d in 0..depth {
                            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                            self.inc_subtree_count(anc);
                        }
                        self.len += 1;
                        return true;
                    }
                    let next_b = unsafe { *kptr.add(pos) };
                    (next_b, n.find_child(next_b))
                }
            };

            let (next_b, next) = (label, next_or_done);
            if next != NONE {
                unsafe {
                    path_nodes.get_unchecked_mut(depth).write(cur);
                    path_bytes.get_unchecked_mut(depth).write(next_b);
                }
                depth += 1;
                pos += 1;
                cur = next;
                continue;
            }

            // Insert new Leaf child into internal node `cur` (upgrading `cur` if full).
            let new_leaf = self.alloc_leaf(value, &key[pos + 1..]);
            let maybe_upgraded = self.insert_child_into(cur, next_b, new_leaf);
            if maybe_upgraded != cur {
                self.replace_in_parent(depth, b0, &path_nodes, &path_bytes, maybe_upgraded);
            }
            for d in 0..depth {
                let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
                self.inc_subtree_count(anc);
            }
            self.len += 1;
            return true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn split_edge(
        &mut self,
        cur: NodeRef,
        label: LabelSlot,
        lcp: usize,
        key: &[u8],
        pos: usize,
        value: i64,
        depth: usize,
        b0: u8,
        path_nodes: &[MaybeUninit<NodeRef>; 256],
        path_bytes: &[MaybeUninit<u8>; 256],
    ) {
        let tlen = label.len as usize;
        let (old_byte, split_label, new_cur_label) = if tlen <= INLINE_CAP {
            let old_byte = label.data[lcp];
            let split_label = LabelSlot::from_inline(&label.data[..lcp]);
            let new_cur_label = LabelSlot::from_inline(&label.data[lcp + 1..tlen]);
            (old_byte, split_label, new_cur_label)
        } else {
            let mut tmp: [MaybeUninit<u8>; 255] = unsafe { MaybeUninit::uninit().assume_init() };
            let slice = unsafe {
                let lptr = self.labels.spilled_ptr(&label);
                ptr::copy_nonoverlapping(lptr, tmp.as_mut_ptr() as *mut u8, tlen);
                std::slice::from_raw_parts(tmp.as_ptr() as *const u8, tlen)
            };
            let old_byte = slice[lcp];
            let split_label = self.labels.make(&slice[..lcp]);
            let new_cur_label = self.labels.make(&slice[lcp + 1..tlen]);
            self.labels.release_spilled(label);
            (old_byte, split_label, new_cur_label)
        };
        self.set_node_label(cur, new_cur_label);

        let cur_cnt = self.node_subtree_count(cur);
        let split_ref = if pos + lcp == key.len() {
            let idx = self.n2.alloc(Node2 {
                val: value,
                children: [cur, cur],
                subtree_count: cur_cnt + 1,
                label: split_label,
                keys: [old_byte, old_byte],
                num_children: 1,
                has_val: 1,
            });
            NodeRef::new(TAG_N2, idx)
        } else {
            let new_byte = key[pos + lcp];
            let new_leaf = self.alloc_leaf(value, &key[pos + lcp + 1..]);
            let (keys, children) = if old_byte < new_byte {
                ([old_byte, new_byte], [cur, new_leaf])
            } else {
                ([new_byte, old_byte], [new_leaf, cur])
            };
            let idx = self.n2.alloc(Node2 {
                val: 0,
                children,
                subtree_count: cur_cnt + 1,
                label: split_label,
                keys,
                num_children: 2,
                has_val: 0,
            });
            NodeRef::new(TAG_N2, idx)
        };

        self.replace_in_parent(depth, b0, path_nodes, path_bytes, split_ref);
        for d in 0..depth {
            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
            self.inc_subtree_count(anc);
        }
        self.len += 1;
    }

    // Inserts `(byte, child)` into internal node `cur` and increments `cur`'s subtree_count.
    // Returns `cur` (if in-place) or the new upgraded `NodeRef`.
    #[inline(always)]
    fn insert_child_into(&mut self, cur: NodeRef, byte: u8, child: NodeRef) -> NodeRef {
        let idx = cur.idx();
        match cur.tag() {
            TAG_N2 => {
                let n = unsafe { self.n2.get_unchecked_mut(idx) };
                if n.num_children == 1 {
                    let k0 = n.keys[0];
                    let c0 = n.children[0];
                    if byte < k0 {
                        n.keys = [byte, k0];
                        n.children = [child, c0];
                    } else {
                        n.keys = [k0, byte];
                        n.children = [c0, child];
                    }
                    n.num_children = 2;
                    n.subtree_count += 1;
                    cur
                } else {
                    self.upgrade_n2_to_n8(cur.idx_u32(), byte, child)
                }
            }
            TAG_N8 => {
                let n = unsafe { self.n8.get_unchecked_mut(idx) };
                if n.num_children < 8 {
                    n.insert_child(byte, child);
                    n.subtree_count += 1;
                    cur
                } else {
                    self.upgrade_n8_to_n16(cur.idx_u32(), byte, child)
                }
            }
            TAG_N16 => {
                let n = unsafe { self.n16.get_unchecked_mut(idx) };
                if n.num_children < 16 {
                    n.insert_child(byte, child);
                    n.subtree_count += 1;
                    cur
                } else {
                    self.upgrade_n16_to_n48(cur.idx_u32(), byte, child)
                }
            }
            TAG_N48 => {
                let n = unsafe { self.n48.get_unchecked_mut(idx) };
                if n.num_children < 48 {
                    n.insert_child(byte, child);
                    n.subtree_count += 1;
                    cur
                } else {
                    self.upgrade_n48_to_n256(cur.idx_u32(), byte, child)
                }
            }
            _ => {
                let n = unsafe { self.n256.get_unchecked_mut(idx) };
                n.insert_child(byte, child);
                n.subtree_count += 1;
                cur
            }
        }
    }

    fn upgrade_n2_to_n8(&mut self, old_idx: u32, byte: u8, child: NodeRef) -> NodeRef {
        let old = unsafe { ptr::read(self.n2.get_unchecked(old_idx as usize)) };
        self.n2.free(old_idx);
        let mut n8 = Node8 {
            val: old.val,
            children: [NONE; 8],
            keys: [0xFF; 8],
            subtree_count: old.subtree_count + 1,
            label: old.label,
            num_children: 2,
            has_val: old.has_val,
            _pad: [0; 2],
        };
        n8.keys[0] = old.keys[0];
        n8.keys[1] = old.keys[1];
        n8.children[0] = old.children[0];
        n8.children[1] = old.children[1];
        n8.insert_child(byte, child);
        let new_idx = self.n8.alloc(n8);
        NodeRef::new(TAG_N8, new_idx)
    }

    fn upgrade_n8_to_n16(&mut self, old_idx: u32, byte: u8, child: NodeRef) -> NodeRef {
        let old = unsafe { ptr::read(self.n8.get_unchecked(old_idx as usize)) };
        self.n8.free(old_idx);
        let mut n16 = Node16 {
            val: old.val,
            subtree_count: old.subtree_count + 1,
            num_children: 8,
            has_val: old.has_val,
            _pad0: [0; 2],
            keys: [0xFF; 16],
            children: [NONE; 16],
            label: old.label,
            _pad1: [0; 24],
        };
        n16.keys[..8].copy_from_slice(&old.keys);
        n16.children[..8].copy_from_slice(&old.children);
        n16.insert_child(byte, child);
        let new_idx = self.n16.alloc(n16);
        NodeRef::new(TAG_N16, new_idx)
    }

    #[cold]
    fn upgrade_n16_to_n48(&mut self, old_idx: u32, byte: u8, child: NodeRef) -> NodeRef {
        let old = unsafe { ptr::read(self.n16.get_unchecked(old_idx as usize)) };
        self.n16.free(old_idx);
        let mut n48 = Node48 {
            val: old.val,
            slot_mask: MASK_48 ^ ((1u64 << 16) - 1),
            present: [0; 4],
            subtree_count: old.subtree_count + 1,
            label: old.label,
            num_children: 16,
            has_val: old.has_val,
            _pad: [0; 2],
            children: [NONE; 48],
            index: [0xFF; 256],
        };
        for i in 0..16 {
            let k = old.keys[i];
            n48.children[i] = old.children[i];
            n48.index[k as usize] = i as u8;
            n48.present[(k >> 6) as usize] |= 1u64 << (k & 63);
        }
        n48.insert_child(byte, child);
        let new_idx = self.n48.alloc(n48);
        NodeRef::new(TAG_N48, new_idx)
    }

    #[cold]
    fn upgrade_n48_to_n256(&mut self, old_idx: u32, byte: u8, child: NodeRef) -> NodeRef {
        let old = unsafe { ptr::read(self.n48.get_unchecked(old_idx as usize)) };
        self.n48.free(old_idx);
        let mut n256 = Node256 {
            val: old.val,
            present: old.present,
            subtree_count: old.subtree_count + 1,
            label: old.label,
            num_children: 48,
            has_val: old.has_val,
            _pad: [0; 9],
            children: [NONE; 256],
        };
        for wi in 0..4 {
            let mut w = old.present[wi];
            let base = wi << 6;
            while w != 0 {
                let b = base + w.trailing_zeros() as usize;
                w &= w - 1;
                let slot = old.index[b] as usize;
                n256.children[b] = old.children[slot];
            }
        }
        n256.insert_child(byte, child);
        let new_idx = self.n256.alloc(n256);
        NodeRef::new(TAG_N256, new_idx)
    }

    // ------------------------------------------------------------------------
    // remove (with eager path-compression merging & node downgrading)
    // ------------------------------------------------------------------------

    pub fn remove(&mut self, key: &[u8]) -> bool {
        let klen = key.len();
        if klen == 0 {
            if !self.root_has_val {
                return false;
            }
            self.root_has_val = false;
            self.len -= 1;
            return true;
        }

        let b0 = key[0];
        let mut cur = self.root_children[b0 as usize];
        if cur == NONE {
            return false;
        }

        let mut path_nodes: [MaybeUninit<NodeRef>; 256] =
            unsafe { MaybeUninit::uninit().assume_init() };
        let mut path_bytes: [MaybeUninit<u8>; 256] =
            unsafe { MaybeUninit::uninit().assume_init() };
        let mut depth = 0usize;
        let mut pos = 1usize;
        let kptr = key.as_ptr();

        // Phase 1: locate `cur` holding `key`.
        loop {
            let idx = cur.idx();
            match cur.tag() {
                TAG_LEAF => {
                    let leaf = unsafe { self.leaves.get_unchecked(idx) };
                    let tlen = leaf.label.len as usize;
                    if klen - pos != tlen {
                        return false;
                    }
                    if tlen != 0
                        && !unsafe { self.labels.eq_nonzero(&leaf.label, kptr.add(pos), tlen) }
                    {
                        return false;
                    }
                    break;
                }
                TAG_N2 => {
                    let n = unsafe { self.n2.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return false;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        if n.has_val == 0 {
                            return false;
                        }
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    let next = n.find_child(b);
                    if next == NONE {
                        return false;
                    }
                    unsafe {
                        path_nodes.get_unchecked_mut(depth).write(cur);
                        path_bytes.get_unchecked_mut(depth).write(b);
                    }
                    depth += 1;
                    pos += 1;
                    cur = next;
                }
                TAG_N8 => {
                    let n = unsafe { self.n8.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return false;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        if n.has_val == 0 {
                            return false;
                        }
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    let next = n.find_child(b);
                    if next == NONE {
                        return false;
                    }
                    unsafe {
                        path_nodes.get_unchecked_mut(depth).write(cur);
                        path_bytes.get_unchecked_mut(depth).write(b);
                    }
                    depth += 1;
                    pos += 1;
                    cur = next;
                }
                TAG_N16 => {
                    let n = unsafe { self.n16.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return false;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        if n.has_val == 0 {
                            return false;
                        }
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    let next = n.find_child(b);
                    if next == NONE {
                        return false;
                    }
                    unsafe {
                        path_nodes.get_unchecked_mut(depth).write(cur);
                        path_bytes.get_unchecked_mut(depth).write(b);
                    }
                    depth += 1;
                    pos += 1;
                    cur = next;
                }
                TAG_N48 => {
                    let n = unsafe { self.n48.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return false;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        if n.has_val == 0 {
                            return false;
                        }
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    let next = n.find_child(b);
                    if next == NONE {
                        return false;
                    }
                    unsafe {
                        path_nodes.get_unchecked_mut(depth).write(cur);
                        path_bytes.get_unchecked_mut(depth).write(b);
                    }
                    depth += 1;
                    pos += 1;
                    cur = next;
                }
                _ => {
                    let n = unsafe { self.n256.get_unchecked(idx) };
                    let tlen = n.label.len as usize;
                    if tlen != 0 {
                        if klen - pos < tlen
                            || !unsafe { self.labels.eq_nonzero(&n.label, kptr.add(pos), tlen) }
                        {
                            return false;
                        }
                        pos += tlen;
                    }
                    if pos == klen {
                        if n.has_val == 0 {
                            return false;
                        }
                        break;
                    }
                    let b = unsafe { *kptr.add(pos) };
                    let next = n.find_child(b);
                    if next == NONE {
                        return false;
                    }
                    unsafe {
                        path_nodes.get_unchecked_mut(depth).write(cur);
                        path_bytes.get_unchecked_mut(depth).write(b);
                    }
                    depth += 1;
                    pos += 1;
                    cur = next;
                }
            }
        }

        // Phase 2: key is present at `cur`. Update len and all ancestor subtree_counts.
        self.len -= 1;
        for d in 0..depth {
            let anc = unsafe { path_nodes.get_unchecked(d).assume_init() };
            self.dec_subtree_count(anc);
        }

        // Phase 3: delete key at `cur` and restore path-compression invariants.
        let idx = cur.idx();
        match cur.tag() {
            TAG_LEAF => {
                let old_label = unsafe { self.leaves.get_unchecked(idx).label };
                self.labels.release(old_label);
                self.leaves.free(cur.idx_u32());

                if depth == 0 {
                    self.root_children[b0 as usize] = NONE;
                    self.root_present[(b0 >> 6) as usize] &= !(1u64 << (b0 & 63));
                    self.root_num_children -= 1;
                    return true;
                }

                let parent = unsafe { path_nodes.get_unchecked(depth - 1).assume_init() };
                let edge_b = unsafe { path_bytes.get_unchecked(depth - 1).assume_init() };
                self.remove_child_from_parent(parent, edge_b, depth - 1, b0, &path_nodes, &path_bytes);
                true
            }
            TAG_N2 => {
                let n = unsafe { self.n2.get_unchecked_mut(idx) };
                if n.num_children == 1 {
                    // Merge `cur` (Node2 with 1 child and no key left) into its sole child.
                    let mid_label = n.label;
                    let c_byte = n.keys[0];
                    let c_ref = n.children[0];
                    self.n2.free(cur.idx_u32());
                    self.merge_label_into_child(mid_label, c_byte, c_ref);
                    self.replace_in_parent(depth, b0, &path_nodes, &path_bytes, c_ref);
                } else {
                    n.has_val = 0;
                    n.subtree_count -= 1;
                }
                true
            }
            TAG_N8 => {
                let n = unsafe { self.n8.get_unchecked_mut(idx) };
                n.has_val = 0;
                n.subtree_count -= 1;
                true
            }
            TAG_N16 => {
                let n = unsafe { self.n16.get_unchecked_mut(idx) };
                n.has_val = 0;
                n.subtree_count -= 1;
                true
            }
            TAG_N48 => {
                let n = unsafe { self.n48.get_unchecked_mut(idx) };
                n.has_val = 0;
                n.subtree_count -= 1;
                true
            }
            _ => {
                let n = unsafe { self.n256.get_unchecked_mut(idx) };
                n.has_val = 0;
                n.subtree_count -= 1;
                true
            }
        }
    }

    // Prepends `mid_label ++ [c_byte]` onto `c_ref`'s label, freeing old spilled labels.
    fn merge_label_into_child(&mut self, mid_label: LabelSlot, c_byte: u8, c_ref: NodeRef) {
        let c_label = self.node_label(c_ref);
        let mlen = mid_label.len as usize;
        let clen = c_label.len as usize;
        let total = mlen + 1 + clen;

        if total <= INLINE_CAP {
            let mut merged = LabelSlot { data: [0; 7], len: total as u8 };
            unsafe {
                ptr::copy_nonoverlapping(mid_label.data.as_ptr(), merged.data.as_mut_ptr(), mlen);
                *merged.data.get_unchecked_mut(mlen) = c_byte;
                ptr::copy_nonoverlapping(
                    c_label.data.as_ptr(),
                    merged.data.as_mut_ptr().add(mlen + 1),
                    clen,
                );
            }
            self.set_node_label(c_ref, merged);
            return;
        }

        let mut tmp: [MaybeUninit<u8>; 255] = unsafe { MaybeUninit::uninit().assume_init() };
        let dst = tmp.as_mut_ptr() as *mut u8;
        unsafe {
            if mlen != 0 {
                let mptr = self.labels.label_ptr(&mid_label);
                ptr::copy_nonoverlapping(mptr, dst, mlen);
            }
            *dst.add(mlen) = c_byte;
            if clen != 0 {
                let cptr = self.labels.label_ptr(&c_label);
                ptr::copy_nonoverlapping(cptr, dst.add(mlen + 1), clen);
            }
        }
        self.labels.release(mid_label);
        self.labels.release(c_label);
        let merged = self.labels.make_spilled(unsafe { std::slice::from_raw_parts(dst, total) });
        self.set_node_label(c_ref, merged);
    }

    // Removes `edge_b` from `parent` (whose own parent is at `parent_depth`),
    // handling downgrade-to-Leaf, path-compression merge, and class downgrade with hysteresis.
    fn remove_child_from_parent(
        &mut self,
        parent: NodeRef,
        edge_b: u8,
        parent_depth: usize,
        b0: u8,
        path_nodes: &[MaybeUninit<NodeRef>; 256],
        path_bytes: &[MaybeUninit<u8>; 256],
    ) {
        let pidx = parent.idx();
        match parent.tag() {
            TAG_N2 => {
                let n = unsafe { self.n2.get_unchecked_mut(pidx) };
                if n.num_children == 1 {
                    // Had 1 child and must have had a value -> downgrade to Leaf.
                    let val = n.val;
                    let label = n.label;
                    self.n2.free(parent.idx_u32());
                    let leaf_idx = self.leaves.alloc(Leaf { val, label });
                    let leaf = NodeRef::new(TAG_LEAF, leaf_idx);
                    self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, leaf);
                } else {
                    // Had 2 children -> now has 1 child.
                    let (rem_k, rem_c) = if n.keys[0] == edge_b {
                        (n.keys[1], n.children[1])
                    } else {
                        (n.keys[0], n.children[0])
                    };
                    if n.has_val == 0 {
                        // Path compression: merge `parent` into `rem_c`.
                        let mid_label = n.label;
                        self.n2.free(parent.idx_u32());
                        self.merge_label_into_child(mid_label, rem_k, rem_c);
                        self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, rem_c);
                    } else {
                        // Stay Node2 with 1 child (duplicate key[0] into key[1] for fast find).
                        n.keys = [rem_k, rem_k];
                        n.children = [rem_c, rem_c];
                        n.num_children = 1;
                    }
                }
            }
            TAG_N8 => {
                let n = unsafe { self.n8.get_unchecked_mut(pidx) };
                n.remove_child(edge_b);
                if n.num_children == 1 {
                    let rem_k = n.keys[0];
                    let rem_c = n.children[0];
                    let has_val = n.has_val;
                    let val = n.val;
                    let sub_cnt = n.subtree_count;
                    let label = n.label;
                    self.n8.free(parent.idx_u32());
                    if has_val == 0 {
                        self.merge_label_into_child(label, rem_k, rem_c);
                        self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, rem_c);
                    } else {
                        let n2_idx = self.n2.alloc(Node2 {
                            val,
                            children: [rem_c, rem_c],
                            subtree_count: sub_cnt,
                            label,
                            keys: [rem_k, rem_k],
                            num_children: 1,
                            has_val: 1,
                        });
                        let n2_ref = NodeRef::new(TAG_N2, n2_idx);
                        self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, n2_ref);
                    }
                }
            }
            TAG_N16 => {
                let n = unsafe { self.n16.get_unchecked_mut(pidx) };
                n.remove_child(edge_b);
                if n.num_children == 6 {
                    // Downgrade Node16 -> Node8 (hysteresis at 6).
                    let old = unsafe { ptr::read(self.n16.get_unchecked(pidx)) };
                    self.n16.free(parent.idx_u32());
                    let mut n8 = Node8 {
                        val: old.val,
                        children: [NONE; 8],
                        keys: [0xFF; 8],
                        subtree_count: old.subtree_count,
                        label: old.label,
                        num_children: 6,
                        has_val: old.has_val,
                        _pad: [0; 2],
                    };
                    n8.keys[..6].copy_from_slice(&old.keys[..6]);
                    n8.children[..6].copy_from_slice(&old.children[..6]);
                    let new_idx = self.n8.alloc(n8);
                    let new_ref = NodeRef::new(TAG_N8, new_idx);
                    self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, new_ref);
                }
            }
            TAG_N48 => {
                let n = unsafe { self.n48.get_unchecked_mut(pidx) };
                n.remove_child(edge_b);
                if n.num_children == 12 {
                    // Downgrade Node48 -> Node16 (hysteresis at 12).
                    let old = unsafe { ptr::read(self.n48.get_unchecked(pidx)) };
                    self.n48.free(parent.idx_u32());
                    let mut n16 = Node16 {
                        val: old.val,
                        subtree_count: old.subtree_count,
                        num_children: 12,
                        has_val: old.has_val,
                        _pad0: [0; 2],
                        keys: [0xFF; 16],
                        children: [NONE; 16],
                        label: old.label,
                        _pad1: [0; 24],
                    };
                    let mut out_i = 0usize;
                    for wi in 0..4 {
                        let mut w = old.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let slot = old.index[b] as usize;
                            n16.keys[out_i] = b as u8;
                            n16.children[out_i] = old.children[slot];
                            out_i += 1;
                        }
                    }
                    let new_idx = self.n16.alloc(n16);
                    let new_ref = NodeRef::new(TAG_N16, new_idx);
                    self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, new_ref);
                }
            }
            _ => {
                let n = unsafe { self.n256.get_unchecked_mut(pidx) };
                n.remove_child(edge_b);
                if n.num_children == 36 {
                    // Downgrade Node256 -> Node48 (hysteresis at 36).
                    let old = unsafe { ptr::read(self.n256.get_unchecked(pidx)) };
                    self.n256.free(parent.idx_u32());
                    let mut n48 = Node48 {
                        val: old.val,
                        slot_mask: MASK_48 ^ ((1u64 << 36) - 1),
                        present: old.present,
                        subtree_count: old.subtree_count,
                        label: old.label,
                        num_children: 36,
                        has_val: old.has_val,
                        _pad: [0; 2],
                        children: [NONE; 48],
                        index: [0xFF; 256],
                    };
                    let mut slot = 0usize;
                    for wi in 0..4 {
                        let mut w = old.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            n48.children[slot] = old.children[b];
                            n48.index[b] = slot as u8;
                            slot += 1;
                        }
                    }
                    let new_idx = self.n48.alloc(n48);
                    let new_ref = NodeRef::new(TAG_N48, new_idx);
                    self.replace_in_parent(parent_depth, b0, path_nodes, path_bytes, new_ref);
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // node_count & height (verification only, never timed)
    // ------------------------------------------------------------------------

    pub fn node_count(&self) -> usize {
        let mut total = 1usize; // root
        for wi in 0..4 {
            let mut w = self.root_present[wi];
            let base = wi << 6;
            while w != 0 {
                let b = base + w.trailing_zeros() as usize;
                w &= w - 1;
                total += self.subtree_node_count(self.root_children[b]);
            }
        }
        total
    }

    fn subtree_node_count(&self, r: NodeRef) -> usize {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_LEAF => 1,
                TAG_N2 => {
                    let n = self.n2.get_unchecked(idx);
                    let mut c = 1 + self.subtree_node_count(n.children[0]);
                    if n.num_children == 2 {
                        c += self.subtree_node_count(n.children[1]);
                    }
                    c
                }
                TAG_N8 => {
                    let n = self.n8.get_unchecked(idx);
                    let mut c = 1;
                    for i in 0..n.num_children as usize {
                        c += self.subtree_node_count(n.children[i]);
                    }
                    c
                }
                TAG_N16 => {
                    let n = self.n16.get_unchecked(idx);
                    let mut c = 1;
                    for i in 0..n.num_children as usize {
                        c += self.subtree_node_count(n.children[i]);
                    }
                    c
                }
                TAG_N48 => {
                    let n = self.n48.get_unchecked(idx);
                    let mut c = 1;
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let slot = n.index[b] as usize;
                            c += self.subtree_node_count(n.children[slot]);
                        }
                    }
                    c
                }
                _ => {
                    let n = self.n256.get_unchecked(idx);
                    let mut c = 1;
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            c += self.subtree_node_count(n.children[b]);
                        }
                    }
                    c
                }
            }
        }
    }

    pub fn height(&self) -> usize {
        if self.root_num_children == 0 {
            return 0;
        }
        let mut best = 0usize;
        for wi in 0..4 {
            let mut w = self.root_present[wi];
            let base = wi << 6;
            while w != 0 {
                let b = base + w.trailing_zeros() as usize;
                w &= w - 1;
                let h = 1 + self.subtree_height(self.root_children[b]);
                if h > best {
                    best = h;
                }
            }
        }
        best
    }

    fn subtree_height(&self, r: NodeRef) -> usize {
        let idx = r.idx();
        unsafe {
            match r.tag() {
                TAG_LEAF => 0,
                TAG_N2 => {
                    let n = self.n2.get_unchecked(idx);
                    let mut best = 1 + self.subtree_height(n.children[0]);
                    if n.num_children == 2 {
                        let h = 1 + self.subtree_height(n.children[1]);
                        if h > best {
                            best = h;
                        }
                    }
                    best
                }
                TAG_N8 => {
                    let n = self.n8.get_unchecked(idx);
                    let mut best = 0;
                    for i in 0..n.num_children as usize {
                        let h = 1 + self.subtree_height(n.children[i]);
                        if h > best {
                            best = h;
                        }
                    }
                    best
                }
                TAG_N16 => {
                    let n = self.n16.get_unchecked(idx);
                    let mut best = 0;
                    for i in 0..n.num_children as usize {
                        let h = 1 + self.subtree_height(n.children[i]);
                        if h > best {
                            best = h;
                        }
                    }
                    best
                }
                TAG_N48 => {
                    let n = self.n48.get_unchecked(idx);
                    let mut best = 0;
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let slot = n.index[b] as usize;
                            let h = 1 + self.subtree_height(n.children[slot]);
                            if h > best {
                                best = h;
                            }
                        }
                    }
                    best
                }
                _ => {
                    let n = self.n256.get_unchecked(idx);
                    let mut best = 0;
                    for wi in 0..4 {
                        let mut w = n.present[wi];
                        let base = wi << 6;
                        while w != 0 {
                            let b = base + w.trailing_zeros() as usize;
                            w &= w - 1;
                            let h = 1 + self.subtree_height(n.children[b]);
                            if h > best {
                                best = h;
                            }
                        }
                    }
                    best
                }
            }
        }
    }
}
