use std::hint::select_unpredictable;
use std::mem::MaybeUninit;

const NIL: u32 = 0;
const COLOR_BIT: u32 = 1u32 << 31;
const INDEX_MASK: u32 = !COLOR_BIT;

// 24-byte node (5.33 nodes per 128-byte Apple M3 cache line):
// - `key` and `children` sit in the first 16 bytes so descent touches one cache
//   line 93.75% of the time, while `val` sits in the same node for `get` hits
//   and `range` scans.
// - `children[0]` packs the left child index in bits 0..31 and the node's color
//   in bit 31 (1 = red, 0 = black).
// - `children[1]` stores the right child index (bit 31 is always 0).
// - `nodes[0]` is a permanent black NIL sentinel with `children = [0, 0]`.
#[repr(C)]
struct Node {
    key: i64,
    children: [u32; 2],
    val: i64,
}

pub struct RBTree {
    nodes: Vec<Node>,
    root: u32,
    free_head: u32,
    len: usize,
}

impl RBTree {
    pub fn new() -> Self {
        let mut nodes = Vec::with_capacity(64);
        nodes.push(Node {
            key: 0,
            children: [0, 0],
            val: 0,
        });
        Self {
            nodes,
            root: NIL,
            free_head: NIL,
            len: 0,
        }
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    fn is_red(&self, idx: u32) -> bool {
        unsafe { (self.nodes.get_unchecked(idx as usize).children[0] as i32) < 0 }
    }

    #[inline(always)]
    fn set_red(&mut self, idx: u32) {
        unsafe {
            self.nodes.get_unchecked_mut(idx as usize).children[0] |= COLOR_BIT;
        }
    }

    #[inline(always)]
    fn set_black(&mut self, idx: u32) {
        unsafe {
            self.nodes.get_unchecked_mut(idx as usize).children[0] &= INDEX_MASK;
        }
    }

    #[inline(always)]
    fn left(&self, idx: u32) -> u32 {
        unsafe { self.nodes.get_unchecked(idx as usize).children[0] & INDEX_MASK }
    }

    #[inline(always)]
    fn right(&self, idx: u32) -> u32 {
        unsafe { self.nodes.get_unchecked(idx as usize).children[1] }
    }

    #[inline(always)]
    fn child(&self, idx: u32, dir: usize) -> u32 {
        unsafe { *self.nodes.get_unchecked(idx as usize).children.get_unchecked(dir) & INDEX_MASK }
    }

    #[inline(always)]
    fn set_child(&mut self, idx: u32, dir: usize, c: u32) {
        unsafe {
            let slot = self
                .nodes
                .get_unchecked_mut(idx as usize)
                .children
                .get_unchecked_mut(dir);
            *slot = (*slot & COLOR_BIT) | c;
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let cur_cap = self.nodes.capacity();
        let add = cur_cap.max(64);
        self.nodes.reserve_exact(add);
    }

    #[inline(always)]
    fn alloc_node(&mut self, key: i64, val: i64) -> u32 {
        let fh = self.free_head;
        if fh != NIL {
            unsafe {
                let node = self.nodes.get_unchecked_mut(fh as usize);
                self.free_head = node.children[1];
                node.key = key;
                node.children[0] = COLOR_BIT; // left = NIL, color = RED
                node.children[1] = NIL;
                node.val = val;
            }
            return fh;
        }
        let idx = self.nodes.len();
        if idx == self.nodes.capacity() {
            self.grow();
        }
        unsafe {
            self.nodes.as_mut_ptr().add(idx).write(Node {
                key,
                children: [COLOR_BIT, NIL],
                val,
            });
            self.nodes.set_len(idx + 1);
        }
        idx as u32
    }

    #[inline(always)]
    fn free_node(&mut self, idx: u32) {
        unsafe {
            self.nodes.get_unchecked_mut(idx as usize).children[1] = self.free_head;
        }
        self.free_head = idx;
    }

    #[inline(always)]
    pub fn get(&self, key: i64) -> Option<i64> {
        let mut cur = self.root;
        let ptr = self.nodes.as_ptr();
        while cur != NIL {
            let node = unsafe { &*ptr.add(cur as usize) };
            let k = node.key;
            if key == k {
                return Some(node.val);
            }
            let left = node.children[0] & INDEX_MASK;
            let right = node.children[1];
            cur = select_unpredictable(key > k, right, left);
        }
        None
    }

    #[inline]
    pub fn insert(&mut self, key: i64, value: i64) -> bool {
        let mut cur = self.root;
        if cur == NIL {
            let z = self.alloc_node(key, value);
            self.set_black(z);
            self.root = z;
            self.len = 1;
            return true;
        }

        let mut path_buf = MaybeUninit::<[u32; 64]>::uninit();
        let path = path_buf.as_mut_ptr() as *mut u32;
        let mut sp = 0usize;
        let ptr = self.nodes.as_mut_ptr();
        while cur != NIL {
            let node = unsafe { &mut *ptr.add(cur as usize) };
            let k = node.key;
            if key == k {
                node.val = value;
                return false;
            }
            let go_right = key > k;
            unsafe {
                *path.add(sp) = (cur << 1) | (go_right as u32);
            }
            sp += 1;
            let left = node.children[0] & INDEX_MASK;
            let right = node.children[1];
            cur = select_unpredictable(go_right, right, left);
        }

        let z = self.alloc_node(key, value);
        sp -= 1;
        let p_entry = unsafe { *path.add(sp) };
        let p = p_entry >> 1;
        let p_dir = (p_entry & 1) as usize;
        self.set_child(p, p_dir, z);
        self.len += 1;

        if self.is_red(p) {
            self.insert_fixup(path, sp, p, p_dir);
        }
        true
    }

    fn insert_fixup(&mut self, path: *const u32, mut sp: usize, mut p: u32, mut p_dir: usize) {
        loop {
            sp -= 1;
            let gp_entry = unsafe { *path.add(sp) };
            let gp = gp_entry >> 1;
            let gp_dir = (gp_entry & 1) as usize;
            let opp = 1 - gp_dir;
            let uncle = self.child(gp, opp);

            if self.is_red(uncle) {
                self.set_black(p);
                self.set_black(uncle);
                if sp == 0 {
                    return;
                }
                self.set_red(gp);
                sp -= 1;
                let next_p_entry = unsafe { *path.add(sp) };
                p = next_p_entry >> 1;
                if !self.is_red(p) {
                    return;
                }
                p_dir = (next_p_entry & 1) as usize;
            } else {
                let new_top = if p_dir != gp_dir {
                    // Inner child (zig-zag): direct double rotation.
                    let cur = self.child(p, opp);
                    let cl = self.child(cur, gp_dir);
                    let cr = self.child(cur, opp);
                    self.set_child(p, opp, cl);
                    self.set_child(gp, gp_dir, cr);
                    self.set_child(cur, gp_dir, p);
                    self.set_child(cur, opp, gp);
                    self.set_black(cur);
                    self.set_red(gp);
                    cur
                } else {
                    // Outer child (straight line): single rotation.
                    let b = self.child(p, opp);
                    self.set_child(gp, gp_dir, b);
                    self.set_child(p, opp, gp);
                    self.set_black(p);
                    self.set_red(gp);
                    p
                };
                if sp == 0 {
                    self.root = new_top;
                } else {
                    let ggp_entry = unsafe { *path.add(sp - 1) };
                    self.set_child(ggp_entry >> 1, (ggp_entry & 1) as usize, new_top);
                }
                return;
            }
        }
    }

    #[inline]
    pub fn remove(&mut self, key: i64) -> bool {
        let mut cur = self.root;
        let mut path_buf = MaybeUninit::<[u32; 64]>::uninit();
        let path = path_buf.as_mut_ptr() as *mut u32;
        let mut sp = 0usize;
        let ptr = self.nodes.as_ptr();
        while cur != NIL {
            let node = unsafe { &*ptr.add(cur as usize) };
            let k = node.key;
            if key == k {
                break;
            }
            let go_right = key > k;
            unsafe {
                *path.add(sp) = (cur << 1) | (go_right as u32);
            }
            sp += 1;
            let left = node.children[0] & INDEX_MASK;
            let right = node.children[1];
            cur = select_unpredictable(go_right, right, left);
        }
        if cur == NIL {
            return false;
        }

        let z = cur;
        let z_left = self.left(z);
        let z_right = self.right(z);
        let y;
        let x;

        if z_left == NIL {
            y = z;
            x = z_right;
        } else if z_right == NIL {
            y = z;
            x = z_left;
        } else {
            unsafe {
                *path.add(sp) = (z << 1) | 1;
            }
            sp += 1;
            let mut s = z_right;
            loop {
                let sl = self.left(s);
                if sl == NIL {
                    break;
                }
                unsafe {
                    *path.add(sp) = s << 1;
                }
                sp += 1;
                s = sl;
            }
            unsafe {
                let (sk, sv) = {
                    let sn = self.nodes.get_unchecked(s as usize);
                    (sn.key, sn.val)
                };
                let zn = self.nodes.get_unchecked_mut(z as usize);
                zn.key = sk;
                zn.val = sv;
            }
            y = s;
            x = self.right(s);
        }

        let y_was_black = !self.is_red(y);
        self.len -= 1;

        if sp == 0 {
            self.root = x;
            self.set_black(x);
            self.free_node(y);
            if x == NIL {
                self.nodes.truncate(1);
                self.free_head = NIL;
            }
            return true;
        }

        let p_entry = unsafe { *path.add(sp - 1) };
        self.set_child(p_entry >> 1, (p_entry & 1) as usize, x);
        self.free_node(y);

        if !y_was_black {
            return true;
        }
        if self.is_red(x) {
            self.set_black(x);
            return true;
        }

        self.remove_fixup(path, sp);
        true
    }

    fn remove_fixup(&mut self, path: *mut u32, mut sp: usize) {
        while sp > 0 {
            sp -= 1;
            let p_entry = unsafe { *path.add(sp) };
            let p = p_entry >> 1;
            let dir = (p_entry & 1) as usize;
            let opp = 1 - dir;
            let mut w = self.child(p, opp);

            // Case 1: Red sibling -> rotate p toward dir to get a black sibling.
            if self.is_red(w) {
                let b = self.child(w, dir);
                self.set_child(p, opp, b);
                self.set_child(w, dir, p);
                self.set_black(w);
                self.set_red(p);
                if sp == 0 {
                    self.root = w;
                } else {
                    let gp_entry = unsafe { *path.add(sp - 1) };
                    self.set_child(gp_entry >> 1, (gp_entry & 1) as usize, w);
                }
                unsafe {
                    *path.add(sp) = (w << 1) | (dir as u32);
                }
                sp += 1;
                w = b;
            }

            let w_near = self.child(w, dir);
            let mut w_far = self.child(w, opp);

            if !self.is_red(w_far) {
                if !self.is_red(w_near) {
                    // Case 2: Both nephews are black -> recolor sibling red, propagate up.
                    self.set_red(w);
                    if self.is_red(p) {
                        self.set_black(p);
                        return;
                    }
                    continue;
                }
                // Case 3: Near nephew is red, far nephew is black -> rotate w toward opp.
                let b = self.child(w_near, opp);
                self.set_child(w, dir, b);
                self.set_child(w_near, opp, w);
                w_far = w;
                w = w_near;
            }

            // Case 4: Far nephew is red -> copy p's color to w, rotate p toward dir.
            let p_color = unsafe { self.nodes.get_unchecked(p as usize).children[0] & COLOR_BIT };
            unsafe {
                let w_left = &mut self.nodes.get_unchecked_mut(w as usize).children[0];
                *w_left = (*w_left & INDEX_MASK) | p_color;
            }
            self.set_black(p);
            self.set_black(w_far);
            let b = self.child(w, dir);
            self.set_child(p, opp, b);
            self.set_child(w, dir, p);
            if sp == 0 {
                self.root = w;
            } else {
                let gp_entry = unsafe { *path.add(sp - 1) };
                self.set_child(gp_entry >> 1, (gp_entry & 1) as usize, w);
            }
            return;
        }
    }

    pub fn range(&self, lo: i64, hi: i64, out_keys: &mut [i64], out_vals: &mut [i64]) -> usize {
        let limit = out_keys.len().min(out_vals.len());
        if lo > hi || limit == 0 || self.root == NIL {
            return 0;
        }

        let ptr = self.nodes.as_ptr();
        let mut stack_buf = MaybeUninit::<[u32; 65]>::uninit();
        let stack = stack_buf.as_mut_ptr() as *mut u32;
        let mut sp = 0usize;
        let mut cur = self.root;

        while cur != NIL {
            let node = unsafe { &*ptr.add(cur as usize) };
            let k = node.key;
            let go_right = lo > k;
            unsafe {
                *stack.add(sp) = cur;
            }
            sp += (!go_right) as usize;
            if lo == k {
                break;
            }
            let left = node.children[0] & INDEX_MASK;
            let right = node.children[1];
            cur = select_unpredictable(go_right, right, left);
        }

        if sp == 0 {
            return 0;
        }

        let out_k = out_keys.as_mut_ptr();
        let out_v = out_vals.as_mut_ptr();
        let mut count = 0usize;

        sp -= 1;
        cur = unsafe { *stack.add(sp) };

        loop {
            let node = unsafe { &*ptr.add(cur as usize) };
            let k = node.key;
            if k > hi {
                break;
            }
            unsafe {
                *out_k.add(count) = k;
                *out_v.add(count) = node.val;
            }
            count += 1;
            if count == limit {
                break;
            }

            let mut next = node.children[1];
            if next != NIL {
                loop {
                    let n_left = unsafe { (*ptr.add(next as usize)).children[0] & INDEX_MASK };
                    if n_left == NIL {
                        cur = next;
                        break;
                    }
                    unsafe {
                        *stack.add(sp) = next;
                    }
                    sp += 1;
                    next = n_left;
                }
            } else {
                if sp == 0 {
                    break;
                }
                sp -= 1;
                cur = unsafe { *stack.add(sp) };
            }
        }

        count
    }

    pub fn height(&self) -> usize {
        if self.root == NIL {
            return 0;
        }
        let ptr = self.nodes.as_ptr();
        let mut stack_buf = MaybeUninit::<[(u32, u32); 128]>::uninit();
        let stack = stack_buf.as_mut_ptr() as *mut (u32, u32);
        unsafe {
            *stack = (self.root, 1);
        }
        let mut sp = 1usize;
        let mut max_h = 0u32;
        while sp > 0 {
            sp -= 1;
            let (u, h) = unsafe { *stack.add(sp) };
            if h > max_h {
                max_h = h;
            }
            let node = unsafe { &*ptr.add(u as usize) };
            let l = node.children[0] & INDEX_MASK;
            let r = node.children[1];
            if l != NIL {
                unsafe {
                    *stack.add(sp) = (l, h + 1);
                }
                sp += 1;
            }
            if r != NIL {
                unsafe {
                    *stack.add(sp) = (r, h + 1);
                }
                sp += 1;
            }
        }
        max_h as usize
    }
}
