use std::collections::BinaryHeap;
use std::mem::MaybeUninit;

const MAX_ENTRIES: usize = 16;
const MIN_ENTRIES: usize = 6;
const MAX_HEIGHT: usize = 20;

const BITS: [u32; 16] = [
    1 << 0,
    1 << 1,
    1 << 2,
    1 << 3,
    1 << 4,
    1 << 5,
    1 << 6,
    1 << 7,
    1 << 8,
    1 << 9,
    1 << 10,
    1 << 11,
    1 << 12,
    1 << 13,
    1 << 14,
    1 << 15,
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Rect {
    const ZERO: Self = Self { x0: 0, y0: 0, x1: 0, y1: 0 };
}

/// 256 bytes = exactly 2 cache lines (128B each on Apple M3).
/// Cache line 0 holds x0 & x1; cache line 1 holds y0 & y1.
/// SoA layout allows 16-wide auto-vectorized NEON comparisons & min/max.
#[repr(C, align(128))]
#[derive(Clone, Copy)]
struct NodeBoxes {
    x0: [i32; MAX_ENTRIES],
    x1: [i32; MAX_ENTRIES],
    y0: [i32; MAX_ENTRIES],
    y1: [i32; MAX_ENTRIES],
}

impl NodeBoxes {
    const ZERO: Self = Self {
        x0: [0; MAX_ENTRIES],
        x1: [0; MAX_ENTRIES],
        y0: [0; MAX_ENTRIES],
        y1: [0; MAX_ENTRIES],
    };

    #[inline(always)]
    fn get_rect(&self, i: usize) -> Rect {
        debug_assert!(i < MAX_ENTRIES);
        unsafe {
            Rect {
                x0: *self.x0.get_unchecked(i),
                y0: *self.y0.get_unchecked(i),
                x1: *self.x1.get_unchecked(i),
                y1: *self.y1.get_unchecked(i),
            }
        }
    }

    #[inline(always)]
    fn set_rect(&mut self, i: usize, r: Rect) {
        debug_assert!(i < MAX_ENTRIES);
        unsafe {
            *self.x0.get_unchecked_mut(i) = r.x0;
            *self.x1.get_unchecked_mut(i) = r.x1;
            *self.y0.get_unchecked_mut(i) = r.y0;
            *self.y1.get_unchecked_mut(i) = r.y1;
        }
    }

    #[inline(always)]
    fn copy_slot(&mut self, dst: usize, src: usize) {
        debug_assert!(dst < MAX_ENTRIES && src < MAX_ENTRIES);
        unsafe {
            *self.x0.get_unchecked_mut(dst) = *self.x0.get_unchecked(src);
            *self.x1.get_unchecked_mut(dst) = *self.x1.get_unchecked(src);
            *self.y0.get_unchecked_mut(dst) = *self.y0.get_unchecked(src);
            *self.y1.get_unchecked_mut(dst) = *self.y1.get_unchecked(src);
        }
    }
}

#[derive(Clone, Copy)]
struct PqItem {
    /// `(dist << 5) | (level as u64)`: smaller distance first; ties broken by smaller level (closer to leaf).
    key: u64,
    node: u32,
}

#[derive(Clone, Copy)]
struct DiveFrame {
    dists: [u64; MAX_ENTRIES],
    node: u32,
    len: u8,
    best_i: u8,
    level: u8,
}

impl DiveFrame {
    const ZERO: Self = Self {
        dists: [0; MAX_ENTRIES],
        node: 0,
        len: 0,
        best_i: 0,
        level: 0,
    };
}

pub struct RTree {
    // Separate pools for internal nodes and leaf nodes:
    // At 400k entries, all internal nodes (~4k) fit entirely in L2 cache (~1.3 MB),
    // and leaf_vals (~2.4 MB) also stays compact in L2 for containment bulk copies and remove scans.
    int_boxes: Vec<NodeBoxes>,
    int_vals: Vec<[u32; MAX_ENTRIES]>,
    int_lens: Vec<u8>,
    int_free: Vec<u32>,

    leaf_boxes: Vec<NodeBoxes>,
    leaf_vals: Vec<[u32; MAX_ENTRIES]>,
    leaf_lens: Vec<u8>,
    leaf_free: Vec<u32>,

    root: u32,
    height: usize,
    len: usize,

    // Reusable scratch for nearest()
    pq: Vec<PqItem>,
    large_heap: BinaryHeap<(u64, i32)>,
}

// ------------------------------------------------------------------ SIMD-friendly node kernels

#[inline(always)]
fn intersect_mask(b: &NodeBoxes, len: usize, qx0: i32, qy0: i32, qx1: i32, qy1: i32) -> u32 {
    let mut mask = 0u32;
    for i in 0..MAX_ENTRIES {
        let hit = (b.x0[i] <= qx1) & (qx0 <= b.x1[i]) & (b.y0[i] <= qy1) & (qy0 <= b.y1[i]);
        mask |= if hit { BITS[i] } else { 0 };
    }
    mask & ((1u32 << len) - 1)
}

#[inline(always)]
fn contains_mask(b: &NodeBoxes, len: usize, rx0: i32, ry0: i32, rx1: i32, ry1: i32) -> u32 {
    let mut mask = 0u32;
    for i in 0..MAX_ENTRIES {
        let hit = (b.x0[i] <= rx0) & (rx1 <= b.x1[i]) & (b.y0[i] <= ry0) & (ry1 <= b.y1[i]);
        mask |= if hit { BITS[i] } else { 0 };
    }
    mask & ((1u32 << len) - 1)
}

#[inline(always)]
fn find_id_mask(vals: &[u32; MAX_ENTRIES], len: usize, target: u32) -> u32 {
    let mut mask = 0u32;
    for i in 0..MAX_ENTRIES {
        mask |= if vals[i] == target { BITS[i] } else { 0 };
    }
    mask & ((1u32 << len) - 1)
}

#[inline(always)]
fn calc_dists(b: &NodeBoxes, qx: i32, qy: i32) -> [u64; MAX_ENTRIES] {
    let mut dists = [0u64; MAX_ENTRIES];
    for i in 0..MAX_ENTRIES {
        let dx1 = b.x0[i] - qx;
        let dx2 = qx - b.x1[i];
        let dx = dx1.max(dx2).max(0) as u64;
        let dy1 = b.y0[i] - qy;
        let dy2 = qy - b.y1[i];
        let dy = dy1.max(dy2).max(0) as u64;
        dists[i] = dx * dx + dy * dy;
    }
    dists
}

#[inline(always)]
fn choose_subtree(b: &NodeBoxes, len: usize, r: Rect) -> usize {
    debug_assert!(len >= 1 && len <= MAX_ENTRIES);
    let mut areas = [0i64; MAX_ENTRIES];
    let mut enls = [0i64; MAX_ENTRIES];
    for i in 0..MAX_ENTRIES {
        let x0 = b.x0[i];
        let x1 = b.x1[i];
        let y0 = b.y0[i];
        let y1 = b.y1[i];
        let area = ((x1 - x0) as i64) * ((y1 - y0) as i64);
        let ux0 = if x0 < r.x0 { x0 } else { r.x0 };
        let ux1 = if x1 > r.x1 { x1 } else { r.x1 };
        let uy0 = if y0 < r.y0 { y0 } else { r.y0 };
        let uy1 = if y1 > r.y1 { y1 } else { r.y1 };
        let new_area = ((ux1 - ux0) as i64) * ((uy1 - uy0) as i64);
        areas[i] = area;
        enls[i] = new_area - area;
    }

    let mut best_idx = 0usize;
    let mut best_enl = enls[0];
    let mut best_area = areas[0];
    for i in 1..len {
        let e = unsafe { *enls.get_unchecked(i) };
        let a = unsafe { *areas.get_unchecked(i) };
        let better = (e < best_enl) | ((e == best_enl) & (a < best_area));
        if better {
            best_enl = e;
            best_area = a;
            best_idx = i;
        }
    }
    best_idx
}

#[inline(always)]
fn compute_mbr(b: &NodeBoxes, len: usize) -> Rect {
    debug_assert!(len >= 1 && len <= MAX_ENTRIES);
    let mut x0 = b.x0[0];
    let mut x1 = b.x1[0];
    let mut y0 = b.y0[0];
    let mut y1 = b.y1[0];
    for i in 1..len {
        let cx0 = unsafe { *b.x0.get_unchecked(i) };
        let cx1 = unsafe { *b.x1.get_unchecked(i) };
        let cy0 = unsafe { *b.y0.get_unchecked(i) };
        let cy1 = unsafe { *b.y1.get_unchecked(i) };
        if cx0 < x0 { x0 = cx0; }
        if cx1 > x1 { x1 = cx1; }
        if cy0 < y0 { y0 = cy0; }
        if cy1 > y1 { y1 = cy1; }
    }
    Rect { x0, y0, x1, y1 }
}

/// Guttman's quadratic split of 17 entries (16 currently in b0/v0 + 1 new entry)
/// into (b0, v0) and (b1, v1). Returns (len0, mbr0, len1, mbr1).
#[inline(never)]
fn quadratic_split(
    b0: &mut NodeBoxes,
    v0: &mut [u32; MAX_ENTRIES],
    b1: &mut NodeBoxes,
    v1: &mut [u32; MAX_ENTRIES],
    new_rect: Rect,
    new_val: u32,
) -> (u8, Rect, u8, Rect) {
    let mut x0 = [0i32; 17];
    let mut x1 = [0i32; 17];
    let mut y0 = [0i32; 17];
    let mut y1 = [0i32; 17];
    let mut val = [0u32; 17];
    let mut areas = [0i64; 17];

    x0[..16].copy_from_slice(&b0.x0);
    x1[..16].copy_from_slice(&b0.x1);
    y0[..16].copy_from_slice(&b0.y0);
    y1[..16].copy_from_slice(&b0.y1);
    val[..16].copy_from_slice(v0);

    x0[16] = new_rect.x0;
    x1[16] = new_rect.x1;
    y0[16] = new_rect.y0;
    y1[16] = new_rect.y1;
    val[16] = new_val;

    for i in 0..17 {
        areas[i] = ((x1[i] - x0[i]) as i64) * ((y1[i] - y0[i]) as i64);
    }

    // 1. PickSeeds: pair with largest d = area(union(Ei, Ej)) - area(Ei) - area(Ej)
    let mut best_d = i64::MIN;
    let mut seed0 = 0usize;
    let mut seed1 = 1usize;
    for i in 0..16 {
        let ix0 = x0[i];
        let ix1 = x1[i];
        let iy0 = y0[i];
        let iy1 = y1[i];
        let iarea = areas[i];
        let mut row_best_d = i64::MIN;
        let mut row_best_j = i + 1;
        for j in (i + 1)..17 {
            let ux0 = if ix0 < x0[j] { ix0 } else { x0[j] };
            let ux1 = if ix1 > x1[j] { ix1 } else { x1[j] };
            let uy0 = if iy0 < y0[j] { iy0 } else { y0[j] };
            let uy1 = if iy1 > y1[j] { iy1 } else { y1[j] };
            let d = ((ux1 - ux0) as i64) * ((uy1 - uy0) as i64) - areas[j];
            if d > row_best_d {
                row_best_d = d;
                row_best_j = j;
            }
        }
        let d = row_best_d - iarea;
        if d > best_d {
            best_d = d;
            seed0 = i;
            seed1 = row_best_j;
        }
    }

    // Initialize group 0 with seed0 and group 1 with seed1
    b0.x0[0] = x0[seed0];
    b0.x1[0] = x1[seed0];
    b0.y0[0] = y0[seed0];
    b0.y1[0] = y1[seed0];
    v0[0] = val[seed0];
    let mut c0 = 1usize;
    let mut g0 = Rect { x0: x0[seed0], y0: y0[seed0], x1: x1[seed0], y1: y1[seed0] };
    let mut area0 = areas[seed0];

    b1.x0[0] = x0[seed1];
    b1.x1[0] = x1[seed1];
    b1.y0[0] = y0[seed1];
    b1.y1[0] = y1[seed1];
    v1[0] = val[seed1];
    let mut c1 = 1usize;
    let mut g1 = Rect { x0: x0[seed1], y0: y0[seed1], x1: x1[seed1], y1: y1[seed1] };
    let mut area1 = areas[seed1];

    // Remaining unassigned entries and cached enlargements for each group
    let mut rem = [0u8; 15];
    let mut rem_len = 0usize;
    for i in 0..17 {
        if i != seed0 && i != seed1 {
            rem[rem_len] = i as u8;
            rem_len += 1;
        }
    }

    let mut d0_cache = [0i64; 15];
    let mut d1_cache = [0i64; 15];
    for k in 0..15 {
        let j = rem[k] as usize;
        let ux0 = if g0.x0 < x0[j] { g0.x0 } else { x0[j] };
        let ux1 = if g0.x1 > x1[j] { g0.x1 } else { x1[j] };
        let uy0 = if g0.y0 < y0[j] { g0.y0 } else { y0[j] };
        let uy1 = if g0.y1 > y1[j] { g0.y1 } else { y1[j] };
        d0_cache[k] = ((ux1 - ux0) as i64) * ((uy1 - uy0) as i64) - area0;

        let vx0 = if g1.x0 < x0[j] { g1.x0 } else { x0[j] };
        let vx1 = if g1.x1 > x1[j] { g1.x1 } else { x1[j] };
        let vy0 = if g1.y0 < y0[j] { g1.y0 } else { y0[j] };
        let vy1 = if g1.y1 > y1[j] { g1.y1 } else { y1[j] };
        d1_cache[k] = ((vx1 - vx0) as i64) * ((vy1 - vy0) as i64) - area1;
    }

    // 2. Assign remaining entries
    while rem_len > 0 {
        if c0 + rem_len == MIN_ENTRIES {
            for k in 0..rem_len {
                let e = rem[k] as usize;
                b0.x0[c0] = x0[e];
                b0.x1[c0] = x1[e];
                b0.y0[c0] = y0[e];
                b0.y1[c0] = y1[e];
                v0[c0] = val[e];
                c0 += 1;
                if x0[e] < g0.x0 { g0.x0 = x0[e]; }
                if x1[e] > g0.x1 { g0.x1 = x1[e]; }
                if y0[e] < g0.y0 { g0.y0 = y0[e]; }
                if y1[e] > g0.y1 { g0.y1 = y1[e]; }
            }
            break;
        }
        if c1 + rem_len == MIN_ENTRIES {
            for k in 0..rem_len {
                let e = rem[k] as usize;
                b1.x0[c1] = x0[e];
                b1.x1[c1] = x1[e];
                b1.y0[c1] = y0[e];
                b1.y1[c1] = y1[e];
                v1[c1] = val[e];
                c1 += 1;
                if x0[e] < g1.x0 { g1.x0 = x0[e]; }
                if x1[e] > g1.x1 { g1.x1 = x1[e]; }
                if y0[e] < g1.y0 { g1.y0 = y0[e]; }
                if y1[e] > g1.y1 { g1.y1 = y1[e]; }
            }
            break;
        }

        // PickNext: entry with largest |d0 - d1|
        let mut best_k = 0usize;
        let mut best_diff = -1i64;
        for k in 0..rem_len {
            let diff = (d0_cache[k] - d1_cache[k]).abs();
            if diff > best_diff {
                best_diff = diff;
                best_k = k;
            }
        }

        let e = rem[best_k] as usize;
        let d0 = d0_cache[best_k];
        let d1 = d1_cache[best_k];

        rem_len -= 1;
        rem[best_k] = rem[rem_len];
        d0_cache[best_k] = d0_cache[rem_len];
        d1_cache[best_k] = d1_cache[rem_len];

        let to_g0 = if d0 != d1 {
            d0 < d1
        } else if area0 != area1 {
            area0 < area1
        } else {
            c0 <= c1
        };

        if to_g0 {
            b0.x0[c0] = x0[e];
            b0.x1[c0] = x1[e];
            b0.y0[c0] = y0[e];
            b0.y1[c0] = y1[e];
            v0[c0] = val[e];
            c0 += 1;

            let nx0 = if g0.x0 < x0[e] { g0.x0 } else { x0[e] };
            let nx1 = if g0.x1 > x1[e] { g0.x1 } else { x1[e] };
            let ny0 = if g0.y0 < y0[e] { g0.y0 } else { y0[e] };
            let ny1 = if g0.y1 > y1[e] { g0.y1 } else { y1[e] };
            if nx0 != g0.x0 || nx1 != g0.x1 || ny0 != g0.y0 || ny1 != g0.y1 {
                g0 = Rect { x0: nx0, y0: ny0, x1: nx1, y1: ny1 };
                area0 = ((nx1 - nx0) as i64) * ((ny1 - ny0) as i64);
                for k in 0..rem_len {
                    let j = rem[k] as usize;
                    let ux0 = if nx0 < x0[j] { nx0 } else { x0[j] };
                    let ux1 = if nx1 > x1[j] { nx1 } else { x1[j] };
                    let uy0 = if ny0 < y0[j] { ny0 } else { y0[j] };
                    let uy1 = if ny1 > y1[j] { ny1 } else { y1[j] };
                    d0_cache[k] = ((ux1 - ux0) as i64) * ((uy1 - uy0) as i64) - area0;
                }
            }
        } else {
            b1.x0[c1] = x0[e];
            b1.x1[c1] = x1[e];
            b1.y0[c1] = y0[e];
            b1.y1[c1] = y1[e];
            v1[c1] = val[e];
            c1 += 1;

            let nx0 = if g1.x0 < x0[e] { g1.x0 } else { x0[e] };
            let nx1 = if g1.x1 > x1[e] { g1.x1 } else { x1[e] };
            let ny0 = if g1.y0 < y0[e] { g1.y0 } else { y0[e] };
            let ny1 = if g1.y1 > y1[e] { g1.y1 } else { y1[e] };
            if nx0 != g1.x0 || nx1 != g1.x1 || ny0 != g1.y0 || ny1 != g1.y1 {
                g1 = Rect { x0: nx0, y0: ny0, x1: nx1, y1: ny1 };
                area1 = ((nx1 - nx0) as i64) * ((ny1 - ny0) as i64);
                for k in 0..rem_len {
                    let j = rem[k] as usize;
                    let vx0 = if nx0 < x0[j] { nx0 } else { x0[j] };
                    let vx1 = if nx1 > x1[j] { nx1 } else { x1[j] };
                    let vy0 = if ny0 < y0[j] { ny0 } else { y0[j] };
                    let vy1 = if ny1 > y1[j] { ny1 } else { y1[j] };
                    d1_cache[k] = ((vx1 - vx0) as i64) * ((vy1 - vy0) as i64) - area1;
                }
            }
        }
    }

    (c0 as u8, g0, c1 as u8, g1)
}

// ------------------------------------------------------------------ 4-ary min-heap for nearest()

#[inline(always)]
fn pq_push(pq: &mut Vec<PqItem>, item: PqItem) {
    let mut i = pq.len();
    pq.push(item);
    unsafe {
        let ptr = pq.as_mut_ptr();
        while i > 0 {
            let parent = (i - 1) >> 2;
            let p_item = *ptr.add(parent);
            if item.key < p_item.key {
                *ptr.add(i) = p_item;
                i = parent;
            } else {
                break;
            }
        }
        *ptr.add(i) = item;
    }
}

#[inline(always)]
fn pq_pop(pq: &mut Vec<PqItem>) -> Option<PqItem> {
    let len = pq.len();
    if len == 0 {
        return None;
    }
    unsafe {
        let ptr = pq.as_mut_ptr();
        let top = *ptr;
        let new_len = len - 1;
        pq.set_len(new_len);
        if new_len > 0 {
            let item = *ptr.add(new_len);
            let mut i = 0usize;
            loop {
                let first = (i << 2) + 1;
                if first >= new_len {
                    break;
                }
                let end = (first + 4).min(new_len);
                let mut best = first;
                let mut best_key = (*ptr.add(first)).key;
                let mut c = first + 1;
                while c < end {
                    let ck = (*ptr.add(c)).key;
                    if ck < best_key {
                        best_key = ck;
                        best = c;
                    }
                    c += 1;
                }
                if best_key < item.key {
                    *ptr.add(i) = *ptr.add(best);
                    i = best;
                } else {
                    break;
                }
            }
            *ptr.add(i) = item;
        }
        Some(top)
    }
}

// ------------------------------------------------------------------ Top-K collectors for nearest()

trait TopK {
    fn bound_dist(&self) -> u64;
    fn visit_leaf(&mut self, b: &NodeBoxes, vals: &[u32; MAX_ENTRIES], len: usize, qx: i32, qy: i32);
}

struct Top1 {
    best_dist: u64,
    best_id: i32,
}

impl TopK for Top1 {
    #[inline(always)]
    fn bound_dist(&self) -> u64 {
        self.best_dist
    }

    #[inline(always)]
    fn visit_leaf(&mut self, b: &NodeBoxes, vals: &[u32; MAX_ENTRIES], len: usize, qx: i32, qy: i32) {
        let dists = calc_dists(b, qx, qy);
        let mut bd = self.best_dist;
        let mut bi = self.best_id;
        for i in 0..len {
            let d = unsafe { *dists.get_unchecked(i) };
            if d <= bd {
                let id = unsafe { *vals.get_unchecked(i) } as i32;
                if d < bd || id < bi {
                    bd = d;
                    bi = id;
                }
            }
        }
        self.best_dist = bd;
        self.best_id = bi;
    }
}

struct TopSmall {
    dists: [u64; 16],
    ids: [i32; 16],
    len: usize,
    k: usize,
    bound_dist: u64,
    bound_id: i32,
}

impl TopK for TopSmall {
    #[inline(always)]
    fn bound_dist(&self) -> u64 {
        self.bound_dist
    }

    #[inline(always)]
    fn visit_leaf(&mut self, b: &NodeBoxes, vals: &[u32; MAX_ENTRIES], len: usize, qx: i32, qy: i32) {
        let dists = calc_dists(b, qx, qy);
        let mut bd = self.bound_dist;
        let mut bi = self.bound_id;
        let k = self.k;

        if self.len == k {
            for i in 0..len {
                let d = unsafe { *dists.get_unchecked(i) };
                if d <= bd {
                    let id = unsafe { *vals.get_unchecked(i) } as i32;
                    if d < bd || id < bi {
                        let mut pos = k - 1;
                        while pos > 0 {
                            let pd = unsafe { *self.dists.get_unchecked(pos - 1) };
                            let pid = unsafe { *self.ids.get_unchecked(pos - 1) };
                            if d < pd || (d == pd && id < pid) {
                                unsafe {
                                    *self.dists.get_unchecked_mut(pos) = pd;
                                    *self.ids.get_unchecked_mut(pos) = pid;
                                }
                                pos -= 1;
                            } else {
                                break;
                            }
                        }
                        unsafe {
                            *self.dists.get_unchecked_mut(pos) = d;
                            *self.ids.get_unchecked_mut(pos) = id;
                            bd = *self.dists.get_unchecked(k - 1);
                            bi = *self.ids.get_unchecked(k - 1);
                        }
                    }
                }
            }
        } else {
            for i in 0..len {
                let d = unsafe { *dists.get_unchecked(i) };
                if d <= bd {
                    let id = unsafe { *vals.get_unchecked(i) } as i32;
                    if self.len < k {
                        let mut pos = self.len;
                        while pos > 0 {
                            let pd = unsafe { *self.dists.get_unchecked(pos - 1) };
                            let pid = unsafe { *self.ids.get_unchecked(pos - 1) };
                            if d < pd || (d == pd && id < pid) {
                                unsafe {
                                    *self.dists.get_unchecked_mut(pos) = pd;
                                    *self.ids.get_unchecked_mut(pos) = pid;
                                }
                                pos -= 1;
                            } else {
                                break;
                            }
                        }
                        unsafe {
                            *self.dists.get_unchecked_mut(pos) = d;
                            *self.ids.get_unchecked_mut(pos) = id;
                        }
                        self.len += 1;
                        if self.len == k {
                            unsafe {
                                bd = *self.dists.get_unchecked(k - 1);
                                bi = *self.ids.get_unchecked(k - 1);
                            }
                        }
                    } else if d < bd || id < bi {
                        let mut pos = k - 1;
                        while pos > 0 {
                            let pd = unsafe { *self.dists.get_unchecked(pos - 1) };
                            let pid = unsafe { *self.ids.get_unchecked(pos - 1) };
                            if d < pd || (d == pd && id < pid) {
                                unsafe {
                                    *self.dists.get_unchecked_mut(pos) = pd;
                                    *self.ids.get_unchecked_mut(pos) = pid;
                                }
                                pos -= 1;
                            } else {
                                break;
                            }
                        }
                        unsafe {
                            *self.dists.get_unchecked_mut(pos) = d;
                            *self.ids.get_unchecked_mut(pos) = id;
                            bd = *self.dists.get_unchecked(k - 1);
                            bi = *self.ids.get_unchecked(k - 1);
                        }
                    }
                }
            }
        }
        self.bound_dist = bd;
        self.bound_id = bi;
    }
}

struct TopLarge<'a> {
    heap: &'a mut BinaryHeap<(u64, i32)>,
    k: usize,
    bound_dist: u64,
    bound_id: i32,
}

impl<'a> TopK for TopLarge<'a> {
    #[inline(always)]
    fn bound_dist(&self) -> u64 {
        self.bound_dist
    }

    #[inline(always)]
    fn visit_leaf(&mut self, b: &NodeBoxes, vals: &[u32; MAX_ENTRIES], len: usize, qx: i32, qy: i32) {
        let dists = calc_dists(b, qx, qy);
        let mut bd = self.bound_dist;
        let mut bi = self.bound_id;
        for i in 0..len {
            let d = unsafe { *dists.get_unchecked(i) };
            if d <= bd {
                let id = unsafe { *vals.get_unchecked(i) } as i32;
                if self.heap.len() < self.k {
                    self.heap.push((d, id));
                    if self.heap.len() == self.k {
                        let top = *self.heap.peek().unwrap();
                        bd = top.0;
                        bi = top.1;
                    }
                } else if d < bd || id < bi {
                    self.heap.pop();
                    self.heap.push((d, id));
                    let top = *self.heap.peek().unwrap();
                    bd = top.0;
                    bi = top.1;
                }
            }
        }
        self.bound_dist = bd;
        self.bound_id = bi;
    }
}

// ------------------------------------------------------------------ RTree implementation

impl RTree {
    pub fn new() -> Self {
        Self {
            int_boxes: Vec::new(),
            int_vals: Vec::new(),
            int_lens: Vec::new(),
            int_free: Vec::new(),
            leaf_boxes: Vec::new(),
            leaf_vals: Vec::new(),
            leaf_lens: Vec::new(),
            leaf_free: Vec::new(),
            root: 0,
            height: 0,
            len: 0,
            pq: Vec::new(),
            large_heap: BinaryHeap::new(),
        }
    }

    #[inline(always)]
    fn alloc_leaf(&mut self) -> u32 {
        if let Some(idx) = self.leaf_free.pop() {
            unsafe { *self.leaf_lens.get_unchecked_mut(idx as usize) = 0; }
            idx
        } else {
            let idx = self.leaf_boxes.len() as u32;
            self.leaf_boxes.push(NodeBoxes::ZERO);
            self.leaf_vals.push([0; MAX_ENTRIES]);
            self.leaf_lens.push(0);
            idx
        }
    }

    #[inline(always)]
    fn free_leaf(&mut self, idx: u32) {
        self.leaf_free.push(idx);
    }

    #[inline(always)]
    fn alloc_int(&mut self) -> u32 {
        if let Some(idx) = self.int_free.pop() {
            unsafe { *self.int_lens.get_unchecked_mut(idx as usize) = 0; }
            idx
        } else {
            let idx = self.int_boxes.len() as u32;
            self.int_boxes.push(NodeBoxes::ZERO);
            self.int_vals.push([0; MAX_ENTRIES]);
            self.int_lens.push(0);
            idx
        }
    }

    #[inline(always)]
    fn free_int(&mut self, idx: u32) {
        self.int_free.push(idx);
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn node_count(&self) -> usize {
        (self.leaf_boxes.len() - self.leaf_free.len()) + (self.int_boxes.len() - self.int_free.len())
    }

    // -------------------------------------------------------------- insert

    pub fn insert(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, id: i32) {
        let rect = Rect { x0, y0, x1, y1 };
        self.len += 1;
        if self.height == 0 {
            let leaf = self.alloc_leaf();
            let idx = leaf as usize;
            unsafe {
                self.leaf_boxes.get_unchecked_mut(idx).set_rect(0, rect);
                *self.leaf_vals.get_unchecked_mut(idx).get_unchecked_mut(0) = id as u32;
                *self.leaf_lens.get_unchecked_mut(idx) = 1;
            }
            self.root = leaf;
            self.height = 1;
            return;
        }
        self.insert_at_level(rect, id as u32, 0);
    }

    fn insert_at_level(&mut self, rect: Rect, val: u32, target_level: usize) {
        let mut path = [const { MaybeUninit::<(u32, u8)>::uninit() }; MAX_HEIGHT];
        let mut depth = 0usize;
        let mut cur = self.root;
        let mut cur_level = self.height - 1;

        while cur_level > target_level {
            let idx = cur as usize;
            let slot = unsafe {
                choose_subtree(
                    self.int_boxes.get_unchecked(idx),
                    *self.int_lens.get_unchecked(idx) as usize,
                    rect,
                )
            };
            unsafe {
                path.get_unchecked_mut(depth).write((cur, slot as u8));
            }
            depth += 1;
            cur = unsafe { *self.int_vals.get_unchecked(idx).get_unchecked(slot) };
            cur_level -= 1;
        }

        // Insert into `cur` (leaf if target_level == 0, internal if target_level > 0)
        let split_info = if target_level == 0 {
            let idx = cur as usize;
            let len = unsafe { *self.leaf_lens.get_unchecked(idx) } as usize;
            if len < MAX_ENTRIES {
                unsafe {
                    self.leaf_boxes.get_unchecked_mut(idx).set_rect(len, rect);
                    *self.leaf_vals.get_unchecked_mut(idx).get_unchecked_mut(len) = val;
                    *self.leaf_lens.get_unchecked_mut(idx) = (len + 1) as u8;
                }
                None
            } else {
                let new_node = self.alloc_leaf();
                let new_idx = new_node as usize;
                let (l0, mbr0, l1, mbr1) = unsafe {
                    let bp = self.leaf_boxes.as_mut_ptr();
                    let vp = self.leaf_vals.as_mut_ptr();
                    quadratic_split(
                        &mut *bp.add(idx),
                        &mut *vp.add(idx),
                        &mut *bp.add(new_idx),
                        &mut *vp.add(new_idx),
                        rect,
                        val,
                    )
                };
                unsafe {
                    *self.leaf_lens.get_unchecked_mut(idx) = l0;
                    *self.leaf_lens.get_unchecked_mut(new_idx) = l1;
                }
                Some((mbr0, mbr1, new_node))
            }
        } else {
            let idx = cur as usize;
            let len = unsafe { *self.int_lens.get_unchecked(idx) } as usize;
            if len < MAX_ENTRIES {
                unsafe {
                    self.int_boxes.get_unchecked_mut(idx).set_rect(len, rect);
                    *self.int_vals.get_unchecked_mut(idx).get_unchecked_mut(len) = val;
                    *self.int_lens.get_unchecked_mut(idx) = (len + 1) as u8;
                }
                None
            } else {
                let new_node = self.alloc_int();
                let new_idx = new_node as usize;
                let (l0, mbr0, l1, mbr1) = unsafe {
                    let bp = self.int_boxes.as_mut_ptr();
                    let vp = self.int_vals.as_mut_ptr();
                    quadratic_split(
                        &mut *bp.add(idx),
                        &mut *vp.add(idx),
                        &mut *bp.add(new_idx),
                        &mut *vp.add(new_idx),
                        rect,
                        val,
                    )
                };
                unsafe {
                    *self.int_lens.get_unchecked_mut(idx) = l0;
                    *self.int_lens.get_unchecked_mut(new_idx) = l1;
                }
                Some((mbr0, mbr1, new_node))
            }
        };

        // Adjust tree going back up the path
        let mut split = split_info;
        while depth > 0 {
            depth -= 1;
            let (p_node, p_slot) = unsafe { path.get_unchecked(depth).assume_init() };
            let p_idx = p_node as usize;
            let slot = p_slot as usize;

            if let Some((mbr0, mbr1, new_child)) = split {
                unsafe {
                    self.int_boxes.get_unchecked_mut(p_idx).set_rect(slot, mbr0);
                }
                let p_len = unsafe { *self.int_lens.get_unchecked(p_idx) } as usize;
                if p_len < MAX_ENTRIES {
                    unsafe {
                        self.int_boxes.get_unchecked_mut(p_idx).set_rect(p_len, mbr1);
                        *self.int_vals.get_unchecked_mut(p_idx).get_unchecked_mut(p_len) = new_child;
                        *self.int_lens.get_unchecked_mut(p_idx) = (p_len + 1) as u8;
                    }
                    split = None;
                } else {
                    let new_p = self.alloc_int();
                    let new_p_idx = new_p as usize;
                    let (l0, pmbr0, l1, pmbr1) = unsafe {
                        let bp = self.int_boxes.as_mut_ptr();
                        let vp = self.int_vals.as_mut_ptr();
                        quadratic_split(
                            &mut *bp.add(p_idx),
                            &mut *vp.add(p_idx),
                            &mut *bp.add(new_p_idx),
                            &mut *vp.add(new_p_idx),
                            mbr1,
                            new_child,
                        )
                    };
                    unsafe {
                        *self.int_lens.get_unchecked_mut(p_idx) = l0;
                        *self.int_lens.get_unchecked_mut(new_p_idx) = l1;
                    }
                    split = Some((pmbr0, pmbr1, new_p));
                }
            } else {
                // No split below: parent's bounding box for `slot` expands by `rect` (if needed).
                let b = unsafe { self.int_boxes.get_unchecked_mut(p_idx) };
                let bx0 = unsafe { *b.x0.get_unchecked(slot) };
                let bx1 = unsafe { *b.x1.get_unchecked(slot) };
                let by0 = unsafe { *b.y0.get_unchecked(slot) };
                let by1 = unsafe { *b.y1.get_unchecked(slot) };
                if rect.x0 >= bx0 && rect.x1 <= bx1 && rect.y0 >= by0 && rect.y1 <= by1 {
                    return;
                }
                if rect.x0 < bx0 { unsafe { *b.x0.get_unchecked_mut(slot) = rect.x0; } }
                if rect.x1 > bx1 { unsafe { *b.x1.get_unchecked_mut(slot) = rect.x1; } }
                if rect.y0 < by0 { unsafe { *b.y0.get_unchecked_mut(slot) = rect.y0; } }
                if rect.y1 > by1 { unsafe { *b.y1.get_unchecked_mut(slot) = rect.y1; } }
            }
        }

        // If root split, create a new root
        if let Some((mbr0, mbr1, new_child)) = split {
            let new_root = self.alloc_int();
            let nr = new_root as usize;
            unsafe {
                let nb = self.int_boxes.get_unchecked_mut(nr);
                nb.set_rect(0, mbr0);
                nb.set_rect(1, mbr1);
                let nv = self.int_vals.get_unchecked_mut(nr);
                *nv.get_unchecked_mut(0) = self.root;
                *nv.get_unchecked_mut(1) = new_child;
                *self.int_lens.get_unchecked_mut(nr) = 2;
            }
            self.root = new_root;
            self.height += 1;
        }
    }

    // -------------------------------------------------------------- remove

    pub fn remove(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, id: i32) -> bool {
        if self.height == 0 {
            return false;
        }
        let target_rect = Rect { x0, y0, x1, y1 };
        let target_id = id as u32;

        if self.height == 1 {
            let idx = self.root as usize;
            let len = unsafe { *self.leaf_lens.get_unchecked(idx) } as usize;
            let vals = unsafe { self.leaf_vals.get_unchecked(idx) };
            let mask = find_id_mask(vals, len, target_id);
            if mask == 0 {
                return false;
            }
            let slot = mask.trailing_zeros() as usize;
            let b = unsafe { self.leaf_boxes.get_unchecked(idx) };
            if b.get_rect(slot) != target_rect {
                return false;
            }
            let new_len = len - 1;
            if new_len == 0 {
                self.free_leaf(self.root);
                self.height = 0;
                self.len = 0;
                return true;
            }
            unsafe {
                let bm = self.leaf_boxes.get_unchecked_mut(idx);
                bm.copy_slot(slot, new_len);
                let vm = self.leaf_vals.get_unchecked_mut(idx);
                *vm.get_unchecked_mut(slot) = *vm.get_unchecked(new_len);
                *self.leaf_lens.get_unchecked_mut(idx) = new_len as u8;
            }
            self.len -= 1;
            return true;
        }

        let mut path = [const { MaybeUninit::<(u32, u8)>::uninit() }; MAX_HEIGHT];
        let found = self.find_leaf(
            self.root,
            self.height - 1,
            0,
            target_rect,
            target_id,
            &mut path,
        );
        let Some((leaf, leaf_slot)) = found else {
            return false;
        };

        self.len -= 1;

        // Swap-remove from leaf
        let leaf_idx = leaf as usize;
        let new_leaf_len = unsafe { *self.leaf_lens.get_unchecked(leaf_idx) } as usize - 1;
        unsafe {
            let bm = self.leaf_boxes.get_unchecked_mut(leaf_idx);
            bm.copy_slot(leaf_slot, new_leaf_len);
            let vm = self.leaf_vals.get_unchecked_mut(leaf_idx);
            *vm.get_unchecked_mut(leaf_slot) = *vm.get_unchecked(new_leaf_len);
            *self.leaf_lens.get_unchecked_mut(leaf_idx) = new_leaf_len as u8;
        }

        // Fast path: leaf didn't underflow and removed entry didn't touch leaf's MBR edges
        let depth = self.height - 1;
        if new_leaf_len >= MIN_ENTRIES {
            let (p_node, p_slot) = unsafe { path.get_unchecked(depth - 1).assume_init() };
            let old_mbr = unsafe { self.int_boxes.get_unchecked(p_node as usize).get_rect(p_slot as usize) };
            if target_rect.x0 > old_mbr.x0
                && target_rect.x1 < old_mbr.x1
                && target_rect.y0 > old_mbr.y0
                && target_rect.y1 < old_mbr.y1
            {
                return true;
            }
        }

        self.condense_tree(leaf, new_leaf_len, target_rect, &path, depth);
        true
    }

    fn find_leaf(
        &self,
        node: u32,
        level: usize,
        depth: usize,
        r: Rect,
        target_id: u32,
        path: &mut [MaybeUninit<(u32, u8)>; MAX_HEIGHT],
    ) -> Option<(u32, usize)> {
        let idx = node as usize;
        let b = unsafe { self.int_boxes.get_unchecked(idx) };
        let len = unsafe { *self.int_lens.get_unchecked(idx) } as usize;
        let mut mask = contains_mask(b, len, r.x0, r.y0, r.x1, r.y1);
        let vals = unsafe { self.int_vals.get_unchecked(idx) };

        if level == 1 {
            while mask != 0 {
                let slot = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let leaf = unsafe { *vals.get_unchecked(slot) };
                let l_idx = leaf as usize;
                let l_len = unsafe { *self.leaf_lens.get_unchecked(l_idx) } as usize;
                let l_vals = unsafe { self.leaf_vals.get_unchecked(l_idx) };
                // Check leaf_vals (64B, L2-resident) BEFORE touching leaf_boxes (256B, DRAM)
                let id_mask = find_id_mask(l_vals, l_len, target_id);
                if id_mask != 0 {
                    let l_slot = id_mask.trailing_zeros() as usize;
                    let lb = unsafe { self.leaf_boxes.get_unchecked(l_idx) };
                    if lb.get_rect(l_slot) == r {
                        unsafe {
                            path.get_unchecked_mut(depth).write((node, slot as u8));
                        }
                        return Some((leaf, l_slot));
                    }
                }
            }
            return None;
        }

        while mask != 0 {
            let slot = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            unsafe {
                path.get_unchecked_mut(depth).write((node, slot as u8));
            }
            let child = unsafe { *vals.get_unchecked(slot) };
            if let Some(res) = self.find_leaf(child, level - 1, depth + 1, r, target_id, path) {
                return Some(res);
            }
        }
        None
    }

    #[inline(never)]
    fn condense_tree(
        &mut self,
        leaf: u32,
        new_leaf_len: usize,
        removed_rect: Rect,
        path: &[MaybeUninit<(u32, u8)>; MAX_HEIGHT],
        depth: usize,
    ) {
        let mut eliminated = [const { MaybeUninit::<(u32, usize)>::uninit() }; MAX_HEIGHT];
        let mut elim_count = 0usize;

        // First handle the leaf (level 0)
        let mut cur_level = 0usize;
        let mut cur_node = leaf;
        let mut cur_len = new_leaf_len;
        // `child_touched` is the old rectangle of the removed or shrunk child inside `cur_node`,
        // used to test whether `cur_node`'s own MBR could have shrunk.
        let mut child_touched = removed_rect;
        let mut d = depth;

        while d > 0 {
            d -= 1;
            let (p_node, p_slot) = unsafe { path.get_unchecked(d).assume_init() };
            let p_idx = p_node as usize;
            let slot = p_slot as usize;

            if cur_len < MIN_ENTRIES {
                // Eliminate cur_node: remove it from parent p_node
                unsafe {
                    eliminated.get_unchecked_mut(elim_count).write((cur_node, cur_level));
                }
                elim_count += 1;

                let old_child_mbr = unsafe { self.int_boxes.get_unchecked(p_idx).get_rect(slot) };
                let new_p_len = unsafe { *self.int_lens.get_unchecked(p_idx) } as usize - 1;
                unsafe {
                    let pb = self.int_boxes.get_unchecked_mut(p_idx);
                    pb.copy_slot(slot, new_p_len);
                    let pv = self.int_vals.get_unchecked_mut(p_idx);
                    *pv.get_unchecked_mut(slot) = *pv.get_unchecked(new_p_len);
                    *self.int_lens.get_unchecked_mut(p_idx) = new_p_len as u8;
                }

                cur_node = p_node;
                cur_level += 1;
                cur_len = new_p_len;
                child_touched = old_child_mbr;
            } else {
                let old_mbr = unsafe { self.int_boxes.get_unchecked(p_idx).get_rect(slot) };
                // If the modified/removed entry in cur_node didn't touch any edge of old_mbr,
                // cur_node's MBR cannot have changed and we can stop immediately.
                if child_touched.x0 > old_mbr.x0
                    && child_touched.x1 < old_mbr.x1
                    && child_touched.y0 > old_mbr.y0
                    && child_touched.y1 < old_mbr.y1
                {
                    break;
                }
                let new_mbr = if cur_level == 0 {
                    unsafe { compute_mbr(self.leaf_boxes.get_unchecked(cur_node as usize), cur_len) }
                } else {
                    unsafe { compute_mbr(self.int_boxes.get_unchecked(cur_node as usize), cur_len) }
                };
                if new_mbr == old_mbr {
                    break;
                }
                unsafe {
                    self.int_boxes.get_unchecked_mut(p_idx).set_rect(slot, new_mbr);
                }
                cur_node = p_node;
                cur_level += 1;
                cur_len = unsafe { *self.int_lens.get_unchecked(p_idx) } as usize;
                child_touched = old_mbr;
            }
        }

        // Reinsert all entries from eliminated nodes at their original levels (highest level first)
        for idx in (0..elim_count).rev() {
            let (elim_node, elim_level) = unsafe { eliminated.get_unchecked(idx).assume_init() };
            if elim_level == 0 {
                let e_idx = elim_node as usize;
                let cnt = unsafe { *self.leaf_lens.get_unchecked(e_idx) } as usize;
                let mut rects = [Rect::ZERO; MIN_ENTRIES];
                let mut vals = [0u32; MIN_ENTRIES];
                unsafe {
                    let b = self.leaf_boxes.get_unchecked(e_idx);
                    let v = self.leaf_vals.get_unchecked(e_idx);
                    for i in 0..cnt {
                        rects[i] = b.get_rect(i);
                        vals[i] = *v.get_unchecked(i);
                    }
                }
                self.free_leaf(elim_node);
                for i in 0..cnt {
                    self.insert_at_level(rects[i], vals[i], 0);
                }
            } else {
                let e_idx = elim_node as usize;
                let cnt = unsafe { *self.int_lens.get_unchecked(e_idx) } as usize;
                let mut rects = [Rect::ZERO; MIN_ENTRIES];
                let mut vals = [0u32; MIN_ENTRIES];
                unsafe {
                    let b = self.int_boxes.get_unchecked(e_idx);
                    let v = self.int_vals.get_unchecked(e_idx);
                    for i in 0..cnt {
                        rects[i] = b.get_rect(i);
                        vals[i] = *v.get_unchecked(i);
                    }
                }
                self.free_int(elim_node);
                for i in 0..cnt {
                    self.insert_at_level(rects[i], vals[i], elim_level);
                }
            }
        }

        // Step 4: While the root is an internal node with only one child, promote that child
        while self.height > 1 && unsafe { *self.int_lens.get_unchecked(self.root as usize) } == 1 {
            let old_root = self.root;
            self.root = unsafe { *self.int_vals.get_unchecked(old_root as usize).get_unchecked(0) };
            self.free_int(old_root);
            self.height -= 1;
        }
    }

    // -------------------------------------------------------------- search

    pub fn search(&self, x0: i32, y0: i32, x1: i32, y1: i32, out_ids: &mut [i32]) -> usize {
        if self.height == 0 {
            return 0;
        }
        let cap = out_ids.len();
        let mut total = 0usize;

        if self.height == 1 {
            self.search_leaf(self.root as usize, x0, y0, x1, y1, out_ids, cap, &mut total);
            return total;
        }

        let mut stack_node = [const { MaybeUninit::<u32>::uninit() }; 256];
        let mut stack_level = [const { MaybeUninit::<u8>::uninit() }; 256];
        let mut sp = 0usize;
        let mut node = self.root as usize;
        let mut level = self.height - 1;

        loop {
            let b = unsafe { self.int_boxes.get_unchecked(node) };
            let len = unsafe { *self.int_lens.get_unchecked(node) } as usize;
            let mut mask = intersect_mask(b, len, x0, y0, x1, y1);

            if mask != 0 {
                let vals = unsafe { self.int_vals.get_unchecked(node) };

                if level == 1 {
                    // Children are leaves: handle directly without pushing onto stack
                    while mask != 0 {
                        let i = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let leaf = unsafe { *vals.get_unchecked(i) } as usize;
                        // Check if leaf MBR is completely contained in query window
                        if unsafe {
                            *b.x0.get_unchecked(i) >= x0
                                && *b.x1.get_unchecked(i) <= x1
                                && *b.y0.get_unchecked(i) >= y0
                                && *b.y1.get_unchecked(i) <= y1
                        } {
                            self.collect_leaf(leaf, out_ids, cap, &mut total);
                        } else {
                            self.search_leaf(leaf, x0, y0, x1, y1, out_ids, cap, &mut total);
                        }
                    }
                } else {
                    let child_level = level - 1;
                    let child_level_u8 = child_level as u8;
                    let mut next_child: Option<usize> = None;
                    while mask != 0 {
                        let i = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let child = unsafe { *vals.get_unchecked(i) };
                        if unsafe {
                            *b.x0.get_unchecked(i) >= x0
                                && *b.x1.get_unchecked(i) <= x1
                                && *b.y0.get_unchecked(i) >= y0
                                && *b.y1.get_unchecked(i) <= y1
                        } {
                            self.collect_subtree(child as usize, child_level, out_ids, cap, &mut total);
                        } else if let Some(prev) = next_child {
                            unsafe {
                                stack_node.get_unchecked_mut(sp).write(prev as u32);
                                stack_level.get_unchecked_mut(sp).write(child_level_u8);
                            }
                            sp += 1;
                            next_child = Some(child as usize);
                        } else {
                            next_child = Some(child as usize);
                        }
                    }
                    if let Some(nc) = next_child {
                        node = nc;
                        level = child_level;
                        continue;
                    }
                }
            }

            if sp == 0 {
                break;
            }
            sp -= 1;
            node = unsafe { stack_node.get_unchecked(sp).assume_init() } as usize;
            level = unsafe { stack_level.get_unchecked(sp).assume_init() } as usize;
        }

        total
    }

    #[inline(always)]
    fn search_leaf(
        &self,
        leaf: usize,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        out_ids: &mut [i32],
        cap: usize,
        total: &mut usize,
    ) {
        let b = unsafe { self.leaf_boxes.get_unchecked(leaf) };
        let len = unsafe { *self.leaf_lens.get_unchecked(leaf) } as usize;
        let mask = intersect_mask(b, len, x0, y0, x1, y1);
        if mask == 0 {
            return;
        }
        let cnt = mask.count_ones() as usize;
        let cur_total = *total;
        if cur_total + cnt <= cap {
            let vals = unsafe { self.leaf_vals.get_unchecked(leaf) };
            let mut m = mask;
            let mut dst = cur_total;
            while m != 0 {
                let i = m.trailing_zeros() as usize;
                m &= m - 1;
                unsafe {
                    *out_ids.get_unchecked_mut(dst) = *vals.get_unchecked(i) as i32;
                }
                dst += 1;
            }
            *total = dst;
        } else {
            if cur_total < cap {
                let vals = unsafe { self.leaf_vals.get_unchecked(leaf) };
                let mut m = mask;
                let mut dst = cur_total;
                while m != 0 && dst < cap {
                    let i = m.trailing_zeros() as usize;
                    m &= m - 1;
                    unsafe {
                        *out_ids.get_unchecked_mut(dst) = *vals.get_unchecked(i) as i32;
                    }
                    dst += 1;
                }
            }
            *total = cur_total + cnt;
        }
    }

    #[inline(always)]
    fn collect_leaf(&self, leaf: usize, out_ids: &mut [i32], cap: usize, total: &mut usize) {
        let len = unsafe { *self.leaf_lens.get_unchecked(leaf) } as usize;
        let cur_total = *total;
        if cur_total < cap {
            let copy_n = len.min(cap - cur_total);
            let vals = unsafe { self.leaf_vals.get_unchecked(leaf) };
            unsafe {
                std::ptr::copy_nonoverlapping(
                    vals.as_ptr() as *const i32,
                    out_ids.as_mut_ptr().add(cur_total),
                    copy_n,
                );
            }
        }
        *total = cur_total + len;
    }

    /// Collects all entries in a fully-contained subtree without touching int_boxes or leaf_boxes.
    fn collect_subtree(
        &self,
        node: usize,
        level: usize,
        out_ids: &mut [i32],
        cap: usize,
        total: &mut usize,
    ) {
        let len = unsafe { *self.int_lens.get_unchecked(node) } as usize;
        let vals = unsafe { self.int_vals.get_unchecked(node) };
        if level == 1 {
            for i in 0..len {
                let leaf = unsafe { *vals.get_unchecked(i) } as usize;
                self.collect_leaf(leaf, out_ids, cap, total);
            }
        } else {
            for i in 0..len {
                let child = unsafe { *vals.get_unchecked(i) } as usize;
                self.collect_subtree(child, level - 1, out_ids, cap, total);
            }
        }
    }

    // -------------------------------------------------------------- nearest

    pub fn nearest(&mut self, x: i32, y: i32, k: usize, out_ids: &mut [i32]) -> usize {
        if k == 0 || self.height == 0 {
            return 0;
        }

        if k == 1 {
            let mut top = Top1 { best_dist: u64::MAX, best_id: i32::MAX };
            self.nearest_impl(x, y, &mut top);
            out_ids[0] = top.best_id;
            return 1;
        }

        if k <= 16 {
            let mut top = TopSmall {
                dists: [u64::MAX; 16],
                ids: [i32::MAX; 16],
                len: 0,
                k,
                bound_dist: u64::MAX,
                bound_id: i32::MAX,
            };
            self.nearest_impl(x, y, &mut top);
            let count = top.len;
            out_ids[..count].copy_from_slice(&top.ids[..count]);
            return count;
        }

        self.large_heap.clear();
        let mut heap = std::mem::take(&mut self.large_heap);
        let mut top = TopLarge {
            heap: &mut heap,
            k,
            bound_dist: u64::MAX,
            bound_id: i32::MAX,
        };
        self.nearest_impl(x, y, &mut top);
        let count = heap.len();
        for i in (0..count).rev() {
            out_ids[i] = heap.pop().unwrap().1;
        }
        self.large_heap = heap;
        count
    }

    fn nearest_impl<T: TopK>(&mut self, x: i32, y: i32, top: &mut T) {
        if self.height == 1 {
            let idx = self.root as usize;
            unsafe {
                top.visit_leaf(
                    self.leaf_boxes.get_unchecked(idx),
                    self.leaf_vals.get_unchecked(idx),
                    *self.leaf_lens.get_unchecked(idx) as usize,
                    x,
                    y,
                );
            }
            return;
        }

        // Phase 1: Greedy dive straight down to the closest leaf to establish a tight bound_dist
        let mut dive = [const { MaybeUninit::<DiveFrame>::uninit() }; MAX_HEIGHT];
        let mut dive_len = 0usize;
        let mut cur = self.root;
        let mut cur_level = self.height - 1;

        while cur_level > 0 {
            let idx = cur as usize;
            let b = unsafe { self.int_boxes.get_unchecked(idx) };
            let len = unsafe { *self.int_lens.get_unchecked(idx) } as usize;
            let dists = calc_dists(b, x, y);

            let mut best_i = 0usize;
            let mut best_d = dists[0];
            for i in 1..len {
                let d = unsafe { *dists.get_unchecked(i) };
                if d < best_d {
                    best_d = d;
                    best_i = i;
                }
            }

            unsafe {
                dive.get_unchecked_mut(dive_len).write(DiveFrame {
                    dists,
                    node: cur,
                    len: len as u8,
                    best_i: best_i as u8,
                    level: cur_level as u8,
                });
            }
            dive_len += 1;

            cur = unsafe { *self.int_vals.get_unchecked(idx).get_unchecked(best_i) };
            cur_level -= 1;
        }

        // Process the initial leaf
        let leaf_idx = cur as usize;
        unsafe {
            top.visit_leaf(
                self.leaf_boxes.get_unchecked(leaf_idx),
                self.leaf_vals.get_unchecked(leaf_idx),
                *self.leaf_lens.get_unchecked(leaf_idx) as usize,
                x,
                y,
            );
        }

        // Push only the dive-path siblings that survive the tight bound_dist
        self.pq.clear();
        let bound = top.bound_dist();
        for d_idx in 0..dive_len {
            let frame = unsafe { dive.get_unchecked(d_idx).assume_init_ref() };
            let vals = unsafe { self.int_vals.get_unchecked(frame.node as usize) };
            let child_level = (frame.level - 1) as u64;
            let len = frame.len as usize;
            let skip = frame.best_i as usize;
            for i in 0..len {
                if i != skip {
                    let d = unsafe { *frame.dists.get_unchecked(i) };
                    if d <= bound {
                        pq_push(
                            &mut self.pq,
                            PqItem {
                                key: (d << 5) | child_level,
                                node: unsafe { *vals.get_unchecked(i) },
                            },
                        );
                    }
                }
            }
        }

        // Phase 2: Best-First Search with direct-descend on best child
        while let Some(item) = pq_pop(&mut self.pq) {
            let dist = item.key >> 5;
            if dist > top.bound_dist() {
                break;
            }
            let mut cur_node = item.node as usize;
            let mut cur_level = (item.key & 31) as usize;

            loop {
                if cur_level == 0 {
                    unsafe {
                        top.visit_leaf(
                            self.leaf_boxes.get_unchecked(cur_node),
                            self.leaf_vals.get_unchecked(cur_node),
                            *self.leaf_lens.get_unchecked(cur_node) as usize,
                            x,
                            y,
                        );
                    }
                    break;
                }

                let b = unsafe { self.int_boxes.get_unchecked(cur_node) };
                let len = unsafe { *self.int_lens.get_unchecked(cur_node) } as usize;
                let vals = unsafe { self.int_vals.get_unchecked(cur_node) };
                let dists = calc_dists(b, x, y);
                let bound = top.bound_dist();
                let child_level = cur_level - 1;
                let child_level_u64 = child_level as u64;

                let mut best_d = u64::MAX;
                let mut best_i = usize::MAX;
                for i in 0..len {
                    let d = unsafe { *dists.get_unchecked(i) };
                    if d <= bound {
                        if d < best_d {
                            if best_i != usize::MAX {
                                pq_push(
                                    &mut self.pq,
                                    PqItem {
                                        key: (best_d << 5) | child_level_u64,
                                        node: unsafe { *vals.get_unchecked(best_i) },
                                    },
                                );
                            }
                            best_d = d;
                            best_i = i;
                        } else {
                            pq_push(
                                &mut self.pq,
                                PqItem {
                                    key: (d << 5) | child_level_u64,
                                    node: unsafe { *vals.get_unchecked(i) },
                                },
                            );
                        }
                    }
                }

                if best_i == usize::MAX {
                    break;
                }
                let best_key = (best_d << 5) | child_level_u64;
                if self.pq.is_empty() || best_key <= unsafe { self.pq.get_unchecked(0).key } {
                    cur_node = unsafe { *vals.get_unchecked(best_i) } as usize;
                    cur_level = child_level;
                } else {
                    pq_push(
                        &mut self.pq,
                        PqItem {
                            key: best_key,
                            node: unsafe { *vals.get_unchecked(best_i) },
                        },
                    );
                    break;
                }
            }
        }
    }
}
