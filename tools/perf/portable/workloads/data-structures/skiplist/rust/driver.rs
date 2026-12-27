// Skip list benchmark driver (Rust). A case-by-case port of the canonical
// driver, lang/cpp/driver.cpp; it must produce identical "checksum" and "verify"
// values for a correct skip list.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"get_hit","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the list
//   timed   (timed)    a tight loop of skip list operations; results are summed
//                      into "checksum" (wrapping u64 arithmetic). A few
//                      cases run it in several rounds and add the times up;
//                      the work between rounds (refilling the list) is untimed
//   verify  (untimed)  inspect the list; results are hashed into "verify"
//
// All u64 arithmetic that may overflow in the C++ driver (where unsigned
// overflow wraps) uses the explicit wrapping_* methods here. Timed loops
// iterate the precomputed slices with iterators, which avoids bounds checks
// just as the C++ index loops have none.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod skiplist;

use skiplist::SkipList;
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

#[inline(always)]
fn sat_add(a: i64, span: i64) -> i64 {
    if a > I64_MAX - span { I64_MAX } else { a + span }
}

fn fail(case_name: &str, n: u64, msg: &str) -> ! {
    eprintln!("FAIL {} n={}: {}", case_name, n, msg);
    process::exit(1);
}

// Check the tower heights of a skip list holding `len` keys through height()
// and level_count(). Tower heights are random, so these numbers differ between
// correct implementations: they are checked but never hashed. The checks are
// exact where the structure dictates the answer, and statistical where it does
// not, with bounds that a correct list drawing heights with any p between 1/8
// and 3/4 fails with probability far below 1e-9 per check:
//   - height() is 0 for an empty list, and otherwise between
//     max(1, floor(log2(len)) / 4) (integer division) and 64;
//   - level_count(0) == len, the counts never grow with the level,
//     level_count(height - 1) >= 1 and level_count(height) == 0;
//   - with 4096 keys or more, between len/16 and 0.8 * len nodes reach
//     level 1.
fn check_levels(case_name: &str, n: u64, t: &SkipList, len: u64) {
    let height = t.height() as u64;
    let (mut lo, mut hi) = (0u64, 0u64);
    if len > 0 {
        let mut lg: u64 = 0; // floor(log2(len))
        while (len >> lg) > 1 {
            lg += 1;
        }
        lo = (lg / 4).max(1);
        hi = 64;
    }
    if height < lo || height > hi {
        fail(
            case_name,
            n,
            &format!(
                "height() = {} but a skip list with {} keys must have between {} and {} levels",
                height, len, lo, hi
            ),
        );
    }
    let mut prev = len;
    for level in 0..=height {
        let c = t.level_count(level as usize) as u64;
        if level == 0 && c != len {
            fail(case_name, n, &format!("level_count(0) = {} but len() = {}", c, len));
        }
        if level > 0 && c > prev {
            fail(
                case_name,
                n,
                &format!(
                    "level_count({}) = {} is larger than level_count({}) = {}",
                    level,
                    c,
                    level - 1,
                    prev
                ),
            );
        }
        if level + 1 == height && c == 0 {
            fail(case_name, n, &format!("height() = {} but level_count({}) = 0", height, level));
        }
        if level == height && c != 0 {
            fail(case_name, n, &format!("height() = {} but level_count({}) = {}", height, level, c));
        }
        if level == 1 && len >= 4096 && (c * 16 < len || c * 10 > len * 8) {
            fail(
                case_name,
                n,
                &format!(
                    "level_count(1) = {} for {} keys, but between len/16 and 0.8 * len nodes must reach level 1",
                    c, len
                ),
            );
        }
        prev = c;
    }
}

// Hash the observable state of the list: its length, a full in-order scan,
// some point lookups, and some range queries with arbitrary bounds.
fn verify_full(case_name: &str, n: u64, t: &SkipList) -> u64 {
    let mut h = FOLD_INIT;
    let len = t.len() as u64;
    fold(&mut h, len);
    check_levels(case_name, n, t, len);

    let mut bk = vec![0i64; (len + 1) as usize];
    let mut bv = vec![0i64; (len + 1) as usize];
    let mut c = t.range(I64_MIN, I64_MAX, &mut bk, &mut bv) as u64;
    fold(&mut h, c);
    for i in 0..c as usize {
        fold(&mut h, bk[i] as u64);
        fold(&mut h, bv[i] as u64);
    }

    for j in 0..64u64 {
        let k = key_at(rnd(101, j) % (2 * n));
        let v = t.get(k);
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        fold(&mut h, v.map_or(0, |x| x as u64));
    }

    let mut pk = [0i64; 8];
    let mut pv = [0i64; 8];
    let span = (I64_MAX / (len + 64) as i64) * 16;
    for j in 0..32u64 {
        let lo = rnd(102, j) as i64;
        let hi = sat_add(lo, span);
        c = t.range(lo, hi, &mut pk, &mut pv) as u64;
        fold(&mut h, c);
        for i in 0..c as usize {
            fold(&mut h, pk[i] as u64);
            fold(&mut h, pv[i] as u64);
        }
    }

    c = t.range(-5, 5, &mut pk, &mut pv) as u64;
    fold(&mut h, c);
    for i in 0..c as usize {
        fold(&mut h, pk[i] as u64);
        fold(&mut h, pv[i] as u64);
    }
    fold(&mut h, t.range(5, 4, &mut pk, &mut pv) as u64); // lo > hi
    fold(&mut h, t.range(I64_MIN, I64_MAX, &mut pk[..0], &mut pv[..0]) as u64); // limit 0
    h
}

// Insert key_at(0..n) with their initial values (untimed setup).
fn fill(t: &mut SkipList, n: u64) {
    for i in 0..n {
        let k = key_at(i);
        t.insert(k, val_of(k));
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
// In every case the list is a local that is dropped when the function
// returns (in insert, when its round ends), i.e. after the timer has been
// read and after verification.

// insert_sequential: 6 rounds of n inserts of ascending keys into an empty list.
// insert_random:     n inserts of random keys into an empty list.
// Each round builds a new list; the previous one is destroyed outside the
// timed region.
fn case_insert(name: &str, n: u64, sequential: bool) -> Result {
    let rounds: u64 = if sequential { 6 } else { 1 };
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = if sequential { i as i64 - (n / 2) as i64 } else { key_at(i as u64) };
        vs[i] = val_of(ks[i]);
    }
    let (mut acc, mut ns, mut h): (u64, u64, u64) = (0, 0, FOLD_INIT);
    for round in 0..rounds {
        let mut t = SkipList::new();
        let t0 = Instant::now();
        for (&k, &v) in ks.iter().zip(&vs) {
            acc = acc.wrapping_add(if t.insert(k, v) { 1 } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        fold(&mut h, t.len() as u64);
        if round + 1 == rounds {
            fold(&mut h, verify_full(name, n, &t));
        }
    } // `t` is dropped here, after this round's timer has been read
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// get_hit:  2 passes of n lookups of keys that are present, in random order.
// get_miss: 2 passes of n lookups of keys that are absent.
fn case_get(name: &str, n: u64, hit: bool) -> Result {
    let passes: u64 = 2;
    let mut t = SkipList::new();
    fill(&mut t, n);
    let mut q = vec![0i64; n as usize];
    for j in 0..n {
        q[j as usize] = if hit { key_at(rnd(3, j) % n) } else { key_at(n + j) };
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _pass in 0..passes {
        for &k in &q {
            if let Some(v) = t.get(k) {
                acc = acc.wrapping_add((v as u64).wrapping_add(1));
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &t) }
}

// range_short: n/8 range queries that each return 100 entries.
// range_long:  200 range queries that each return n/10 entries.
fn case_range(name: &str, n: u64, is_short: bool) -> Result {
    let mut t = SkipList::new();
    fill(&mut t, n);
    let mut sorted: Vec<i64> = (0..n).map(key_at).collect();
    sorted.sort_unstable();

    let span = if is_short { 100.min(n) } else { (n / 10).max(1) };
    let q = if is_short { (n / 8).max(1) } else { 200 };
    let limit = if is_short { 128 } else { span };
    let mut lo = vec![0i64; q as usize];
    let mut hi = vec![0i64; q as usize];
    for j in 0..q {
        let start = rnd(if is_short { 5 } else { 6 }, j) % (n - span + 1);
        lo[j as usize] = sorted[start as usize];
        hi[j as usize] = sorted[(start + span - 1) as usize];
    }
    let mut bk = vec![0i64; limit as usize];
    let mut bv = vec![0i64; limit as usize];
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for (&l, &h) in lo.iter().zip(&hi) {
        let c = t.range(l, h, &mut bk, &mut bv);
        acc = acc.wrapping_add(c as u64);
        for (&k, &v) in bk[..c].iter().zip(&bv[..c]) {
            acc = acc.wrapping_add((k as u64).wrapping_add(v as u64));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: q, ns, checksum: acc, verify: verify_full(name, n, &t) }
}

// delete_random: 2 rounds that each remove half of the keys of a list of n
// keys, in random order. Between rounds the removed keys are inserted again
// (untimed).
fn case_delete_random(name: &str, n: u64) -> Result {
    let rounds: u64 = 2;
    let mut t = SkipList::new();
    fill(&mut t, n);
    let m = n / 2;
    let mut d = vec![0i64; m as usize];
    let mut dv = vec![0i64; m as usize];
    for j in 0..m as usize {
        d[j] = key_at(2 * j as u64 + 1);
        dv[j] = val_of(d[j]);
    }
    let (mut acc, mut ns): (u64, u64) = (0, 0);
    for round in 0..rounds {
        if round > 0 {
            // put the removed keys back (untimed)
            for (&k, &v) in d.iter().zip(&dv) {
                t.insert(k, v);
            }
        }
        let t0 = Instant::now();
        for &k in &d {
            acc = acc.wrapping_add(if t.remove(k) { 1 } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
    }

    let mut h = verify_full(name, n, &t);
    for i in 0..n {
        // removed keys are gone, the rest remain
        let v = t.get(key_at(i));
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        fold(&mut h, v.map_or(0, |x| x as u64));
    }
    for j in 0..16 {
        // removing keys that were never present
        fold(&mut h, if t.remove(key_at(n + j)) { 1 } else { 0 });
    }
    if n >= 2 {
        fold(&mut h, if t.remove(key_at(1)) { 1 } else { 0 }); // already removed
    }
    fold(&mut h, t.len() as u64);
    Result { ops: rounds * m, ns, checksum: acc, verify: h }
}

// delete_sequential: 5 rounds that each remove every key of a list of n keys
// in ascending order, leaving an empty list. The list is filled before each
// round (untimed): the first time from new, after that by refilling the
// emptied list, always in the same random order.
fn case_delete_sequential(name: &str, n: u64) -> Result {
    let rounds: u64 = 5;
    let mut t = SkipList::new();
    let mut ks = vec![0i64; n as usize];
    let mut vs = vec![0i64; n as usize];
    let mut sorted = vec![0i64; n as usize];
    for i in 0..n as usize {
        ks[i] = key_at(i as u64);
        vs[i] = val_of(ks[i]);
        sorted[i] = ks[i];
    }
    sorted.sort_unstable();
    let (mut acc, mut ns): (u64, u64) = (0, 0);
    for _round in 0..rounds {
        for (&k, &v) in ks.iter().zip(&vs) {
            t.insert(k, v); // (re)fill, untimed
        }
        let t0 = Instant::now();
        for &k in &sorted {
            acc = acc.wrapping_add(if t.remove(k) { 1 } else { 0 });
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
    }

    let mut h = verify_full(name, n, &t);
    let m = n.min(100); // an emptied list must be usable again
    for i in 0..m {
        let k = key_at(i);
        fold(&mut h, if t.insert(k, val_of(k)) { 1 } else { 0 });
    }
    let v = verify_full(name, n, &t);
    fold(&mut h, v);
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

const OP_GET: u8 = 0;
const OP_INSERT: u8 = 1;
const OP_REMOVE: u8 = 2;
const OP_RANGE: u8 = 3;

// Run a precomputed operation stream; shared by `mixed` and `churn`.
// `bk` and `bv` have length `limit`.
#[inline(always)]
fn run_ops(t: &mut SkipList, op: &[u8], a: &[i64], b: &[i64], bk: &mut [i64], bv: &mut [i64]) -> u64 {
    let mut acc: u64 = 0;
    for ((&o, &x), &y) in op.iter().zip(a).zip(b) {
        match o {
            OP_GET => {
                if let Some(v) = t.get(x) {
                    acc = acc.wrapping_add((v as u64).wrapping_add(1));
                }
            }
            OP_INSERT => acc = acc.wrapping_add(if t.insert(x, y) { 1 } else { 0 }),
            OP_REMOVE => acc = acc.wrapping_add(if t.remove(x) { 1 } else { 0 }),
            _ => {
                let c = t.range(x, y, bk, bv);
                acc = acc.wrapping_add(c as u64);
                for (&k, &v) in bk[..c].iter().zip(&bv[..c]) {
                    acc = acc.wrapping_add((k as u64).wrapping_add(v as u64));
                }
            }
        }
    }
    acc
}

// mixed: n operations on a list of n keys: 70% get, 12% insert, 12% remove,
// 6% range (about 32 entries each). Keys are drawn from a domain of 2n keys,
// half of which start out present.
fn case_mixed(name: &str, n: u64) -> Result {
    let mut t = SkipList::new();
    fill(&mut t, n);
    let mut op = vec![0u8; n as usize];
    let mut a = vec![0i64; n as usize];
    let mut b = vec![0i64; n as usize];
    let span = (I64_MAX / (n + 64) as i64) * 64;
    for j in 0..n as usize {
        let r = rnd(9, j as u64);
        let p = r % 100;
        let k = key_at((r >> 8) % (2 * n));
        a[j] = k;
        if p < 70 {
            op[j] = OP_GET;
            b[j] = 0;
        } else if p < 82 {
            op[j] = OP_INSERT;
            b[j] = (mix64(r) | 1) as i64;
        } else if p < 94 {
            op[j] = OP_REMOVE;
            b[j] = 0;
        } else {
            op[j] = OP_RANGE;
            b[j] = sat_add(k, span);
        }
    }
    let mut bk = [0i64; 64];
    let mut bv = [0i64; 64];
    let t0 = Instant::now();
    let acc = run_ops(&mut t, &op, &a, &b, &mut bk, &mut bv);
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &t) }
}

// churn: 3 passes over a stream of n write-heavy operations on an initially
// empty list, over a domain of n/16 keys. The stream alternates between
// growing phases (75% insert, 5% remove) and shrinking phases (5% insert,
// 75% remove); the rest is 15% get and 5% range. Each pass starts from the
// list the previous one left behind.
fn case_churn(name: &str, n: u64) -> Result {
    let passes: u64 = 3;
    let mut t = SkipList::new();
    let domain = (n / 16).max(1);
    let mut op = vec![0u8; n as usize];
    let mut a = vec![0i64; n as usize];
    let mut b = vec![0i64; n as usize];
    let span = (I64_MAX / (domain + 64) as i64) * 16;
    for j in 0..n as usize {
        let r = rnd(10, j as u64);
        let p = r % 100;
        let k = key_at((r >> 8) % domain);
        let grow = ((j as u64).wrapping_mul(8) / n) % 2 == 0;
        let insert_below = if grow { 75 } else { 5 };
        a[j] = k;
        if p < insert_below {
            op[j] = OP_INSERT;
            b[j] = (mix64(r) | 1) as i64;
        } else if p < 80 {
            op[j] = OP_REMOVE;
            b[j] = 0;
        } else if p < 95 {
            op[j] = OP_GET;
            b[j] = 0;
        } else {
            op[j] = OP_RANGE;
            b[j] = sat_add(k, span);
        }
    }
    let mut bk = [0i64; 64];
    let mut bv = [0i64; 64];
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _pass in 0..passes {
        acc = acc.wrapping_add(run_ops(&mut t, &op, &a, &b, &mut bk, &mut bv));
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &t) }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "insert_sequential",
    "insert_random",
    "get_hit",
    "get_miss",
    "range_short",
    "range_long",
    "delete_random",
    "delete_sequential",
    "mixed",
    "churn",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "insert_sequential" => case_insert(name, n, true),
        "insert_random" => case_insert(name, n, false),
        "get_hit" => case_get(name, n, true),
        "get_miss" => case_get(name, n, false),
        "range_short" => case_range(name, n, true),
        "range_long" => case_range(name, n, false),
        "delete_random" => case_delete_random(name, n),
        "delete_sequential" => case_delete_sequential(name, n),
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
