use std::alloc::{Layout, alloc_zeroed, dealloc, handle_alloc_error};

const INITIAL_CAP: usize = 16;
const INITIAL_SHIFT: u32 = 60; // 64 - log2(16)
const HASH_MULT: u64 = 0x9E37_79B9_7F4A_7C15;
const NO_SLOT: usize = usize::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
struct Slot {
    key: i64,
    val: i64,
}

#[inline(always)]
fn home(key: i64, shift: u32) -> usize {
    (key as u64).wrapping_mul(HASH_MULT).wrapping_shr(shift) as usize
}

#[inline]
fn table_layout(cap: usize) -> Layout {
    Layout::array::<Slot>(cap).expect("table size overflow")
}

fn alloc_table(cap: usize) -> *mut Slot {
    let layout = table_layout(cap);
    let ptr = unsafe { alloc_zeroed(layout) } as *mut Slot;
    if ptr.is_null() {
        handle_alloc_error(layout);
    }
    ptr
}

#[inline]
unsafe fn dealloc_table(ptr: *mut Slot, cap: usize) {
    let layout = table_layout(cap);
    unsafe { dealloc(ptr as *mut u8, layout) };
}

pub struct HashMap {
    ptr: *mut Slot,
    mask: usize,
    shift: u32,
    zero_slot: usize,
    len: usize,
    max_len: usize,
}

impl HashMap {
    pub fn new() -> Self {
        let ptr = alloc_table(INITIAL_CAP);
        Self {
            ptr,
            mask: INITIAL_CAP - 1,
            shift: INITIAL_SHIFT,
            zero_slot: NO_SLOT,
            len: 0,
            max_len: INITIAL_CAP - (INITIAL_CAP >> 3),
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    #[inline(always)]
    pub fn get(&self, key: i64) -> Option<i64> {
        if key == 0 {
            return self.get_zero();
        }
        let ptr = self.ptr;
        let mask = self.mask;
        let mut idx = home(key, self.shift);
        loop {
            let s = unsafe { ptr.add(idx) };
            let k = unsafe { (*s).key };
            if k == key {
                return Some(unsafe { (*s).val });
            }
            if k == 0 && idx != self.zero_slot {
                return None;
            }
            idx = (idx + 1) & mask;
        }
    }

    #[cold]
    #[inline(never)]
    fn get_zero(&self) -> Option<i64> {
        let z = self.zero_slot;
        if z != NO_SLOT {
            Some(unsafe { (*self.ptr.add(z)).val })
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn insert(&mut self, key: i64, value: i64) -> bool {
        if key == 0 {
            return self.insert_zero(value);
        }
        let ptr = self.ptr;
        let mask = self.mask;
        let mut idx = home(key, self.shift);
        loop {
            let s = unsafe { ptr.add(idx) };
            let k = unsafe { (*s).key };
            if k == 0 {
                if idx != self.zero_slot {
                    if self.len == self.max_len {
                        self.grow_and_insert(key, value);
                        return true;
                    }
                    unsafe {
                        (*s).key = key;
                        (*s).val = value;
                    }
                    self.len += 1;
                    return true;
                }
            } else if k == key {
                unsafe { (*s).val = value };
                return false;
            }
            idx = (idx + 1) & mask;
        }
    }

    #[cold]
    #[inline(never)]
    fn insert_zero(&mut self, value: i64) -> bool {
        let z = self.zero_slot;
        if z != NO_SLOT {
            unsafe { (*self.ptr.add(z)).val = value };
            return false;
        }
        if self.len == self.max_len {
            self.grow();
        }
        let ptr = self.ptr;
        let mask = self.mask;
        let mut idx = 0usize; // home(0) is always 0
        loop {
            let s = unsafe { ptr.add(idx) };
            if unsafe { (*s).key } == 0 {
                unsafe {
                    (*s).key = 0;
                    (*s).val = value;
                }
                self.zero_slot = idx;
                self.len += 1;
                return true;
            }
            idx = (idx + 1) & mask;
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_and_insert(&mut self, key: i64, value: i64) {
        self.grow();
        let ptr = self.ptr;
        let mask = self.mask;
        let mut idx = home(key, self.shift);
        loop {
            let dst = unsafe { ptr.add(idx) };
            if unsafe { (*dst).key } == 0 && idx != self.zero_slot {
                unsafe {
                    (*dst).key = key;
                    (*dst).val = value;
                }
                self.len += 1;
                return;
            }
            idx = (idx + 1) & mask;
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let old_cap = self.mask + 1;
        let new_cap = old_cap << 1;
        let new_mask = new_cap - 1;
        let new_shift = self.shift - 1;
        let new_ptr = alloc_table(new_cap);

        let old_ptr = self.ptr;
        unsafe {
            for i in 0..old_cap {
                let s = *old_ptr.add(i);
                if s.key != 0 {
                    let mut idx = home(s.key, new_shift);
                    loop {
                        let dst = new_ptr.add(idx);
                        if (*dst).key == 0 {
                            *dst = s;
                            break;
                        }
                        idx = (idx + 1) & new_mask;
                    }
                }
            }

            if self.zero_slot != NO_SLOT {
                let v0 = (*old_ptr.add(self.zero_slot)).val;
                let mut idx = 0usize;
                loop {
                    let dst = new_ptr.add(idx);
                    if (*dst).key == 0 {
                        *dst = Slot { key: 0, val: v0 };
                        self.zero_slot = idx;
                        break;
                    }
                    idx = (idx + 1) & new_mask;
                }
            }

            dealloc_table(old_ptr, old_cap);
        }

        self.ptr = new_ptr;
        self.mask = new_mask;
        self.shift = new_shift;
        self.max_len = new_cap - (new_cap >> 3);
    }

    #[inline(always)]
    pub fn remove(&mut self, key: i64) -> bool {
        if key == 0 {
            return self.remove_zero();
        }
        let ptr = self.ptr;
        let mask = self.mask;
        let mut idx = home(key, self.shift);
        loop {
            let k = unsafe { (*ptr.add(idx)).key };
            if k == key {
                self.len -= 1;
                unsafe { self.backward_shift(idx) };
                return true;
            }
            if k == 0 && idx != self.zero_slot {
                return false;
            }
            idx = (idx + 1) & mask;
        }
    }

    #[cold]
    #[inline(never)]
    fn remove_zero(&mut self) -> bool {
        let hole = self.zero_slot;
        if hole == NO_SLOT {
            return false;
        }
        self.zero_slot = NO_SLOT;
        self.len -= 1;
        unsafe { self.backward_shift(hole) };
        true
    }

    #[inline(always)]
    unsafe fn backward_shift(&mut self, mut hole: usize) {
        let ptr = self.ptr;
        let mask = self.mask;
        let shift = self.shift;
        let mut curr = (hole + 1) & mask;
        loop {
            let s_ptr = unsafe { ptr.add(curr) };
            let k = unsafe { (*s_ptr).key };
            if k == 0 {
                if curr != self.zero_slot {
                    unsafe { (*ptr.add(hole)).key = 0 };
                    return;
                }
                if hole < curr {
                    unsafe { *ptr.add(hole) = *s_ptr };
                    self.zero_slot = hole;
                    hole = curr;
                }
            } else {
                let h = home(k, shift);
                if (hole.wrapping_sub(h) & mask) < (curr.wrapping_sub(h) & mask) {
                    unsafe { *ptr.add(hole) = *s_ptr };
                    hole = curr;
                }
            }
            curr = (curr + 1) & mask;
        }
    }

    pub fn scan(&self, out_keys: &mut [i64], out_vals: &mut [i64]) -> usize {
        let target = self.len;
        if target == 0 {
            return 0;
        }
        assert!(out_keys.len() >= target && out_vals.len() >= target);

        let ptr = self.ptr;
        let out_k = out_keys.as_mut_ptr();
        let out_v = out_vals.as_mut_ptr();
        let mut j = 0usize;

        if self.zero_slot != NO_SLOT {
            unsafe {
                *out_k = 0;
                *out_v = (*ptr.add(self.zero_slot)).val;
            }
            j = 1;
            if j == target {
                return 1;
            }
        }

        let mut i = 0usize;
        unsafe {
            while target - j >= 4 {
                let base = ptr.add(i);
                let s0 = *base;
                let s1 = *base.add(1);
                let s2 = *base.add(2);
                let s3 = *base.add(3);

                let b0 = (s0.key != 0) as usize;
                let b1 = (s1.key != 0) as usize;
                let b2 = (s2.key != 0) as usize;
                let b3 = (s3.key != 0) as usize;

                let j1 = j + b0;
                let j2 = j1 + b1;
                let j3 = j2 + b2;
                let j_next = j + ((b0 + b1) + (b2 + b3));

                *out_k.add(j) = s0.key;
                *out_v.add(j) = s0.val;
                *out_k.add(j1) = s1.key;
                *out_v.add(j1) = s1.val;
                *out_k.add(j2) = s2.key;
                *out_v.add(j2) = s2.val;
                *out_k.add(j3) = s3.key;
                *out_v.add(j3) = s3.val;

                j = j_next;
                i += 4;
            }

            while j < target {
                let s = *ptr.add(i);
                *out_k.add(j) = s.key;
                *out_v.add(j) = s.val;
                j += (s.key != 0) as usize;
                i += 1;
            }
        }

        target
    }
}

impl Drop for HashMap {
    fn drop(&mut self) {
        unsafe { dealloc_table(self.ptr, self.mask + 1) };
    }
}
