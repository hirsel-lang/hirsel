// R-tree benchmark driver (Rust). A case-by-case port of the canonical
// driver, lang/cpp/driver.cpp; it must produce identical "checksum" and
// "verify" values for a correct R-tree.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"search_small","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the tree
//   timed   (timed)    a tight loop of tree operations; results are combined
//                      into "checksum" (wrapping arithmetic). The insert
//                      cases run it in several rounds and add the times up;
//                      the work between rounds is untimed
//   verify  (untimed)  query the tree; results are hashed into "verify"
//
// Two correct R-trees may have different shapes (tie-breaking is left to the
// implementation), so nothing that is hashed depends on the shape: search
// results are sets and are hashed independently of their order, nearest()
// results are fully determined, and height() and node_count() are only
// checked against bounds that every legal tree meets.
//
// The timed loops only read precomputed arrays and combine what the tree
// returns; they never compute a workload value from a returned id. Their
// accumulators are 32-bit (lo and hi halves of the checksum), so that every
// value in a hot loop is a small integer in every language.
//
// All u64 and u32 arithmetic that may overflow in the C++ driver (where
// unsigned overflow wraps) uses the explicit wrapping_* methods here. Timed
// loops iterate the precomputed slices with iterators where they can, which
// avoids bounds checks just as the C++ index loops have none. The C++
// `t.search(..., buf.data(), cap)` is `t.search(..., &mut buf[..cap])` here.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod rtree;

use rtree::RTree;
use std::io::Write;
use std::process;
use std::time::Instant;

// ---------------------------------------------------------------- helpers

// splitmix64 finalizer: a bijection on 64-bit integers.
#[inline(always)]
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E3779B97F4A7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
    x ^ (x >> 31)
}

// The j-th pseudo-random number of stream `salt`.
#[inline(always)]
fn rnd(salt: u64, j: u64) -> u64 {
    mix64(mix64(salt).wrapping_add(j))
}

// Order-sensitive hash step (FNV-1a over 64-bit words).
const FOLD_INIT: u64 = 0xCBF29CE484222325;
#[inline(always)]
fn fold(h: &mut u64, x: u64) {
    *h = (*h ^ x).wrapping_mul(0x100000001B3);
}

fn fail(case_name: &str, n: u64, msg: &str) -> ! {
    eprintln!("FAIL {} n={}: {}", case_name, n, msg);
    process::exit(1);
}

// Coordinates are integers in [0, W).
const W: i64 = 1 << 20;
const MAX_ID: i32 = 2147483647;

// The id of the i-th workload entry: a bijection from i < 2^30 onto the even
// numbers in [0, 2^31). Odd ids are left for the edge cases of verify_full.
#[inline(always)]
fn id_of(i: u64) -> i32 {
    ((i.wrapping_mul(0x9E3779B1) & 0x3FFFFFFF) << 1) as i32
}

// 32-bit mix of an id, for the checksums of the timed loops (wrapping u32
// multiplication).
#[inline(always)]
fn idmix(a: u32) -> u32 {
    a.wrapping_mul(0x9E3779B1)
}

// Fold the ids a search returned (the j-th search of a timed loop) into the
// two halves of a checksum, independently of their order.
#[inline(always)]
fn take_set(lo: &mut u32, hi: &mut u32, j: u64, ids: &[i32]) {
    let mut s: u32 = 0;
    let mut x: u32 = 0;
    for &id in ids {
        s = s.wrapping_add(idmix(id as u32));
        x ^= id as u32;
    }
    *lo = lo.wrapping_add(s ^ (j as u32));
    *hi = hi.wrapping_add(x.wrapping_add(ids.len() as u32));
}

// Fold the ids nearest() returned (in order) into the two halves of a
// checksum.
#[inline(always)]
fn take_list(lo: &mut u32, hi: &mut u32, j: u64, ids: &[i32]) {
    for (i, &id) in ids.iter().enumerate() {
        *lo = lo.wrapping_add(idmix((id as u32) ^ (i as u32)));
        *hi = hi.wrapping_add((id as u32) ^ (j as u32));
    }
    *hi = hi.wrapping_add(ids.len() as u32);
}

#[inline(always)]
fn halves(lo: u32, hi: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

#[inline(always)]
fn clamp(v: i64, lo: i64, hi: i64) -> i64 {
    if v < lo { lo } else if v > hi { hi } else { v }
}

// floor(sqrt(v)) for v < 2^62, by bisection (exact in every language).
fn isqrt(v: u64) -> u64 {
    let mut lo: u64 = 0;
    let mut hi: u64 = 1 << 31;
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if mid * mid <= v {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

// The side of a square window that holds about `per` entries' worth of area
// when n entries are spread over the whole domain (clamped to [1, W]).
fn side_for(per: u64, n: u64) -> i64 {
    clamp(isqrt(per.wrapping_mul(1u64 << 40) / n) as i64, 1, W)
}

// --------------------------------------------------------- workload data
//
// Data: rectangles of mixed sizes (20% points, 70% small with sides below
// 128, 9.8% medium with sides below 1024, 0.2% large with sides below 2^14),
// 70% of them around 4096 cluster centres (each with a spread between 2^11
// and 2^15) and 30% spread uniformly, and 1% exact copies of an earlier
// rectangle (under a different id). 64 square holes of side 2^14, on a
// grid of pitch 2^17, are kept empty: a rectangle that would overlap a hole
// is moved to the right of it. The search_miss queries lie inside the holes.

const CLUSTERS: u64 = 4096;
const HOLE_PITCH: i64 = 1 << 17;
const HOLE_SIDE: i64 = 1 << 14;
const HOLE_OFF: i64 = (HOLE_PITCH - HOLE_SIDE) / 2; // start of a hole in its cell

#[derive(Clone)]
struct Rects {
    x0: Vec<i32>,
    y0: Vec<i32>,
    x1: Vec<i32>,
    y1: Vec<i32>,
    id: Vec<i32>,
}

impl Rects {
    fn new(count: u64) -> Rects {
        let c = count as usize;
        Rects { x0: vec![0; c], y0: vec![0; c], x1: vec![0; c], y1: vec![0; c], id: vec![0; c] }
    }
}

// Does [lo, hi] (at most 2^15 long) overlap a hole on one axis? Only the
// last hole starting at or before hi can overlap it.
fn hole_axis(lo: i64, hi: i64) -> bool {
    if hi < HOLE_OFF {
        return false;
    }
    let start = (hi - HOLE_OFF) / HOLE_PITCH * HOLE_PITCH + HOLE_OFF;
    lo <= start + HOLE_SIDE - 1
}

// The rectangle of width w and height h (both below 2^15) centred on
// (cx, cy), clipped to the domain and moved out of the holes.
fn make_rect(cx: i64, cy: i64, w: i64, h: i64, out: &mut [i32; 4]) {
    let mut x0 = clamp(cx - w / 2, 0, W - 1);
    let mut x1 = (x0 + w).min(W - 1);
    let y0 = clamp(cy - h / 2, 0, W - 1);
    let y1 = (y0 + h).min(W - 1);
    if hole_axis(x0, x1) && hole_axis(y0, y1) {
        x0 += HOLE_SIDE + w; // just right of the hole, before the next one
        x1 = (x0 + w).min(W - 1);
    }
    out[0] = x0 as i32;
    out[1] = y0 as i32;
    out[2] = x1 as i32;
    out[3] = y1 as i32;
}

// A point from the data's spatial distribution: 70% near a cluster centre,
// 30% uniform. r is a random number.
fn sample_point(r: u64) -> (i64, i64) {
    let b = mix64(r);
    if r % 10 < 7 {
        let c = rnd(1, (r >> 8) % CLUSTERS); // the cluster's centre and spread
        let spread = 2048u64 << ((c >> 40) % 5);
        let d = mix64(b);
        let px = clamp(
            (c % W as u64) as i64 + (b % spread) as i64 - ((b >> 32) % spread) as i64,
            0,
            W - 1,
        );
        let py = clamp(
            ((c >> 20) % W as u64) as i64 + (d % spread) as i64 - ((d >> 32) % spread) as i64,
            0,
            W - 1,
        );
        (px, py)
    } else {
        ((b % W as u64) as i64, ((b >> 32) % W as u64) as i64)
    }
}

// Entries first .. first + count - 1 of the workload (entry i gets id_of(i)).
// Copies refer to earlier entries of the same call.
fn gen_entries(d: &mut Rects, first: u64, count: u64) {
    for k in 0..count {
        let i = first + k;
        let r = rnd(2, i);
        let a = mix64(r);
        let ku = k as usize;
        d.id[ku] = id_of(i);
        if k > 0 && (r >> 40) % 100 == 0 {
            // an exact copy of an earlier rectangle
            let src = ((r >> 48) % k) as usize;
            d.x0[ku] = d.x0[src];
            d.y0[ku] = d.y0[src];
            d.x1[ku] = d.x1[src];
            d.y1[ku] = d.y1[src];
            continue;
        }
        let kind = r % 1000;
        let (w, h): (i64, i64);
        if kind < 200 {
            // a point
            w = 0;
            h = 0;
        } else if kind < 900 {
            w = (a % 128) as i64;
            h = ((a >> 16) % 128) as i64;
        } else if kind < 998 {
            w = (a % 1024) as i64;
            h = ((a >> 16) % 1024) as i64;
        } else {
            w = (a % 16384) as i64;
            h = ((a >> 16) % 16384) as i64;
        }
        let (cx, cy) = sample_point(mix64(a));
        let mut out = [0i32; 4];
        make_rect(cx, cy, w, h, &mut out);
        d.x0[ku] = out[0];
        d.y0[ku] = out[1];
        d.x1[ku] = out[2];
        d.y1[ku] = out[3];
    }
}

fn insert_all(t: &mut RTree, d: &Rects, count: u64) {
    for i in 0..count as usize {
        t.insert(d.x0[i], d.y0[i], d.x1[i], d.y1[i], d.id[i]);
    }
}

// A query window of about side s (each side between s/2 and 3s/2) around a
// point of the data distribution.
fn make_window(r: u64, s: i64, out: &mut [i32]) {
    let (px, py) = sample_point(r);
    let a = mix64(r ^ 0x5555555555555555);
    let w = s / 2 + (a % (s + 1) as u64) as i64;
    let h = s / 2 + ((a >> 32) % (s + 1) as u64) as i64;
    let x0 = clamp(px - w / 2, 0, W - 1);
    let y0 = clamp(py - h / 2, 0, W - 1);
    out[0] = x0 as i32;
    out[1] = y0 as i32;
    out[2] = (x0 + w).min(W - 1) as i32;
    out[3] = (y0 + h).min(W - 1) as i32;
}

// A query window inside one of the 64 holes (so it matches nothing), with
// sides between 1 and 2^13.
fn make_miss(r: u64, out: &mut [i32]) {
    let a = mix64(r);
    let hx = (r % 8) as i64 * HOLE_PITCH + HOLE_OFF;
    let hy = ((r >> 3) % 8) as i64 * HOLE_PITCH + HOLE_OFF;
    let w = 1 + (a % (HOLE_SIDE / 2) as u64) as i64;
    let h = 1 + ((a >> 16) % (HOLE_SIDE / 2) as u64) as i64;
    let x0 = hx + ((a >> 32) % (HOLE_SIDE - w) as u64) as i64;
    let y0 = hy + ((a >> 48) % (HOLE_SIDE - h) as u64) as i64;
    out[0] = x0 as i32;
    out[1] = y0 as i32;
    out[2] = (x0 + w - 1) as i32;
    out[3] = (y0 + h - 1) as i32;
}

// A point query (as a degenerate window) at a random point inside a random
// one of the first n entries of d, so that it matches at least that entry
// while it is in the tree.
fn stab_point(r: u64, d: &Rects, n: u64, out: &mut [i32]) {
    let e = (r % n) as usize;
    let a = mix64(r);
    let px = d.x0[e] + (a % (d.x1[e] - d.x0[e] + 1) as u64) as i32;
    let py = d.y0[e] + ((a >> 32) % (d.y1[e] - d.y0[e] + 1) as u64) as i32;
    out[0] = px;
    out[2] = px;
    out[1] = py;
    out[3] = py;
}

// Z-order (Morton) code of a point: the bits of x and y interleaved.
fn morton(x: u64, y: u64) -> u64 {
    let mut z: u64 = 0;
    for b in 0..20 {
        z |= ((x >> b) & 1) << (2 * b);
        z |= ((y >> b) & 1) << (2 * b + 1);
    }
    z
}

// ------------------------------------------------------------ verification

// The legal range of height() and node_count() for a tree of `len` entries
// with at most 16 and (except the root) at least 6 entries per node, and an
// internal root with at least 2 children.
fn check_shape(case_name: &str, n: u64, t: &RTree) {
    let len = t.len() as u64;
    let ht = t.height() as u64;
    let nc = t.node_count() as u64;
    if len == 0 {
        if ht != 0 {
            fail(case_name, n, &format!("height() of an empty tree is {}, not 0", ht));
        }
        if nc != 0 {
            fail(case_name, n, &format!("node_count() of an empty tree is {}, not 0", nc));
        }
        return;
    }
    // Fewest levels: a node holds at most 16 entries, so h levels hold at
    // most 16^h. Most levels: 2 * 6^(h-1) entries are needed for h >= 2.
    let mut hmin: u64 = 1;
    let mut cap: u64 = 16;
    while cap < len {
        cap = cap.wrapping_mul(16);
        hmin += 1;
    }
    let mut hmax: u64 = 1;
    let mut need: u64 = 12;
    while need <= len {
        need = need.wrapping_mul(6);
        hmax += 1;
    }
    if ht < hmin || ht > hmax {
        fail(
            case_name,
            n,
            &format!(
                "height() = {} is impossible for {} entries (it must be between {} and {})",
                ht, len, hmin, hmax
            ),
        );
    }
    // Fewest nodes: every level has at least ceil(below / 16) nodes. Most
    // nodes: every level below the root has at most floor(below / 6), plus
    // the root.
    let mut nlo: u64 = 0;
    let mut c = len;
    loop {
        c = (c + 15) / 16;
        nlo += c;
        if c <= 1 {
            break;
        }
    }
    let mut nhi: u64 = 1;
    c = len / 6;
    while c > 0 {
        nhi += c;
        c /= 6;
    }
    if nc < nlo || nc > nhi {
        fail(
            case_name,
            n,
            &format!(
                "node_count() = {} is impossible for {} entries (it must be between {} and {})",
                nc, len, nlo, nhi
            ),
        );
    }
}

// Hash a set of ids independently of their order.
fn fold_set(h: &mut u64, ids: &[i32]) {
    let mut s: u64 = 0;
    let mut x: u64 = 0;
    for &id in ids {
        let e = mix64(id as u32 as u64);
        s = s.wrapping_add(e);
        x ^= e;
    }
    fold(h, ids.len() as u64);
    fold(h, s);
    fold(h, x);
}

// Run one search through a buffer large enough for any answer, check that
// the answer fits, and hash it.
fn search_fold(
    case_name: &str,
    n: u64,
    t: &RTree,
    h: &mut u64,
    buf: &mut [i32],
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> u64 {
    let got = t.search(x0 as i32, y0 as i32, x1 as i32, y1 as i32, buf) as u64;
    if got > t.len() as u64 {
        fail(case_name, n, "search() reports more matches than len()");
    }
    fold_set(h, &buf[..got as usize]);
    got
}

// Rectangles inserted (and removed again) by verify_full, with odd ids.
const EDGE: [[i32; 5]; 6] = [
    [0, 0, 0, 0, 1],                               // the smallest point
    [1048575, 1048575, 1048575, 1048575, MAX_ID],  // the largest point, the largest id
    [0, 0, 1048575, 1048575, 3],                   // the whole domain
    [5, 100, 5, 900000, 5],                        // a vertical line
    [777777, 333333, 777800, 333400, 7],           // the same rectangle ...
    [777777, 333333, 777800, 333400, 9],           // ... twice
];

fn b2u(b: bool) -> u64 {
    if b { 1 } else { 0 }
}

// Hash the observable state of the tree: its length, the set of all ids, the
// answers to window, point and nearest queries, then the effect of inserting
// and removing some special entries. Checks height() and node_count()
// against the bounds every legal tree meets, and that search() respects its
// cap. The tree is left with the entries it had.
fn verify_full(case_name: &str, n: u64, t: &mut RTree) -> u64 {
    let mut h = FOLD_INIT;
    let len = t.len() as u64;
    fold(&mut h, len);
    check_shape(case_name, n, t);
    let mut buf = vec![0i32; (len + 16) as usize];

    // Every entry, through a search of the whole domain.
    let mut got = search_fold(case_name, n, t, &mut h, &mut buf, 0, 0, W - 1, W - 1);
    if got != len {
        fail(
            case_name,
            n,
            &format!("a search of the whole domain finds {} entries, but len() = {}", got, len),
        );
    }
    let mut all: Vec<i32> = buf[..len as usize].to_vec();
    all.sort();
    for i in 1..len as usize {
        if all[i] == all[i - 1] {
            fail(case_name, n, "a search reports the same id twice");
        }
    }

    // The cap: nothing is written with cap 0, and with cap 3 three distinct
    // ids of the answer are written. Either way the total is returned.
    buf[0] = -1;
    got = t.search(0, 0, (W - 1) as i32, (W - 1) as i32, &mut buf[..0]) as u64;
    if got != len || buf[0] != -1 {
        fail(case_name, n, "search() with cap 0 must write nothing and return the total");
    }
    if len >= 3 {
        got = t.search(0, 0, (W - 1) as i32, (W - 1) as i32, &mut buf[..3]) as u64;
        if got != len {
            fail(case_name, n, "search() with a small cap must still return the total");
        }
        for i in 0..3 {
            if all.binary_search(&buf[i]).is_err() || (i > 0 && buf[i] == buf[0]) || (i > 1 && buf[i] == buf[1]) {
                fail(case_name, n, "search() with a small cap must write distinct ids of the answer");
            }
        }
    }

    // A grid of 8 x 8 tiles.
    for ty in 0..8i64 {
        for tx in 0..8i64 {
            let s = W / 8;
            search_fold(case_name, n, t, &mut h, &mut buf, tx * s, ty * s, tx * s + s - 1, ty * s + s - 1);
        }
    }
    // Windows of three sizes, points, and windows in the holes.
    let sides: [i64; 3] = [side_for(2, n), side_for(100, n), side_for(1000, n)];
    for j in 0..48u64 {
        let mut q = [0i32; 4];
        make_window(rnd(20, j), sides[(j % 3) as usize], &mut q);
        search_fold(case_name, n, t, &mut h, &mut buf, q[0] as i64, q[1] as i64, q[2] as i64, q[3] as i64);
    }
    for j in 0..32u64 {
        let (px, py) = sample_point(rnd(21, j));
        search_fold(case_name, n, t, &mut h, &mut buf, px, py, px, py);
    }
    for j in 0..8u64 {
        let mut q = [0i32; 4];
        make_miss(rnd(22, j), &mut q);
        search_fold(case_name, n, t, &mut h, &mut buf, q[0] as i64, q[1] as i64, q[2] as i64, q[3] as i64);
    }

    // Nearest neighbours: k = 1, 8 and more than len, and k = 0.
    let mut near = [0i32; 32];
    for j in 0..24u64 {
        let (px, py) = sample_point(rnd(23, j));
        let k: u64 = if j % 3 == 0 {
            1
        } else if j % 3 == 1 {
            8
        } else {
            17
        };
        let c = t.nearest(px as i32, py as i32, k as usize, &mut near) as u64;
        if c != k.min(len) {
            fail(case_name, n, "nearest() must return min(k, len()) ids");
        }
        fold(&mut h, c);
        for i in 0..c as usize {
            fold(&mut h, near[i] as u32 as u64);
        }
    }
    if t.nearest(0, 0, 0, &mut near) != 0 {
        fail(case_name, n, "nearest() with k = 0 must return 0");
    }

    // Special entries: extreme coordinates and ids, the whole domain, a
    // line, and one rectangle twice.
    for e in EDGE.iter() {
        t.insert(e[0], e[1], e[2], e[3], e[4]);
    }
    fold(&mut h, t.len() as u64);
    check_shape(case_name, n, t);
    let mut big = vec![0i32; (len + 32) as usize];
    search_fold(case_name, n, t, &mut h, &mut big, 0, 0, 0, 0);
    search_fold(case_name, n, t, &mut h, &mut big, W - 1, W - 1, W - 1, W - 1);
    search_fold(case_name, n, t, &mut h, &mut big, 777777, 333333, 777800, 333400);
    search_fold(case_name, n, t, &mut h, &mut big, 5, 900000, 5, 900000);
    search_fold(case_name, n, t, &mut h, &mut big, 0, 950000, 4, 1000000); // just misses the line ...
    search_fold(case_name, n, t, &mut h, &mut big, 6, 0, 6, 99); // ... and so does this
    let mut c = t.nearest((W - 1) as i32, (W - 1) as i32, 3, &mut near) as u64;
    fold(&mut h, c);
    for i in 0..c as usize {
        fold(&mut h, near[i] as u32 as u64);
    }
    c = t.nearest(777790, 333350, 2, &mut near) as u64;
    fold(&mut h, c);
    for i in 0..c as usize {
        fold(&mut h, near[i] as u32 as u64);
    }

    // Removal: only an entry with exactly that rectangle and id goes.
    let r = t.remove(0, 0, 0, 0, 3); // wrong id
    fold(&mut h, b2u(r));
    let r = t.remove(0, 0, 0, 1, 1); // wrong rectangle
    fold(&mut h, b2u(r));
    let r = t.remove(0, 0, 0, 0, 1);
    fold(&mut h, b2u(r));
    let r = t.remove(0, 0, 0, 0, 1); // already gone
    fold(&mut h, b2u(r));
    let r = t.remove(777777, 333333, 777800, 333400, 7);
    fold(&mut h, b2u(r));
    search_fold(case_name, n, t, &mut h, &mut big, 777777, 333333, 777800, 333400);
    for e in 1..6 {
        if e == 4 {
            continue;
        }
        let r = t.remove(EDGE[e][0], EDGE[e][1], EDGE[e][2], EDGE[e][3], EDGE[e][4]);
        fold(&mut h, b2u(r));
    }
    fold(&mut h, t.len() as u64);
    check_shape(case_name, n, t);
    if t.len() as u64 != len {
        fail(case_name, n, "len() is wrong after inserting and removing entries");
    }
    got = search_fold(case_name, n, t, &mut h, &mut buf, 0, 0, W - 1, W - 1);
    if got != len {
        fail(case_name, n, "a search of the whole domain disagrees with len()");
    }
    if len == 0 {
        let r = t.remove(0, 0, 0, 0, 1); // remove from an empty tree
        fold(&mut h, b2u(r));
        let c = t.nearest(5, 5, 4, &mut near) as u64;
        fold(&mut h, c);
    }
    h
}

struct Result {
    ops: u64,
    ns: u64,
    checksum: u64,
    verify: u64,
}

// Wall-clock nanoseconds since `t0`.
#[inline(always)]
fn elapsed_ns(t0: Instant) -> u64 {
    t0.elapsed().as_nanos() as u64
}

// ------------------------------------------------------------------ cases
//
// In every case the tree is a local that is dropped when the function
// returns (in insert, when its round ends), i.e. after the timer has been
// read and after verification.

// insert_random: 3 rounds that each insert the n entries, in the order they
//                were generated (spatially random), into an empty tree.
// insert_sorted: 4 rounds of the same with the entries in Z-order of their
//                centres, as data from a spatially sorted source arrives.
// Each round builds a new tree; the previous one is destroyed untimed. Below
// 1,000,000 entries there are fewer rounds (at least 1), to keep the test
// suite fast.
fn case_insert(name: &str, n: u64, sorted: bool) -> Result {
    let rounds: u64 = if sorted { (n / 250000).clamp(1, 4) } else { (n / 330000).clamp(1, 3) };
    let mut d = Rects::new(n);
    gen_entries(&mut d, 0, n);
    if sorted {
        let mut key = vec![0u64; n as usize];
        for i in 0..n as usize {
            let cx = (d.x0[i] as u64 + d.x1[i] as u64) / 2;
            let cy = (d.y0[i] as u64 + d.y1[i] as u64) / 2;
            key[i] = (morton(cx, cy) << 24) | i as u64; // distinct keys: n < 2^24
        }
        key.sort_unstable();
        let mut s = Rects::new(n);
        for j in 0..n as usize {
            let i = (key[j] & 0xFFFFFF) as usize;
            s.x0[j] = d.x0[i];
            s.y0[j] = d.y0[i];
            s.x1[j] = d.x1[i];
            s.y1[j] = d.y1[i];
            s.id[j] = d.id[i];
        }
        d = s;
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut t = RTree::new();
        let t0 = Instant::now();
        for ((((&x0, &y0), &x1), &y1), &id) in d.x0.iter().zip(&d.y0).zip(&d.x1).zip(&d.y1).zip(&d.id) {
            t.insert(x0, y0, x1, y1, id);
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(t.len() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut t);
            fold(&mut h, v);
        }
        drop(t); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// All on a tree of the n entries:
// search_small: n windows around points of the data distribution, sized to
//               match about 10 entries each.
// search_large: n / 16 windows sized to match about 1000 entries each.
// search_miss:  2n windows inside the empty holes, which match nothing but
//               overlap the bounding rectangles of nearby nodes.
// point:        n points, each inside a random entry (stabbing queries).
const Q_SMALL: u8 = 0;
const Q_LARGE: u8 = 1;
const Q_MISS: u8 = 2;
const Q_POINT: u8 = 3;

fn case_search(name: &str, n: u64, kind: u8) -> Result {
    let count = if kind == Q_LARGE {
        (n / 16).max(1)
    } else if kind == Q_MISS {
        2 * n
    } else {
        n
    };
    let mut d = Rects::new(n);
    gen_entries(&mut d, 0, n);
    let mut t = RTree::new();
    insert_all(&mut t, &d, n);
    let mut q = vec![0i32; (4 * count) as usize];
    let s = if kind == Q_LARGE { side_for(1000, n) } else { side_for(2, n) };
    for j in 0..count {
        let r = rnd(10 + kind as u64, j);
        let x = &mut q[(4 * j) as usize..(4 * j + 4) as usize];
        if kind == Q_MISS {
            make_miss(r, x);
        } else if kind == Q_POINT {
            stab_point(r, &d, n, x);
        } else {
            make_window(r, s, x);
        }
    }
    let cap = n + 16;
    let mut out = vec![0i32; cap as usize];
    let mut lo: u32 = 0;
    let mut hi: u32 = 0;
    let t0 = Instant::now();
    for (j, x) in q.chunks_exact(4).enumerate() {
        let got = t.search(x[0], x[1], x[2], x[3], &mut out) as u64;
        if got > cap {
            fail(name, n, "search() reports more matches than the tree holds");
        }
        take_set(&mut lo, &mut hi, j as u64, &out[..got as usize]);
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: halves(lo, hi), verify: verify_full(name, n, &mut t) }
}

// nearest: n / 4 queries for the 8 entries nearest to a point of the data
// distribution, on a tree of the n entries.
fn case_nearest(name: &str, n: u64) -> Result {
    const K: usize = 8;
    let count = (n / 4).max(1);
    let mut d = Rects::new(n);
    gen_entries(&mut d, 0, n);
    let mut t = RTree::new();
    insert_all(&mut t, &d, n);
    let mut px = vec![0i32; count as usize];
    let mut py = vec![0i32; count as usize];
    for j in 0..count as usize {
        let (x, y) = sample_point(rnd(14, j as u64));
        px[j] = x as i32;
        py[j] = y as i32;
    }
    let mut out = [0i32; 8];
    let mut lo: u32 = 0;
    let mut hi: u32 = 0;
    let t0 = Instant::now();
    for (j, (&x, &y)) in px.iter().zip(&py).enumerate() {
        let c = t.nearest(x, y, K, &mut out);
        take_list(&mut lo, &mut hi, j as u64, &out[..c]);
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: halves(lo, hi), verify: verify_full(name, n, &mut t) }
}

// remove: remove all n entries of a tree in random order, which empties it.
// The emptied tree is verified, refilled with a few entries and verified
// again.
fn case_remove(name: &str, n: u64) -> Result {
    let mut d = Rects::new(n);
    gen_entries(&mut d, 0, n);
    let mut order: Vec<u64> = (0..n).collect();
    let mut j = n - 1;
    while j > 0 {
        // a random permutation (Fisher-Yates)
        order.swap(j as usize, (rnd(15, j) % (j + 1)) as usize);
        j -= 1;
    }
    let mut r = Rects::new(n);
    for j in 0..n as usize {
        let i = order[j] as usize;
        r.x0[j] = d.x0[i];
        r.y0[j] = d.y0[i];
        r.x1[j] = d.x1[i];
        r.y1[j] = d.y1[i];
        r.id[j] = d.id[i];
    }
    let mut t = RTree::new();
    insert_all(&mut t, &d, n);
    let mut lo: u32 = 0;
    let mut hi: u32 = 0;
    let t0 = Instant::now();
    for (j, ((((&x0, &y0), &x1), &y1), &id)) in
        r.x0.iter().zip(&r.y0).zip(&r.x1).zip(&r.y1).zip(&r.id).enumerate()
    {
        let ok = t.remove(x0, y0, x1, y1, id);
        lo = lo.wrapping_add(if ok { j as u32 } else { 1 });
        hi = hi.wrapping_add(if ok { 1 } else { 0 });
    }
    let ns = elapsed_ns(t0);
    let mut h = FOLD_INIT;
    let v = verify_full(name, n, &mut t);
    fold(&mut h, v);
    let again = n.min(100); // an emptied tree must be usable again
    insert_all(&mut t, &d, again);
    let v = verify_full(name, n, &mut t);
    fold(&mut h, v);
    Result { ops: n, ns, checksum: halves(lo, hi), verify: h }
}

// move: n steps of a moving-objects simulation on a tree of n entries: each
// step removes a random entry and inserts it again (same id and size) up to
// 1024 units away from where it was.
fn case_move(name: &str, n: u64) -> Result {
    let count = n;
    let mut d = Rects::new(n);
    gen_entries(&mut d, 0, n);
    let mut t = RTree::new();
    insert_all(&mut t, &d, n);
    let mut cur = d.clone();
    let mut from = Rects::new(count);
    let mut to = Rects::new(count);
    for j in 0..count as usize {
        let r = rnd(16, j as u64);
        let e = (r % n) as usize;
        let w = (cur.x1[e] - cur.x0[e]) as i64;
        let h = (cur.y1[e] - cur.y0[e]) as i64;
        let cx = (cur.x0[e] as i64 + cur.x1[e] as i64) / 2 + ((r >> 32) % 2049) as i64 - 1024;
        let cy = (cur.y0[e] as i64 + cur.y1[e] as i64) / 2 + ((r >> 44) % 2049) as i64 - 1024;
        from.x0[j] = cur.x0[e];
        from.y0[j] = cur.y0[e];
        from.x1[j] = cur.x1[e];
        from.y1[j] = cur.y1[e];
        from.id[j] = cur.id[e];
        let mut out = [0i32; 4];
        make_rect(cx, cy, w, h, &mut out);
        cur.x0[e] = out[0];
        to.x0[j] = out[0];
        cur.y0[e] = out[1];
        to.y0[j] = out[1];
        cur.x1[e] = out[2];
        to.x1[j] = out[2];
        cur.y1[e] = out[3];
        to.y1[j] = out[3];
        to.id[j] = cur.id[e];
    }
    let mut lo: u32 = 0;
    let mut hi: u32 = 0;
    let t0 = Instant::now();
    for j in 0..count as usize {
        let ok = t.remove(from.x0[j], from.y0[j], from.x1[j], from.y1[j], from.id[j]);
        t.insert(to.x0[j], to.y0[j], to.x1[j], to.y1[j], to.id[j]);
        lo = lo.wrapping_add(if ok { j as u32 } else { 1 });
        hi = hi.wrapping_add(if ok { 1 } else { 0 });
    }
    let ns = elapsed_ns(t0);
    Result { ops: 2 * count, ns, checksum: halves(lo, hi), verify: verify_full(name, n, &mut t) }
}

const OP_SEARCH: u8 = 0;
const OP_POINT: u8 = 1;
const OP_NEAR1: u8 = 2;
const OP_NEAR8: u8 = 3;
const OP_INSERT: u8 = 4;
const OP_REMOVE: u8 = 5;

// mixed: a read-heavy stream of 2n operations on a small tree that stays in
// the CPU caches (m = n / 16 entries, the same density of queries): 40%
// small-window searches, 20% point queries, 15% nearest with k = 1, 5%
// nearest with k = 8, 10% inserts of new entries and 10% removals of random
// entries. The driver keeps the indexes of the live entries in an array to
// choose what to remove.
fn case_mixed(name: &str, n: u64) -> Result {
    let m = (n / 16).max(1);
    let count = 2 * n;
    let mut d = Rects::new(m + count); // entries m .. m + count - 1 are inserted by the stream
    gen_entries(&mut d, 0, m + count);
    let mut op = vec![0u8; count as usize];
    let mut q = vec![0i32; (5 * count) as usize];
    let mut live = vec![0u64; (m + count) as usize];
    for i in 0..m as usize {
        live[i] = i as u64;
    }
    let mut nlive = m;
    let mut added = m;
    let s = side_for(2, m);
    for j in 0..count as usize {
        let r = rnd(17, j as u64);
        let p = r % 100;
        let x = &mut q[5 * j..5 * j + 5];
        if p < 40 {
            op[j] = OP_SEARCH;
            make_window(r >> 8, s, x);
        } else if p < 60 {
            op[j] = OP_POINT;
            stab_point(r >> 8, &d, m, x);
        } else if p < 80 {
            let (px, py) = sample_point(r >> 8);
            op[j] = if p < 75 { OP_NEAR1 } else { OP_NEAR8 };
            x[0] = px as i32;
            x[2] = px as i32;
            x[1] = py as i32;
            x[3] = py as i32;
        } else if p < 90 || nlive == 0 {
            op[j] = OP_INSERT;
            let e = added as usize;
            added += 1;
            x[0] = d.x0[e];
            x[1] = d.y0[e];
            x[2] = d.x1[e];
            x[3] = d.y1[e];
            x[4] = d.id[e];
            live[nlive as usize] = e as u64;
            nlive += 1;
        } else {
            op[j] = OP_REMOVE;
            let at = ((r >> 8) % nlive) as usize;
            let e = live[at] as usize;
            x[0] = d.x0[e];
            x[1] = d.y0[e];
            x[2] = d.x1[e];
            x[3] = d.y1[e];
            x[4] = d.id[e];
            nlive -= 1;
            live[at] = live[nlive as usize];
        }
    }
    let mut t = RTree::new();
    insert_all(&mut t, &d, m);
    let cap = m + count + 16;
    let mut out = vec![0i32; cap as usize];
    let mut lo: u32 = 0;
    let mut hi: u32 = 0;
    let t0 = Instant::now();
    for (j, (&o, x)) in op.iter().zip(q.chunks_exact(5)).enumerate() {
        match o {
            OP_SEARCH | OP_POINT => {
                let got = t.search(x[0], x[1], x[2], x[3], &mut out) as u64;
                if got > cap {
                    fail(name, n, "search() reports more matches than the tree holds");
                }
                take_set(&mut lo, &mut hi, j as u64, &out[..got as usize]);
            }
            OP_NEAR1 | OP_NEAR8 => {
                let c = t.nearest(x[0], x[1], if o == OP_NEAR1 { 1 } else { 8 }, &mut out);
                take_list(&mut lo, &mut hi, j as u64, &out[..c]);
            }
            OP_INSERT => t.insert(x[0], x[1], x[2], x[3], x[4]),
            _ => {
                let ok = t.remove(x[0], x[1], x[2], x[3], x[4]);
                lo = lo.wrapping_add(if ok { j as u32 } else { 1 });
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: halves(lo, hi), verify: verify_full(name, n, &mut t) }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "insert_random",
    "insert_sorted",
    "search_small",
    "search_large",
    "search_miss",
    "point",
    "nearest",
    "remove",
    "move",
    "mixed",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "insert_random" => case_insert(name, n, false),
        "insert_sorted" => case_insert(name, n, true),
        "search_small" => case_search(name, n, Q_SMALL),
        "search_large" => case_search(name, n, Q_LARGE),
        "search_miss" => case_search(name, n, Q_MISS),
        "point" => case_search(name, n, Q_POINT),
        "nearest" => case_nearest(name, n),
        "remove" => case_remove(name, n),
        "move" => case_move(name, n),
        "mixed" => case_mixed(name, n),
        _ => {
            eprintln!("unknown case: {}", name);
            process::exit(2);
        }
    }
}

// Like C's strtoull(s, NULL, 10): parse leading decimal digits, 0 if none.
fn parse_u64(s: &str) -> u64 {
    let s = s.trim_start();
    let s = s.strip_prefix('+').unwrap_or(s);
    let mut v: u64 = 0;
    for ch in s.bytes() {
        if !ch.is_ascii_digit() {
            break;
        }
        v = v.saturating_mul(10).saturating_add((ch - b'0') as u64);
    }
    v
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 5 {
        eprintln!("usage: {} <case|all> <n> <reps> <warmup>", args.first().map_or("driver", |s| s));
        process::exit(2);
    }
    let which = args[1].as_str();
    let n = parse_u64(&args[2]);
    let reps = parse_u64(&args[3]);
    let warmup = parse_u64(&args[4]);
    if n < 1 {
        eprintln!("n must be at least 1");
        process::exit(2);
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for name in CASES {
        if which != "all" && which != name {
            continue;
        }
        for rep in 0..warmup + reps {
            let r = run_case(name, n);
            writeln!(
                out,
                "{{\"case\":\"{}\",\"n\":{},\"rep\":{},\"warmup\":{},\"ops\":{},\"ns\":{},\"checksum\":\"{}\",\"verify\":\"{}\"}}",
                name,
                n,
                rep,
                if rep < warmup { "true" } else { "false" },
                r.ops,
                r.ns,
                r.checksum,
                r.verify
            )
            .unwrap();
            out.flush().unwrap();
        }
    }
}
