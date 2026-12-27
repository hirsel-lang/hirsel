// Binary heap benchmark driver (Rust). A case-by-case port of the canonical
// driver, lang/cpp/driver.cpp; it must produce identical "checksum" and
// "verify" values for a correct heap.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"pop_all","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the heap
//   timed   (timed)    a tight loop of heap operations; results are combined
//                      into "checksum" (wrapping u64 arithmetic). A few cases
//                      run it in several rounds and add the times up; the
//                      work between rounds is untimed
//   verify  (untimed)  inspect the heap; results are hashed into "verify"
//
// The timed loops only read precomputed arrays and combine what the heap
// returns; they never compute a workload value from a returned entry.
//
// All u64 arithmetic that may overflow in the C++ driver (where unsigned
// overflow wraps) uses the explicit wrapping_* methods here. Timed loops
// iterate the precomputed slices with iterators where they can, which avoids
// bounds checks just as the C++ index loops have none. Where the C++ driver
// dereferences an optional entry that a correct heap always returns, this
// port uses `ent`, which gives (0, 0) for a missing entry instead of
// panicking; the checksum or verify hash then no longer matches.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod heap;

use heap::Heap;
use std::io::Write;
use std::process;
use std::time::Instant;

const I64_MIN: i64 = i64::MIN;
const I64_MAX: i64 = i64::MAX;

// ---------------------------------------------------------------- helpers

// splitmix64 finalizer: a bijection on 64-bit integers.
#[inline(always)]
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E3779B97F4A7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
    x ^ (x >> 31)
}

// The i-th workload key. Distinct i give distinct keys.
#[inline(always)]
fn key_at(i: u64) -> i64 {
    mix64(i) as i64
}

// The value that goes with a key.
#[inline(always)]
fn val_of(k: i64) -> i64 {
    (mix64((k as u64) ^ 0xA5A5A5A5A5A5A5A5) | 1) as i64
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

// Combine the j-th entry a timed loop received into its checksum. The sum
// depends on which entry arrived at which step, and has no dependency chain.
#[inline(always)]
fn take(acc: &mut u64, j: u64, key: i64, value: i64) {
    *acc = acc.wrapping_add(((key as u64) ^ j).wrapping_add((value as u64) ^ (j << 32)));
}

// The entry of an optional result that a correct heap always returns.
#[inline(always)]
fn ent(t: Option<(i64, i64)>) -> (i64, i64) {
    t.unwrap_or((0, 0))
}

fn fail(case_name: &str, n: u64, msg: &str) -> ! {
    eprintln!("FAIL {} n={}: {}", case_name, n, msg);
    process::exit(1);
}

#[inline(always)]
fn entry_less(ak: i64, av: i64, bk: i64, bv: i64) -> bool {
    ak < bk || (ak == bk && av < bv)
}

// Entries pushed during verification: extreme keys and values, equal keys
// with different values, and one entry twice.
const EDGE: [[i64; 2]; 8] = [
    [I64_MIN, 5],
    [I64_MAX, 0],
    [I64_MIN, -5],
    [0, 0],
    [I64_MIN, -5],
    [-1, I64_MIN],
    [I64_MAX, I64_MAX],
    [I64_MIN, I64_MIN],
];

// Hash the observable state of the heap. Checks the heap property at every
// position through slot(), hashes the contents independently of their
// layout, then pushes a few special entries and pops the smallest entries.
// The heap is modified: this is the last thing a case does with it.
fn verify_full(case_name: &str, n: u64, hp: &mut Heap) -> u64 {
    let mut h = FOLD_INIT;
    let len = hp.len() as u64;
    fold(&mut h, len);

    let mut bk = vec![0i64; len as usize];
    let mut bv = vec![0i64; len as usize];
    for i in 0..len as usize {
        let e = hp.slot(i);
        bk[i] = e.0;
        bv[i] = e.1;
    }
    let mut sum: u64 = 0;
    let mut xr: u64 = 0;
    for i in 0..len as usize {
        if i > 0 {
            let p = (i - 1) / 2;
            if entry_less(bk[i], bv[i], bk[p], bv[p]) {
                fail(
                    case_name,
                    n,
                    &format!(
                        "heap property violated: slot({}) is smaller than its parent slot({})",
                        i, p
                    ),
                );
            }
        }
        let e = mix64((bk[i] as u64) ^ mix64(bv[i] as u64));
        sum = sum.wrapping_add(e);
        xr ^= e;
    }
    fold(&mut h, sum);
    fold(&mut h, xr);

    let mut t = hp.peek();
    fold(&mut h, if t.is_some() { 1 } else { 0 });
    if let Some((k, v)) = t {
        fold(&mut h, k as u64);
        fold(&mut h, v as u64);
    }

    for j in 0..8 {
        hp.push(EDGE[j][0], EDGE[j][1]);
    }
    fold(&mut h, hp.len() as u64);
    t = hp.peek();
    fold(&mut h, ent(t).0 as u64);
    fold(&mut h, ent(t).1 as u64);

    // The smallest entries, in order.
    let takes = (len + 8).min(72);
    for _ in 0..takes {
        t = hp.pop();
        fold(&mut h, if t.is_some() { 1 } else { 0 });
        fold(&mut h, ent(t).0 as u64);
        fold(&mut h, ent(t).1 as u64);
    }
    fold(&mut h, hp.len() as u64);

    // replace and push_pop, with a new entry that is smaller than everything
    // and one that is larger than everything.
    t = hp.replace(I64_MIN, I64_MIN);
    fold(&mut h, if t.is_some() { 1 } else { 0 });
    if let Some((k, v)) = t {
        fold(&mut h, k as u64);
        fold(&mut h, v as u64);
    }
    t = hp.replace(I64_MAX, I64_MAX);
    fold(&mut h, ent(t).0 as u64);
    fold(&mut h, ent(t).1 as u64);
    let mut e = hp.push_pop(I64_MIN, I64_MIN);
    fold(&mut h, e.0 as u64);
    fold(&mut h, e.1 as u64);
    e = hp.push_pop(I64_MAX, I64_MAX);
    fold(&mut h, e.0 as u64);
    fold(&mut h, e.1 as u64);
    fold(&mut h, hp.len() as u64);

    if len + 8 <= 72 {
        // small heap: empty it completely
        while let Some((k, v)) = hp.pop() {
            fold(&mut h, k as u64);
            fold(&mut h, v as u64);
        }
        fold(&mut h, hp.len() as u64);
        t = hp.peek();
        fold(&mut h, if t.is_some() { 1 } else { 0 });
        t = hp.pop();
        fold(&mut h, if t.is_some() { 1 } else { 0 });
        e = hp.push_pop(3, 4); // on an empty heap: returns the new entry
        fold(&mut h, e.0 as u64);
        fold(&mut h, e.1 as u64);
        fold(&mut h, hp.len() as u64);
        t = hp.replace(1, 2); // on an empty heap: adds the entry
        fold(&mut h, if t.is_some() { 1 } else { 0 });
        hp.push(1, 1);
        t = hp.pop();
        fold(&mut h, ent(t).0 as u64);
        fold(&mut h, ent(t).1 as u64);
        fold(&mut h, hp.len() as u64);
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
// In every case the heap is a local that is dropped when the function
// returns, i.e. after the timer has been read and after verification (the
// cases with rounds drop one heap per round, at the end of the round, also
// untimed).

// push_random:     8 rounds of n pushes of random keys into an empty heap.
// push_descending: 6 rounds of n pushes of descending keys, so that every
//                  new entry travels all the way up to the root.
// Each round builds a new heap; the previous one is destroyed outside the
// timed region.
fn case_push(name: &str, n: u64, descending: bool) -> Result {
    let rounds: u64 = if descending { 6 } else { 8 };
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = if descending { (2 * (n - i as u64)) as i64 } else { key_at(i as u64) };
        vs[i] = val_of(ks[i]);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut hp = Heap::new();
        let t0 = Instant::now();
        for (&k, &v) in ks.iter().zip(&vs) {
            hp.push(k, v);
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(hp.len() as u64);
        let t = ent(hp.peek());
        fold(&mut h, t.0 as u64);
        fold(&mut h, t.1 as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut hp);
            fold(&mut h, v);
        }
        drop(hp); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// build: 12 rounds that each build a heap of n entries from arrays in random
// order.
fn case_build(name: &str, n: u64) -> Result {
    let rounds: u64 = 12;
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = key_at(i as u64);
        vs[i] = val_of(ks[i]);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let t0 = Instant::now();
        let mut hp = Heap::build(&ks, &vs);
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(hp.len() as u64);
        let t = ent(hp.peek());
        fold(&mut h, t.0 as u64);
        fold(&mut h, t.1 as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut hp);
            fold(&mut h, v);
        }
        drop(hp); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// pop_all: pop every entry of a heap of n entries (the second half of a heap
// sort), leaving an empty heap that must still be usable.
fn case_pop_all(name: &str, n: u64) -> Result {
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = key_at(i as u64);
        vs[i] = val_of(ks[i]);
    }
    let mut hp = Heap::build(&ks, &vs);
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for j in 0..n {
        let e = ent(hp.pop());
        take(&mut acc, j, e.0, e.1);
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut hp) }
}

// hold:    n times, pop the smallest entry and push a new one (the "hold"
//          model of a simulation's event queue), on a heap of n entries.
// replace: the same workload with one replace() per step.
// Step j adds an entry whose key lies a random distance above (j + 1) * 4096,
// which is roughly where the smallest key is by then.
fn case_hold(name: &str, n: u64, use_replace: bool) -> Result {
    let step: u64 = 4096;
    let span = n.wrapping_mul(step); // the initial keys are spread over [0, span)
    let ahead = span / 8 + 1; // new keys land in the lowest eighth of that
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    let mut nk = vec![0i64; n as usize];
    let mut nv = vec![0i64; n as usize];
    for i in 0..n as usize {
        let r = rnd(4, i as u64);
        ks[i] = (r % span) as i64;
        vs[i] = (mix64(r) | 1) as i64;
    }
    for j in 0..n as usize {
        let r = rnd(5, j as u64);
        nk[j] = ((j as u64 + 1).wrapping_mul(step).wrapping_add(r % ahead)) as i64;
        nv[j] = (mix64(r) | 1) as i64;
    }
    let mut hp = Heap::build(&ks, &vs);
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    if use_replace {
        for (j, (&k, &v)) in nk.iter().zip(&nv).enumerate() {
            let e = ent(hp.replace(k, v));
            take(&mut acc, j as u64, e.0, e.1);
        }
    } else {
        for (j, (&k, &v)) in nk.iter().zip(&nv).enumerate() {
            let e = ent(hp.pop());
            take(&mut acc, j as u64, e.0, e.1);
            hp.push(k, v);
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut hp) }
}

// merge: a k-way merge of k = min(n, 4096) sorted runs holding 4n entries in
// total. The heap holds the next entry of every run, with the run's number
// as its value. Each step looks at the smallest entry and replaces it with
// the next entry of the same run, or pops it when that run is used up. The
// heap stays small enough for the CPU caches.
fn case_merge(name: &str, n: u64) -> Result {
    let k = n.min(4096);
    let per = 4 * n / k; // entries per run
    // Run r is rk[r * per .. (r + 1) * per), ascending.
    let mut rk = vec![0i64; (k * per) as usize];
    let mut pos = vec![0u64; k as usize];
    let mut end = vec![0u64; k as usize];
    let mut hp = Heap::new();
    for r in 0..k {
        let mut key = rnd(6, r) % 1024;
        for i in 0..per {
            rk[(r * per + i) as usize] = key as i64;
            key = key.wrapping_add(rnd(7, r * per + i) % 1024 + 1);
        }
        hp.push(rk[(r * per) as usize], r as i64); // the run's first entry
        pos[r as usize] = r * per + 1;
        end[r as usize] = (r + 1) * per;
    }
    let count = k * per;
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for j in 0..count {
        let t = ent(hp.peek());
        let r = t.1 as u64 as usize;
        let e;
        if pos[r] < end[r] {
            e = ent(hp.replace(rk[pos[r] as usize], r as i64));
            pos[r] += 1;
        } else {
            e = ent(hp.pop());
        }
        take(&mut acc, j, e.0, e.1);
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: acc, verify: verify_full(name, n, &mut hp) }
}

// top_k: keep the k = max(1, n / 4) largest of a stream of 4n random
// entries: push the first k, then push_pop each of the others, which drops
// the smallest of the k + 1.
fn case_top_k(name: &str, n: u64) -> Result {
    let k = (n / 4).max(1);
    let count = 4 * n;
    let mut ks = vec![0i64; count as usize];
    let mut vs = vec![0i64; count as usize];
    for j in 0..count as usize {
        ks[j] = key_at(j as u64);
        vs[j] = val_of(ks[j]);
    }
    let mut hp = Heap::new();
    let mut acc: u64 = 0;
    let (ks_head, ks_tail) = ks.split_at(k as usize);
    let (vs_head, vs_tail) = vs.split_at(k as usize);
    let t0 = Instant::now();
    for (&key, &v) in ks_head.iter().zip(vs_head) {
        hp.push(key, v);
    }
    for (j, (&key, &v)) in ks_tail.iter().zip(vs_tail).enumerate() {
        let e = hp.push_pop(key, v);
        take(&mut acc, k + j as u64, e.0, e.1);
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: acc, verify: verify_full(name, n, &mut hp) }
}

// sort_blocks: 2 passes that sort the n entries in blocks of 1024: push a
// block, pop it all, then the next block, on one heap that is emptied again
// and again and stays inside the CPU caches.
fn case_sort_blocks(name: &str, n: u64) -> Result {
    let passes: u64 = 2;
    let block: u64 = 1024;
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = key_at(i as u64);
        vs[i] = val_of(ks[i]);
    }
    let mut hp = Heap::new();
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        let mut lo: u64 = 0;
        while lo < n {
            let hi = n.min(lo + block);
            let bks = &ks[lo as usize..hi as usize];
            let bvs = &vs[lo as usize..hi as usize];
            for (&k, &v) in bks.iter().zip(bvs) {
                hp.push(k, v);
            }
            for i in lo..hi {
                let e = ent(hp.pop());
                take(&mut acc, i, e.0, e.1);
            }
            lo += block;
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * 2 * n, ns, checksum: acc, verify: verify_full(name, n, &mut hp) }
}

const OP_PUSH: u8 = 0;
const OP_POP: u8 = 1;
const OP_PEEK: u8 = 2;

// mixed: a stream of 2n operations on a heap of n entries: 50% push, 40% pop,
// 10% peek. Keys are drawn from a domain of n / 16 values, so many entries
// share a key and are ordered by their values.
fn case_mixed(name: &str, n: u64) -> Result {
    let domain = n / 16 + 1;
    let count = 2 * n;
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        let r = rnd(8, i as u64);
        ks[i] = (r % domain) as i64;
        vs[i] = (mix64(r) | 1) as i64;
    }
    let mut op = vec![0u8; count as usize];
    let mut a = vec![0i64; count as usize];
    let mut b = vec![0i64; count as usize];
    for j in 0..count as usize {
        let r = rnd(9, j as u64);
        let p = r % 100;
        a[j] = ((r >> 8) % domain) as i64;
        b[j] = (mix64(r) | 1) as i64;
        op[j] = if p < 50 {
            OP_PUSH
        } else if p < 90 {
            OP_POP
        } else {
            OP_PEEK
        };
    }
    let mut hp = Heap::build(&ks, &vs);
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for (j, ((&o, &x), &y)) in op.iter().zip(&a).zip(&b).enumerate() {
        match o {
            OP_PUSH => hp.push(x, y),
            OP_POP => {
                if let Some((k, v)) = hp.pop() {
                    take(&mut acc, j as u64, k, v);
                }
            }
            _ => {
                if let Some((k, v)) = hp.peek() {
                    take(&mut acc, j as u64, k, v);
                }
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: acc, verify: verify_full(name, n, &mut hp) }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "push_random",
    "push_descending",
    "build",
    "pop_all",
    "hold",
    "replace",
    "merge",
    "top_k",
    "sort_blocks",
    "mixed",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "push_random" => case_push(name, n, false),
        "push_descending" => case_push(name, n, true),
        "build" => case_build(name, n),
        "pop_all" => case_pop_all(name, n),
        "hold" => case_hold(name, n, false),
        "replace" => case_hold(name, n, true),
        "merge" => case_merge(name, n),
        "top_k" => case_top_k(name, n),
        "sort_blocks" => case_sort_blocks(name, n),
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
