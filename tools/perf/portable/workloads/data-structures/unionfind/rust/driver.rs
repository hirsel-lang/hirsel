// Union-find benchmark driver (Rust). A case-by-case port of the canonical
// driver, lang/cpp/driver.cpp; it must produce identical "checksum" and
// "verify" values for a correct union-find.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"random_unions","n":1000,"rep":0,"warmup":true,"ops":2000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the forest
//   timed   (timed)    a tight loop of union-find operations; results are
//                      summed into "checksum". Most cases run it in several
//                      rounds, each on a new structure, and add the times up;
//                      the work between rounds is untimed
//   verify  (untimed)  inspect the forest; results are hashed into "verify"
//
// Which element represents a set is up to the implementation, so a
// representative never enters a checksum or a hash. Checksums are built from
// what union() and connected() answer and from set sizes; the partition
// itself is hashed through the smallest element of every element's set.
//
// All u64 arithmetic that may overflow in the C++ driver (where unsigned
// overflow wraps) uses the explicit wrapping_* methods here. Timed loops
// iterate the precomputed slices with iterators where they can, which avoids
// bounds checks just as the C++ index loops have none.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod unionfind;

use std::io::Write;
use std::process;
use std::time::Instant;
use unionfind::UnionFind;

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

// The j-th random pair of elements below m (m >= 1) of stream `salt`, both
// taken from one random number: the low 32 bits give a, the high 32 bits b.
#[inline(always)]
fn pair_at(salt: u64, j: u64, m: u64) -> (u32, u32) {
    let r = rnd(salt, j);
    (((r & 0xFFFFFFFF) % m) as u32, ((r >> 32) % m) as u32)
}

// Order-sensitive hash step (FNV-1a over 64-bit words).
const FOLD_INIT: u64 = 0xCBF29CE484222325;
#[inline(always)]
fn fold(h: &mut u64, x: u64) {
    *h = (*h ^ x).wrapping_mul(0x100000001B3);
}

// What a true answer at step j adds to a checksum: a small weight that
// depends on the step, so the sum records which steps answered true.
#[inline(always)]
fn tag(j: u64) -> u64 {
    (j & 1023) + 1
}

#[inline(always)]
fn b2u(b: bool) -> u64 {
    if b { 1 } else { 0 }
}

fn fail(case_name: &str, n: u64, msg: &str) -> ! {
    eprintln!("FAIL {} n={}: {}", case_name, n, msg);
    process::exit(1);
}

// floor(log2(x)) for x >= 1.
fn floor_log2(mut x: u64) -> u32 {
    let mut r = 0;
    while x > 1 {
        x >>= 1;
        r += 1;
    }
    r
}

// A random permutation of 0 .. m-1 (Fisher-Yates over stream `salt`).
fn permutation(p: &mut [u32], m: u64, salt: u64) {
    for i in 0..m {
        p[i as usize] = i as u32;
    }
    let mut i = m;
    while i > 1 {
        p.swap((i - 1) as usize, (rnd(salt, i - 1) % i) as usize);
        i -= 1;
    }
}

// Follow parent() from x up to the root of its tree, which is returned; its
// distance from x is stored in `depth`. Fails if parent() leaves the
// elements, or if the root is more than `cap` steps away (which also stops a
// cycle).
fn walk_root(case_name: &str, n: u64, uf: &UnionFind, x: u32, cap: u32, depth: &mut u32) -> u32 {
    let m = uf.len();
    let mut y = x;
    let mut d: u32 = 0;
    loop {
        let p = uf.parent(y);
        if p == y {
            break;
        }
        if p >= m {
            fail(case_name, n, &format!("parent({}) = {} is not an element", y, p));
        }
        d += 1;
        if d > cap {
            fail(
                case_name,
                n,
                &format!(
                    "following parent() from element {} does not reach a root within {} steps; union by size or by rank keeps every tree of {} elements at most floor(log2({})) levels deep",
                    x, cap, m, m
                ),
            );
        }
        y = p;
    }
    *depth = d;
    y
}

// The root of x's tree, found through parent() only (no find(), so nothing
// is compressed).
fn root_of(case_name: &str, n: u64, uf: &UnionFind, x: u32) -> u32 {
    let mut d = 0;
    walk_root(case_name, n, uf, x, floor_log2(uf.len() as u64), &mut d)
}

// Check that find(x) shortens the path of an element x that is `d` >= 2
// levels deep: afterwards x must be at most ceil(d / 2) levels deep (path
// halving and path splitting reach exactly that, full path compression 1).
fn check_shortening(case_name: &str, n: u64, uf: &mut UnionFind, x: u32, d: u32, root: u32) {
    let f = uf.find(x);
    if f != root {
        fail(case_name, n, &format!("find({}) is not the root reached by following parent()", x));
    }
    let mut d2 = 0;
    walk_root(case_name, n, uf, x, d, &mut d2);
    if d2 > (d + 1) / 2 {
        fail(
            case_name,
            n,
            &format!(
                "element {} was {} levels deep and is still {} levels deep after find(); find must shorten the path (full compression, halving or splitting)",
                x, d, d2
            ),
        );
    }
}

// Behaviour on fresh structures, independent of the case: the empty and the
// one-element structure, two long chains of unions that build a degenerate
// tree without a union heuristic, and a balanced build of maximal height
// whose deepest element must get closer to the root through find().
fn verify_fresh(case_name: &str, n: u64) -> u64 {
    let mut h = FOLD_INIT;
    {
        let e = UnionFind::new(0);
        fold(&mut h, e.len() as u64);
        fold(&mut h, e.sets() as u64);
    }
    {
        let mut one = UnionFind::new(1);
        fold(&mut h, one.len() as u64);
        fold(&mut h, one.sets() as u64);
        let t = one.find(0) == 0;
        fold(&mut h, b2u(t));
        fold(&mut h, b2u(one.parent(0) == 0));
        let t = one.set_size(0);
        fold(&mut h, t as u64);
        let t = one.connected(0, 0);
        fold(&mut h, b2u(t));
        let t = one.union(0, 0);
        fold(&mut h, b2u(t));
        fold(&mut h, one.sets() as u64);
    }
    // Chains: union(i, i + 1) for ascending i, then for descending i. A
    // forest that links without a heuristic (always the first root under the
    // second, or the second under the first, or by element number) turns one
    // of them into a path of 1000 levels.
    let c: u32 = 1000;
    for dir in 0..2u32 {
        let mut ch = UnionFind::new(c);
        let mut k: u32 = 0;
        while k + 1 < c {
            let i = if dir == 0 { k } else { c - 2 - k };
            let t = ch.union(i, i + 1);
            fold(&mut h, b2u(t));
            k += 1;
        }
        fold(&mut h, ch.sets() as u64);
        let t = ch.union(0, c - 1);
        fold(&mut h, b2u(t));
        let t = ch.union(c / 2, c / 3);
        fold(&mut h, b2u(t));
        let cap = floor_log2(c as u64);
        for x in 0..c {
            let mut d = 0;
            walk_root(case_name, n, &ch, x, cap, &mut d);
        }
        let t = ch.set_size(c - 1);
        fold(&mut h, t as u64);
        let t = ch.connected(0, c - 1);
        fold(&mut h, b2u(t));
        fold(&mut h, ch.sets() as u64);
    }
    // Balanced build of 1024 elements: level by level, union the roots of
    // the sets {i .. i+s-1} and {i+s .. i+2s-1}. Uniting roots compresses
    // nothing, so union by size or rank builds a tree of exactly 10 levels.
    let b: u32 = 1024;
    let mut bt = UnionFind::new(b);
    let mut s: u32 = 1;
    while s < b {
        let mut i: u32 = 0;
        while i + s < b {
            let ra = root_of(case_name, n, &bt, i);
            let rb = root_of(case_name, n, &bt, i + s);
            let t = bt.union(ra, rb);
            fold(&mut h, b2u(t));
            i += 2 * s;
        }
        fold(&mut h, bt.sets() as u64);
        s *= 2;
    }
    let cap = floor_log2(b as u64);
    let mut deep: u32 = 0;
    let mut dmax: u32 = 0;
    let mut droot: u32 = 0;
    for x in 0..b {
        let mut d = 0;
        let r = walk_root(case_name, n, &bt, x, cap, &mut d);
        if d > dmax {
            dmax = d;
            deep = x;
            droot = r;
        }
    }
    if dmax >= 2 {
        check_shortening(case_name, n, &mut bt, deep, dmax, droot);
    }
    let t = bt.set_size(deep);
    fold(&mut h, t as u64);
    let t = bt.connected(0, b - 1);
    fold(&mut h, b2u(t));
    let t = bt.union(b - 1, 0);
    fold(&mut h, b2u(t));
    fold(&mut h, bt.sets() as u64);
    h
}

// Hash the observable state of the forest: its size, its number of sets, and
// for every element the smallest element of its set (which describes the
// partition exactly, whatever the representatives are), then set sizes and
// connected() for sampled elements and pairs. Checks that following parent()
// from every element reaches, within floor(log2(size of its set)) steps, the
// root that find() returns; that sets() is the number of roots; that find()
// shortens the longest path; and that set_size() and connected() agree with
// the partition. The forest is modified (find() compresses paths); this is
// the last thing a case does with it.
fn verify_full(case_name: &str, n: u64, uf: &mut UnionFind) -> u64 {
    let mut h = FOLD_INIT;
    let m = uf.len();
    let s = uf.sets();
    fold(&mut h, m as u64);
    fold(&mut h, s as u64);

    // The tree of every element, through parent() only.
    let cap = if m > 0 { floor_log2(m as u64) } else { 0 };
    let mut root = vec![0u32; m as usize];
    let mut depth = vec![0u8; m as usize];
    let mut deep: u32 = 0;
    let mut dmax: u32 = 0;
    for x in 0..m {
        let mut d = 0;
        root[x as usize] = walk_root(case_name, n, uf, x, cap, &mut d);
        depth[x as usize] = d as u8;
        if d > dmax {
            dmax = d;
            deep = x;
        }
    }
    if dmax >= 2 {
        check_shortening(case_name, n, uf, deep, dmax, root[deep as usize]);
    }

    // find() returns the root; the number and size of the sets.
    let mut cnt = vec![0u32; m as usize]; // indexed by root
    let mut low = vec![0u32; m as usize];
    let mut roots: u32 = 0;
    for x in 0..m {
        let f = uf.find(x);
        if f != root[x as usize] {
            fail(
                case_name,
                n,
                &format!(
                    "find({}) = {} is not the root reached by following parent() ({})",
                    x, f, root[x as usize]
                ),
            );
        }
        if cnt[f as usize] == 0 {
            low[f as usize] = x;
            roots += 1;
        }
        cnt[f as usize] += 1;
    }
    if roots != s {
        fail(case_name, n, &format!("sets() = {}, but the forest has {} trees", s, roots));
    }
    for x in 0..m as usize {
        let r = root[x] as usize;
        if (1u64 << depth[x]) > cnt[r] as u64 {
            fail(
                case_name,
                n,
                &format!(
                    "element {} is {} levels deep in a set of {} elements; union by size or by rank never builds a tree deeper than floor(log2(size of the set))",
                    x, depth[x], cnt[r]
                ),
            );
        }
        fold(&mut h, low[r] as u64);
    }

    // Sampled set sizes and pairs: a random pair, then an element and the
    // smallest element of its set.
    let samples = (m as u64).min(65536);
    for j in 0..samples {
        let (a, b) = pair_at(11, j, m as u64);
        let sz = uf.set_size(a);
        if sz != cnt[root[a as usize] as usize] {
            fail(
                case_name,
                n,
                &format!(
                    "set_size({}) = {}, but its set has {} elements",
                    a, sz, cnt[root[a as usize] as usize]
                ),
            );
        }
        fold(&mut h, sz as u64);
        let c1 = uf.connected(a, b);
        if c1 != (root[a as usize] == root[b as usize]) {
            fail(case_name, n, &format!("connected({}, {}) disagrees with find()", a, b));
        }
        fold(&mut h, b2u(c1));
        let l = low[root[b as usize] as usize];
        let c2 = uf.connected(l, b);
        if !c2 {
            fail(
                case_name,
                n,
                &format!("connected({}, {}) is false for two elements of one set", l, b),
            );
        }
        fold(&mut h, l as u64);
    }
    if m > 0 {
        let t = uf.connected(0, m - 1);
        fold(&mut h, b2u(t));
        let t = uf.union(m - 1, m - 1);
        fold(&mut h, b2u(t));
        fold(&mut h, uf.sets() as u64);
    }
    let v = verify_fresh(case_name, n);
    fold(&mut h, v);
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
// Every structure is created before its timer starts and dropped after the
// timer has been read: at the end of its round or pass, or when the case
// function returns.

// random_unions: rounds of n unions of random pairs on n singletons, which
// ends with one giant set and many small ones. Each round starts from a new
// structure, created untimed.
fn case_random_unions(name: &str, n: u64) -> Result {
    let rounds: u64 = 4;
    let mut ua = vec![0u32; n as usize];
    let mut ub = vec![0u32; n as usize];
    for j in 0..n as usize {
        (ua[j], ub[j]) = pair_at(1, j as u64, n);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut uf = UnionFind::new(n as u32);
        let t0 = Instant::now();
        for (j, (&a, &b)) in ua.iter().zip(&ub).enumerate() {
            acc = acc.wrapping_add(if uf.union(a, b) { tag(j as u64) } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(uf.sets() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut uf);
            fold(&mut h, v);
        }
        drop(uf); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// chain: rounds of the n - 1 unions union(i, i + 1), for ascending i in even
// rounds and for descending i in odd rounds. Without a union heuristic, one
// of the two orders builds a single path of n levels.
fn case_chain(name: &str, n: u64) -> Result {
    let rounds: u64 = 28;
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut uf = UnionFind::new(n as u32);
        let t0 = Instant::now();
        if round % 2 == 0 {
            let mut i: u64 = 0;
            while i + 1 < n {
                acc = acc.wrapping_add(if uf.union(i as u32, (i + 1) as u32) { tag(i) } else { 0 });
                i += 1;
            }
        } else {
            let mut i: u64 = n - 1;
            while i > 0 {
                acc = acc.wrapping_add(if uf.union((i - 1) as u32, i as u32) { tag(i) } else { 0 });
                i -= 1;
            }
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(uf.sets() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut uf);
            fold(&mut h, v);
        }
        drop(uf); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * (n - 1), ns, checksum: acc, verify: h }
}

// pairwise: rounds of balanced merging of the elements taken in a random
// order p. Level by level (s = 1, 2, 4, ...), union(p[i], p[i + s]) for
// every i that is a multiple of 2s, so sets of size s are merged in pairs:
// n - 1 unions in all, on arbitrary members of the sets, which are scattered
// in memory.
fn case_pairwise(name: &str, n: u64) -> Result {
    let rounds: u64 = 7;
    let mut p = vec![0u32; n as usize];
    permutation(&mut p, n, 3);
    let p = &p[..];
    let len = p.len();
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut uf = UnionFind::new(n as u32);
        let mut k: u64 = 0;
        let t0 = Instant::now();
        let mut s: usize = 1;
        while s < len {
            let mut i: usize = 0;
            while i + s < len {
                acc = acc.wrapping_add(if uf.union(p[i], p[i + s]) { tag(k) } else { 0 });
                k += 1;
                i += 2 * s;
            }
            s *= 2;
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(uf.sets() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut uf);
            fold(&mut h, v);
        }
        drop(uf); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * (n - 1), ns, checksum: acc, verify: h }
}

// find_deep: rounds of n finds of random elements on forests built
// (untimed) to be as deep as the union heuristic allows: the elements, in a
// random order p, are merged level by level as in pairwise, but always by
// uniting the roots of the two sets, into sets of up to 2^k elements with
// 2^k < n / 8. Uniting two roots shortens no path, so with union by size or
// rank every set is a tree of exactly k levels, whose nodes are scattered in
// memory. The finds shorten the paths as they go. find() returns
// representatives, which may not enter a checksum: they are stored, and
// afterwards each is checked to be a root and replaced by the smallest
// element of its set.
fn case_find_deep(name: &str, n: u64) -> Result {
    let rounds: u64 = 7;
    let cap = (n / 16).max(1);
    let mut p = vec![0u32; n as usize];
    let mut q = vec![0u32; n as usize];
    let mut r = vec![0u32; n as usize];
    let mut cur = vec![0u32; n as usize];
    let mut low = vec![0u32; n as usize];
    permutation(&mut p, n, 3);
    for j in 0..n as usize {
        q[j] = (rnd(4, j as u64) % n) as u32;
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut uf = UnionFind::new(n as u32);
        // cur[i] is the root of the set that starts at position i of p.
        cur.copy_from_slice(&p);
        let mut s: u64 = 1;
        while s < cap {
            let mut i: u64 = 0;
            while i + s < n {
                let ra = cur[i as usize];
                uf.union(ra, cur[(i + s) as usize]);
                let nr = uf.parent(ra); // ra itself, or the root it now hangs from
                if uf.parent(nr) != nr {
                    fail(name, n, "after uniting two roots, the first is neither a root nor a child of one");
                }
                cur[i as usize] = nr;
                i += 2 * s;
            }
            s *= 2;
        }
        let t0 = Instant::now();
        for (rj, &qj) in r.iter_mut().zip(&q) {
            *rj = uf.find(qj);
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        // The smallest element of every set, indexed by its root.
        let mut x = n;
        while x > 0 {
            let f = uf.find((x - 1) as u32);
            low[f as usize] = (x - 1) as u32;
            x -= 1;
        }
        for j in 0..n as usize {
            if uf.parent(r[j]) != r[j] {
                fail(name, n, &format!("find({}) returned {}, which is not a root", q[j], r[j]));
            }
            acc = acc.wrapping_add((low[r[j] as usize] as u64) ^ (j as u64 & 1023));
        }
        acc = acc.wrapping_add(uf.sets() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut uf);
            fold(&mut h, v);
        }
        drop(uf); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// connected_same:   passes over n connected() queries on a forest of sets of
//                   1024 random elements each; 90% of the pairs are two
//                   elements of the same set, 10% are random.
// connected_random: the same with random pairs, which are almost never in
//                   the same set.
// The forest is built untimed: in each set, every element is united with a
// random earlier element of the set.
fn case_connected(name: &str, n: u64, same: bool) -> Result {
    let passes: u64 = 14;
    let g: u64 = 1024;
    let mut p = vec![0u32; n as usize];
    let mut qa = vec![0u32; n as usize];
    let mut qb = vec![0u32; n as usize];
    permutation(&mut p, n, 3);
    let mut uf = UnionFind::new(n as u32);
    for i in 0..n {
        let k = i % g;
        if k > 0 {
            uf.union(p[i as usize], p[(i - 1 - rnd(5, i) % k) as usize]);
        }
    }
    for j in 0..n as usize {
        let x = rnd(6, j as u64);
        if same && x % 10 != 0 {
            let i = (x >> 8) % n;
            let g0 = i - i % g;
            let gs = g.min(n - g0);
            qa[j] = p[i as usize];
            qb[j] = p[(g0 + (x >> 40) % gs) as usize];
        } else {
            (qa[j], qb[j]) = pair_at(7, j as u64, n);
        }
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for (j, (&a, &b)) in qa.iter().zip(&qb).enumerate() {
            acc = acc.wrapping_add(if uf.connected(a, b) { tag(j as u64) } else { 0 });
        }
    }
    let ns = elapsed_ns(t0);
    acc = acc.wrapping_add(uf.sets() as u64);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut uf) }
}

// set_size: passes over n set_size() queries of random elements, on a
// forest made (untimed) by n / 2 random unions, which leaves sets of very
// different sizes.
fn case_set_size(name: &str, n: u64) -> Result {
    let passes: u64 = 10;
    let mut q = vec![0u32; n as usize];
    let mut uf = UnionFind::new(n as u32);
    for j in 0..n / 2 {
        let (a, b) = pair_at(8, j, n);
        uf.union(a, b);
    }
    for j in 0..n as usize {
        q[j] = (rnd(9, j as u64) % n) as u32;
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for (j, &x) in q.iter().enumerate() {
            acc = acc.wrapping_add((uf.set_size(x) as u64) ^ (j as u64 & 1023));
        }
    }
    let ns = elapsed_ns(t0);
    acc = acc.wrapping_add(uf.sets() as u64);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut uf) }
}

const OP_UNION: u8 = 0;
const OP_CONNECTED: u8 = 1;
const OP_SET_SIZE: u8 = 2;

// percolation: rounds of site percolation on a w x w grid, w = floor(sqrt(n
// / 2)), plus a virtual top and bottom element (w * w + 2 elements). The
// cells are opened in random order; opening a cell unites it with each open
// neighbour (and with top or bottom in the first and last row), and after
// every w openings connected(top, bottom) asks whether the grid percolates.
// The stream of operations is precomputed.
fn case_percolation(name: &str, n: u64) -> Result {
    let rounds: u64 = 6;
    let mut w: u64 = 1;
    while (w + 1) * (w + 1) <= n / 2 {
        w += 1;
    }
    let cells = w * w;
    let top = cells as u32;
    let bottom = (cells + 1) as u32;
    let mut order = vec![0u32; cells as usize];
    permutation(&mut order, cells, 10);
    let mut open = vec![0u8; cells as usize];
    let cap = (2 * cells + 2 * w) as usize;
    let mut op: Vec<u8> = Vec::with_capacity(cap);
    let mut a: Vec<u32> = Vec::with_capacity(cap);
    let mut b: Vec<u32> = Vec::with_capacity(cap);
    for k in 0..cells {
        let c = order[k as usize] as u64;
        let row = c / w;
        let col = c % w;
        open[c as usize] = 1;
        let nb: [u64; 4] = [c.wrapping_sub(w), c.wrapping_add(w), c.wrapping_sub(1), c.wrapping_add(1)];
        let ok: [bool; 4] = [row > 0, row + 1 < w, col > 0, col + 1 < w];
        if row == 0 {
            op.push(OP_UNION);
            a.push(c as u32);
            b.push(top);
        }
        if row + 1 == w {
            op.push(OP_UNION);
            a.push(c as u32);
            b.push(bottom);
        }
        for e in 0..4 {
            if ok[e] && open[nb[e] as usize] != 0 {
                op.push(OP_UNION);
                a.push(c as u32);
                b.push(nb[e] as u32);
            }
        }
        if (k + 1) % w == 0 {
            op.push(OP_CONNECTED);
            a.push(top);
            b.push(bottom);
        }
    }
    let len = op.len() as u64;
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut uf = UnionFind::new((cells + 2) as u32);
        let t0 = Instant::now();
        for (j, ((&o, &x), &y)) in op.iter().zip(&a).zip(&b).enumerate() {
            let yes = if o == OP_UNION { uf.union(x, y) } else { uf.connected(x, y) };
            acc = acc.wrapping_add(if yes { tag(j as u64) } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(uf.sets() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut uf);
            fold(&mut h, v);
        }
        drop(uf); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * len, ns, checksum: acc, verify: h }
}

// kruskal_small: Kruskal's algorithm on many small graphs of v = min(n,
// 4096) vertices and 4v random edges each, taken in order (as if sorted by
// weight): union() says whether an edge joins two components, that is,
// whether it belongs to the minimum spanning forest. Each graph has its own
// structure, which fits in the CPU caches. A pass processes all the graphs
// (about n edges in all) in one timed region, on structures created untimed
// just before it; there are several passes.
fn case_kruskal_small(name: &str, n: u64) -> Result {
    let passes: u64 = 20;
    let v = n.min(4096);
    let e = 4 * v;
    let graphs = (n / e).max(1);
    let len = graphs * e;
    let mut ea = vec![0u32; len as usize];
    let mut eb = vec![0u32; len as usize];
    for j in 0..len as usize {
        (ea[j], eb[j]) = pair_at(12, j as u64, v);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for pass in 0..passes {
        let mut ufs: Vec<UnionFind> = Vec::with_capacity(graphs as usize);
        for _ in 0..graphs {
            ufs.push(UnionFind::new(v as u32));
        }
        let t0 = Instant::now();
        let mut j: u64 = 0;
        for (uf, (ga, gb)) in ufs.iter_mut().zip(ea.chunks_exact(e as usize).zip(eb.chunks_exact(e as usize))) {
            for (&x, &y) in ga.iter().zip(gb) {
                acc = acc.wrapping_add(if uf.union(x, y) { tag(j) } else { 0 });
                j += 1;
            }
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        for uf in &ufs {
            acc = acc.wrapping_add(uf.sets() as u64);
        }
        if pass + 1 == passes {
            let v = verify_full(name, n, &mut ufs[(graphs - 1) as usize]);
            fold(&mut h, v);
        }
        drop(ufs); // untimed: the timer for this pass has stopped
    }
    Result { ops: passes * len, ns, checksum: acc, verify: h }
}

// mixed_small: streams of 2v operations on random elements of a structure of
// v = min(n, 65536) elements, which fits in the CPU caches: 40% union, 50%
// connected, 10% set_size. Over a stream the sets grow from singletons into
// one giant set. Each stream has its own structure. A pass runs all the
// streams (about n operations in all) in one timed region, on structures
// created untimed just before it; there are several passes.
fn case_mixed_small(name: &str, n: u64) -> Result {
    let passes: u64 = 10;
    let v = n.min(65536);
    let e = 2 * v;
    let streams = (n / e).max(1);
    let len = streams * e;
    let mut op = vec![0u8; len as usize];
    let mut a = vec![0u32; len as usize];
    let mut b = vec![0u32; len as usize];
    for j in 0..len as usize {
        let x = rnd(13, j as u64);
        let pc = x % 100;
        a[j] = ((x >> 8) % v) as u32;
        b[j] = ((x >> 36) % v) as u32;
        op[j] = if pc < 40 {
            OP_UNION
        } else if pc < 90 {
            OP_CONNECTED
        } else {
            OP_SET_SIZE
        };
    }
    let es = e as usize;
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for pass in 0..passes {
        let mut ufs: Vec<UnionFind> = Vec::with_capacity(streams as usize);
        for _ in 0..streams {
            ufs.push(UnionFind::new(v as u32));
        }
        let t0 = Instant::now();
        let mut j: u64 = 0;
        for (uf, ((so, sa), sb)) in ufs
            .iter_mut()
            .zip(op.chunks_exact(es).zip(a.chunks_exact(es)).zip(b.chunks_exact(es)))
        {
            for ((&o, &x), &y) in so.iter().zip(sa).zip(sb) {
                match o {
                    OP_UNION => {
                        acc = acc.wrapping_add(if uf.union(x, y) { tag(j) } else { 0 });
                    }
                    OP_CONNECTED => {
                        acc = acc.wrapping_add(if uf.connected(x, y) { tag(j) } else { 0 });
                    }
                    _ => {
                        acc = acc.wrapping_add((uf.set_size(x) as u64) ^ (j & 1023));
                    }
                }
                j += 1;
            }
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        for uf in &ufs {
            acc = acc.wrapping_add(uf.sets() as u64);
        }
        if pass + 1 == passes {
            let v = verify_full(name, n, &mut ufs[(streams - 1) as usize]);
            fold(&mut h, v);
        }
        drop(ufs); // untimed: the timer for this pass has stopped
    }
    Result { ops: passes * len, ns, checksum: acc, verify: h }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "random_unions",
    "chain",
    "pairwise",
    "find_deep",
    "connected_same",
    "connected_random",
    "set_size",
    "percolation",
    "kruskal_small",
    "mixed_small",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "random_unions" => case_random_unions(name, n),
        "chain" => case_chain(name, n),
        "pairwise" => case_pairwise(name, n),
        "find_deep" => case_find_deep(name, n),
        "connected_same" => case_connected(name, n, true),
        "connected_random" => case_connected(name, n, false),
        "set_size" => case_set_size(name, n),
        "percolation" => case_percolation(name, n),
        "kruskal_small" => case_kruskal_small(name, n),
        "mixed_small" => case_mixed_small(name, n),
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
