use core::hint::select_unpredictable;

/// Disjoint-set forest packed into a single flat `i32` array:
/// - For a root `r`: `data[r] = -(set size)` (`< 0`, since `1 <= size <= n < 2^31`).
/// - For a non-root `x`: `data[x] = parent(x)` (`>= 0`, since `0 <= parent < n < 2^31`).
pub struct UnionFind {
    data: Box<[i32]>,
    sets: u32,
}

impl UnionFind {
    #[inline]
    pub fn new(n: u32) -> UnionFind {
        UnionFind {
            data: vec![-1i32; n as usize].into_boxed_slice(),
            sets: n,
        }
    }

    #[inline(always)]
    pub fn find(&mut self, x: u32) -> u32 {
        let ptr = self.data.as_mut_ptr();
        unsafe {
            let p = *ptr.add(x as usize);
            let r = select_unpredictable(p < 0, x, p as u32);
            let val = *ptr.add(r as usize);
            if val < 0 {
                return r;
            }
            // Depth >= 2: `r == p` and `val == data[p] >= 0`.
            let gp = val as u32;
            let ggp = *ptr.add(gp as usize);
            if ggp < 0 {
                *ptr.add(x as usize) = val;
                return gp;
            }
            // Depth >= 3: walk to root, then full path compression.
            let mut root = ggp as u32;
            loop {
                let nxt = *ptr.add(root as usize);
                if nxt < 0 {
                    break;
                }
                root = nxt as u32;
            }
            let root_i32 = root as i32;
            *ptr.add(x as usize) = root_i32;
            *ptr.add(r as usize) = root_i32;
            let mut cur = gp;
            let mut nxt = ggp;
            while nxt != root_i32 {
                *ptr.add(cur as usize) = root_i32;
                cur = nxt as u32;
                nxt = *ptr.add(cur as usize);
            }
            root
        }
    }

    #[inline(always)]
    pub fn union(&mut self, a: u32, b: u32) -> bool {
        let ptr = self.data.as_mut_ptr();
        unsafe {
            let pa = *ptr.add(a as usize);
            let pb = *ptr.add(b as usize);
            let ra = select_unpredictable(pa < 0, a, pa as u32);
            let rb = select_unpredictable(pb < 0, b, pb as u32);
            let va = *ptr.add(ra as usize);
            let vb = *ptr.add(rb as usize);
            if (va & vb) < 0 {
                if ra == rb {
                    return false;
                }
                let new_size = va.wrapping_add(vb);
                let swap = va > vb;
                let parent = select_unpredictable(swap, rb, ra);
                let child = select_unpredictable(swap, ra, rb);
                *ptr.add(parent as usize) = new_size;
                *ptr.add(child as usize) = parent as i32;
                self.sets -= 1;
                return true;
            }
            self.union_slow(a, b, ra, va, rb, vb)
        }
    }

    #[inline(always)]
    pub fn connected(&mut self, a: u32, b: u32) -> bool {
        let ptr = self.data.as_mut_ptr();
        unsafe {
            let pa = *ptr.add(a as usize);
            let pb = *ptr.add(b as usize);
            let ra = select_unpredictable(pa < 0, a, pa as u32);
            let rb = select_unpredictable(pb < 0, b, pb as u32);
            let va = *ptr.add(ra as usize);
            let vb = *ptr.add(rb as usize);
            if (va & vb) < 0 {
                return ra == rb;
            }
            connected_slow(ptr, a, b, ra, va, rb, vb)
        }
    }

    #[inline(always)]
    pub fn set_size(&mut self, x: u32) -> u32 {
        let ptr = self.data.as_mut_ptr();
        unsafe {
            let p = *ptr.add(x as usize);
            let r = select_unpredictable(p < 0, x, p as u32);
            let val = *ptr.add(r as usize);
            if val < 0 {
                return val.wrapping_neg() as u32;
            }
            let (_, rval) = find_root_and_val_slow(ptr, x, r, val as u32);
            rval.wrapping_neg() as u32
        }
    }

    #[inline(always)]
    pub fn sets(&self) -> u32 {
        self.sets
    }

    #[inline(always)]
    pub fn len(&self) -> u32 {
        self.data.len() as u32
    }

    #[inline]
    pub fn parent(&self, x: u32) -> u32 {
        let p = unsafe { *self.data.get_unchecked(x as usize) };
        if p < 0 { x } else { p as u32 }
    }

    #[cold]
    #[inline(never)]
    fn union_slow(
        &mut self,
        a: u32,
        b: u32,
        mut ra: u32,
        mut va: i32,
        mut rb: u32,
        mut vb: i32,
    ) -> bool {
        let ptr = self.data.as_mut_ptr();
        unsafe {
            if va >= 0 {
                (ra, va) = find_root_and_val_slow(ptr, a, ra, va as u32);
                if vb >= 0 {
                    (rb, vb) = find_root_and_val_fresh(ptr, b);
                }
            } else {
                (rb, vb) = find_root_and_val_slow(ptr, b, rb, vb as u32);
            }
            if ra == rb {
                return false;
            }
            let new_size = va.wrapping_add(vb);
            let swap = va > vb;
            let parent = select_unpredictable(swap, rb, ra);
            let child = select_unpredictable(swap, ra, rb);
            *ptr.add(parent as usize) = new_size;
            *ptr.add(child as usize) = parent as i32;
        }
        self.sets -= 1;
        true
    }
}

/// Full path compression for an element `x` at depth >= 2, given `data[x] == p`
/// and `data[p] == gp >= 0`. Returns `(root, data[root])`.
#[cold]
#[inline(never)]
unsafe fn find_root_and_val_slow(ptr: *mut i32, x: u32, p: u32, gp: u32) -> (u32, i32) {
    unsafe {
        let ggp = *ptr.add(gp as usize);
        if ggp < 0 {
            *ptr.add(x as usize) = gp as i32;
            return (gp, ggp);
        }
        let mut root = ggp as u32;
        let rval = loop {
            let nxt = *ptr.add(root as usize);
            if nxt < 0 {
                break nxt;
            }
            root = nxt as u32;
        };
        let root_i32 = root as i32;
        *ptr.add(x as usize) = root_i32;
        *ptr.add(p as usize) = root_i32;
        let mut cur = gp;
        let mut nxt = ggp;
        while nxt != root_i32 {
            *ptr.add(cur as usize) = root_i32;
            cur = nxt as u32;
            nxt = *ptr.add(cur as usize);
        }
        (root, rval)
    }
}

#[inline(always)]
unsafe fn find_root_and_val_fresh(ptr: *mut i32, x: u32) -> (u32, i32) {
    unsafe {
        let p = *ptr.add(x as usize);
        if p < 0 {
            return (x, p);
        }
        let gp = *ptr.add(p as usize);
        if gp < 0 {
            return (p as u32, gp);
        }
        find_root_and_val_slow(ptr, x, p as u32, gp as u32)
    }
}

#[cold]
#[inline(never)]
unsafe fn connected_slow(
    ptr: *mut i32,
    a: u32,
    b: u32,
    mut ra: u32,
    va: i32,
    mut rb: u32,
    vb: i32,
) -> bool {
    unsafe {
        if va >= 0 {
            ra = find_root_and_val_slow(ptr, a, ra, va as u32).0;
            if vb >= 0 {
                rb = find_root_and_val_fresh(ptr, b).0;
            }
        } else {
            rb = find_root_and_val_slow(ptr, b, rb, vb as u32).0;
        }
    }
    ra == rb
}
