// Hash map benchmark driver (Rust). A case-by-case port of the canonical
// driver, lang/cpp/driver.cpp; it must produce identical "checksum" and
// "verify" values for a correct hash map.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"get_hit","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the map
//   timed   (timed)    a tight loop of map operations; results are summed
//                      into "checksum" (wrapping u64 arithmetic). A few
//                      cases run it in several rounds and add the times up;
//                      the work between rounds (refilling the map) is untimed
//   verify  (untimed)  inspect the map; results are hashed into "verify"
//
// All u64 arithmetic that may overflow in the C++ driver (where unsigned
// overflow wraps) uses the explicit wrapping_* methods here. Timed loops
// iterate the precomputed slices with iterators, which avoids bounds checks
// just as the C++ index loops have none.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod hashmap;

use hashmap::HashMap;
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

// The value first stored for a key. Always odd, so never i64::MIN.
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

fn fail(case_name: &str, n: u64, msg: &str) -> ! {
    eprintln!("FAIL {} n={}: {}", case_name, n, msg);
    process::exit(1);
}

// The smallest capacity (a power of two, at least 16) whose load factor stays
// at or below 7/8 with `entries` entries.
fn min_capacity(entries: u64) -> u64 {
    let mut c: u64 = 16;
    while entries.wrapping_mul(8) > c.wrapping_mul(7) {
        c = c.wrapping_mul(2);
    }
    c
}

// capacity() must be a power of two of at least 16, must respect the maximum
// load factor of 7/8, and must not exceed twice the smallest capacity that
// fits `max_keys` entries, where `max_keys` is an upper bound on the number
// of entries the map can ever have held in this case.
fn check_capacity(case_name: &str, n: u64, len: u64, cap: u64, max_keys: u64) {
    if cap < 16 || (cap & cap.wrapping_sub(1)) != 0 {
        fail(case_name, n, &format!("capacity() = {} is not a power of two of at least 16", cap));
    }
    if len.wrapping_mul(8) > cap.wrapping_mul(7) {
        fail(
            case_name,
            n,
            &format!("load factor above 7/8: len() = {} with capacity() = {}", len, cap),
        );
    }
    let limit = 2u64.wrapping_mul(min_capacity(max_keys));
    if cap > limit {
        fail(
            case_name,
            n,
            &format!(
                "capacity() = {} but a map that has held at most {} entries may have a capacity of at most {}",
                cap, max_keys, limit
            ),
        );
    }
}

const EDGE_KEYS: [i64; 5] = [0, -1, 1, I64_MIN, I64_MAX];

// Hash the observable state of the map: its length, a full scan (hashed
// independently of the order the entries come in), some point lookups, and
// the behaviour of a few special keys. The map is left as it was found.
fn verify_full(case_name: &str, n: u64, m: &mut HashMap, max_keys: u64) -> u64 {
    let mut h = FOLD_INIT;
    let len = m.len() as u64;
    fold(&mut h, len);
    check_capacity(case_name, n, len, m.capacity() as u64, max_keys);

    let mut bk = vec![0i64; (len + 1) as usize];
    let mut bv = vec![0i64; (len + 1) as usize];
    let c = m.scan(&mut bk, &mut bv) as u64;
    fold(&mut h, c);
    let mut sum: u64 = 0;
    let mut xr: u64 = 0;
    for i in 0..c as usize {
        let e = mix64((bk[i] as u64) ^ mix64(bv[i] as u64));
        sum = sum.wrapping_add(e);
        xr ^= e;
    }
    fold(&mut h, sum);
    fold(&mut h, xr);

    for j in 0..64u64 {
        let k = key_at(rnd(101, j) % (2 * n));
        let v = m.get(k);
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        fold(&mut h, v.map_or(0, |x| x as u64));
    }

    for &k in &EDGE_KEYS {
        let mut v = m.get(k);
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        fold(&mut h, v.map_or(0, |x| x as u64));
        if v.is_some() {
            continue; // already an entry: leave it alone
        }
        fold(&mut h, if m.insert(k, 7) { 1 } else { 0 }); // new key
        v = m.get(k);
        fold(&mut h, v.map_or(0, |x| x as u64));
        fold(&mut h, if m.insert(k, 9) { 1 } else { 0 }); // replaces the value
        v = m.get(k);
        fold(&mut h, v.map_or(0, |x| x as u64));
        fold(&mut h, m.len() as u64);
        fold(&mut h, if m.remove(k) { 1 } else { 0 });
        fold(&mut h, if m.remove(k) { 1 } else { 0 }); // already removed
        v = m.get(k);
        fold(&mut h, if v.is_some() { 1 } else { 0 });
    }
    fold(&mut h, m.len() as u64);
    h
}

// Insert key_at(0..count) with their initial values (untimed setup).
fn fill(m: &mut HashMap, count: u64) {
    for i in 0..count {
        let k = key_at(i);
        m.insert(k, val_of(k));
    }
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
// In every case the map is a local that is dropped when the function
// returns, i.e. after the timer has been read and after verification
// (insert drops one map per round, at the end of the round, also untimed).

// insert: 2 rounds of n inserts of new keys into an empty map, growing it
// from 16 slots. Each round builds a new map; the previous one is destroyed
// outside the timed region.
fn case_insert(name: &str, n: u64) -> Result {
    let rounds: u64 = 2;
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
        let mut m = HashMap::new();
        let t0 = Instant::now();
        for (&k, &v) in ks.iter().zip(&vs) {
            acc = acc.wrapping_add(if m.insert(k, v) { 1 } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        fold(&mut h, m.len() as u64);
        fold(&mut h, m.capacity() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut m, n);
            fold(&mut h, v);
        }
        drop(m); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// update: 6 passes of n inserts that each replace the value of a key that is
// already present.
fn case_update(name: &str, n: u64) -> Result {
    let passes: u64 = 6;
    let mut m = HashMap::new();
    fill(&mut m, n);
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for j in 0..n as usize {
        let r = rnd(2, j as u64);
        ks[j] = key_at(r % n);
        vs[j] = (mix64(r) | 1) as i64;
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for (&k, &v) in ks.iter().zip(&vs) {
            acc = acc.wrapping_add(if m.insert(k, v) { 1 } else { 0 });
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut m, n) }
}

// get_hit:  8 passes of n lookups of keys that are present, in random order.
// get_miss: 4 passes of n lookups of keys that are absent.
fn case_get(name: &str, n: u64, hit: bool) -> Result {
    let passes: u64 = if hit { 8 } else { 4 };
    let mut m = HashMap::new();
    fill(&mut m, n);
    let mut q = vec![0i64; n as usize];
    for j in 0..n {
        q[j as usize] = if hit { key_at(rnd(3, j) % n) } else { key_at(n + j) };
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for &k in &q {
            if let Some(v) = m.get(k) {
                acc = acc.wrapping_add((v as u64).wrapping_add(1));
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut m, n) }
}

// get_dense: n lookups, half of present and half of absent keys, on a map
// filled to just under the maximum load factor for its capacity.
fn case_get_dense(name: &str, n: u64) -> Result {
    let count = min_capacity(n) * 7 / 8 - 2;
    let mut m = HashMap::new();
    fill(&mut m, count);
    let mut q = vec![0i64; n as usize];
    for j in 0..n {
        let r = rnd(7, j);
        q[j as usize] = if (r & 1) != 0 { key_at((r >> 8) % count) } else { key_at(count + j) };
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for &k in &q {
        if let Some(v) = m.get(k) {
            acc = acc.wrapping_add((v as u64).wrapping_add(1));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut m, count) }
}

// scan: 80 full scans of a map of n entries.
fn case_scan(name: &str, n: u64) -> Result {
    let mut m = HashMap::new();
    fill(&mut m, n);
    let scans: u64 = 80;
    let mut bk = vec![0i64; n as usize];
    let mut bv = vec![0i64; n as usize];
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..scans {
        let c = m.scan(&mut bk, &mut bv);
        acc = acc.wrapping_add(c as u64);
        for (&k, &v) in bk[..c].iter().zip(&bv[..c]) {
            acc = acc.wrapping_add((k as u64).wrapping_add(v as u64));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: scans, ns, checksum: acc, verify: verify_full(name, n, &mut m, n) }
}

// delete_half: 4 rounds that each remove half of the keys of a map of n keys.
// Between rounds the removed keys are inserted again (untimed).
fn case_delete_half(name: &str, n: u64) -> Result {
    let rounds: u64 = 4;
    let mut m = HashMap::new();
    fill(&mut m, n);
    let count = n / 2;
    let mut d = vec![0i64; count as usize];
    let mut dv = vec![0i64; count as usize];
    for j in 0..count as usize {
        d[j] = key_at(2 * j as u64 + 1);
        dv[j] = val_of(d[j]);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    for round in 0..rounds {
        if round > 0 {
            // put the removed keys back (untimed)
            for (&k, &v) in d.iter().zip(&dv) {
                m.insert(k, v);
            }
        }
        let t0 = Instant::now();
        for &k in &d {
            acc = acc.wrapping_add(if m.remove(k) { 1 } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
    }

    let mut h = verify_full(name, n, &mut m, n);
    for i in 0..n {
        // removed keys are gone, the rest remain
        let v = m.get(key_at(i));
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        fold(&mut h, v.map_or(0, |x| x as u64));
    }
    for j in 0..16 {
        // removing keys that were never present
        fold(&mut h, if m.remove(key_at(n + j)) { 1 } else { 0 });
    }
    if n >= 2 {
        fold(&mut h, if m.remove(key_at(1)) { 1 } else { 0 }); // already removed
    }
    fold(&mut h, m.len() as u64);
    Result { ops: rounds * count, ns, checksum: acc, verify: h }
}

// delete_all: 3 rounds that each remove every key of a map of n keys, in an
// order unrelated to the order of insertion, leaving an empty map that must
// still be usable. The map is filled before each round (untimed): the first
// time from new, after that by refilling the emptied map.
fn case_delete_all(name: &str, n: u64) -> Result {
    let rounds: u64 = 3;
    let mut m = HashMap::new();
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = key_at(i as u64);
        vs[i] = val_of(ks[i]);
    }
    let d: Vec<i64> = (0..n).map(|j| ks[(j.wrapping_mul(1000000007) % n) as usize]).collect();
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    for _ in 0..rounds {
        for (&k, &v) in ks.iter().zip(&vs) {
            m.insert(k, v); // (re)fill, untimed
        }
        let t0 = Instant::now();
        for &k in &d {
            acc = acc.wrapping_add(if m.remove(k) { 1 } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
    }

    let mut h = verify_full(name, n, &mut m, n);
    let again = n.min(100); // an emptied map must be usable again
    for i in 0..again {
        let k = key_at(i);
        fold(&mut h, if m.insert(k, val_of(k)) { 1 } else { 0 });
    }
    let v = verify_full(name, n, &mut m, n);
    fold(&mut h, v);
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

const OP_GET: u8 = 0;
const OP_INSERT: u8 = 1;
const OP_REMOVE: u8 = 2;

// Run a precomputed operation stream; shared by `mixed` and `churn`.
#[inline(always)]
fn run_ops(m: &mut HashMap, op: &[u8], a: &[i64], b: &[i64]) -> u64 {
    let mut acc: u64 = 0;
    for ((&o, &x), &y) in op.iter().zip(a).zip(b) {
        match o {
            OP_GET => {
                if let Some(v) = m.get(x) {
                    acc = acc.wrapping_add((v as u64).wrapping_add(1));
                }
            }
            OP_INSERT => acc = acc.wrapping_add(if m.insert(x, y) { 1 } else { 0 }),
            _ => acc = acc.wrapping_add(if m.remove(x) { 1 } else { 0 }),
        }
    }
    acc
}

// mixed: 4 passes over a stream of n operations on a map of n keys: 70% get,
// 15% insert, 15% remove. Keys are drawn from a domain of 2n keys, half of
// which start out present. Each pass starts from the map the previous one
// left behind.
fn case_mixed(name: &str, n: u64) -> Result {
    let passes: u64 = 4;
    let mut m = HashMap::new();
    fill(&mut m, n);
    let mut op = vec![0u8; n as usize];
    let mut a = vec![0i64; n as usize];
    let mut b = vec![0i64; n as usize];
    for j in 0..n as usize {
        let r = rnd(9, j as u64);
        let p = r % 100;
        a[j] = key_at((r >> 8) % (2 * n));
        if p < 70 {
            op[j] = OP_GET;
            b[j] = 0;
        } else if p < 85 {
            op[j] = OP_INSERT;
            b[j] = (mix64(r) | 1) as i64;
        } else {
            op[j] = OP_REMOVE;
            b[j] = 0;
        }
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        acc = acc.wrapping_add(run_ops(&mut m, &op, &a, &b));
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut m, 2 * n) }
}

// churn: 2 passes over a stream of 2n write-heavy operations on an initially
// empty map, over a domain of n/4 keys. The stream alternates between growing
// phases (75% insert, 5% remove) and shrinking phases (5% insert, 75% remove);
// the rest is get. The second pass starts from the map the first left behind.
fn case_churn(name: &str, n: u64) -> Result {
    let passes: u64 = 2;
    let mut m = HashMap::new();
    let domain = (n / 4).max(1);
    let count = 2 * n;
    let mut op = vec![0u8; count as usize];
    let mut a = vec![0i64; count as usize];
    let mut b = vec![0i64; count as usize];
    for j in 0..count as usize {
        let r = rnd(10, j as u64);
        let p = r % 100;
        let grow = ((j as u64).wrapping_mul(8) / count) % 2 == 0;
        let insert_below = if grow { 75 } else { 5 };
        a[j] = key_at((r >> 8) % domain);
        if p < insert_below {
            op[j] = OP_INSERT;
            b[j] = (mix64(r) | 1) as i64;
        } else if p < 80 {
            op[j] = OP_REMOVE;
            b[j] = 0;
        } else {
            op[j] = OP_GET;
            b[j] = 0;
        }
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        acc = acc.wrapping_add(run_ops(&mut m, &op, &a, &b));
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * count, ns, checksum: acc, verify: verify_full(name, n, &mut m, domain) }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "insert",
    "update",
    "get_hit",
    "get_miss",
    "get_dense",
    "scan",
    "delete_half",
    "delete_all",
    "mixed",
    "churn",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "insert" => case_insert(name, n),
        "update" => case_update(name, n),
        "get_hit" => case_get(name, n, true),
        "get_miss" => case_get(name, n, false),
        "get_dense" => case_get_dense(name, n),
        "scan" => case_scan(name, n),
        "delete_half" => case_delete_half(name, n),
        "delete_all" => case_delete_all(name, n),
        "mixed" => case_mixed(name, n),
        "churn" => case_churn(name, n),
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
