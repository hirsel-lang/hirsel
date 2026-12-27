// Doubly linked list benchmark driver (Rust). A case-by-case port of the
// canonical driver, lang/cpp/driver.cpp; it must produce identical
// "checksum" and "verify" values for a correct list.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"traverse","n":1000,"rep":0,"warmup":true,"ops":2000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the list
//   timed   (timed)    a tight loop of list operations; results are summed
//                      into "checksum" (wrapping u64 arithmetic). A few cases
//                      run it in several rounds and add the times up; the
//                      work between rounds is untimed
//   verify  (untimed)  walk the list; results are hashed into "verify"
//
// Handles are opaque to the driver: it stores them, passes them back, and
// compares them with each other and with 0. They never enter a checksum.
//
// All u64 arithmetic that may overflow in the C++ driver (where unsigned
// overflow wraps) uses the explicit wrapping_* methods here. Timed loops
// iterate the precomputed slices with iterators where they can, which avoids
// bounds checks just as the C++ index loops have none. Where the C++ driver
// dereferences an optional value that a correct list always returns, this
// port uses `unwrap_or(0)` instead of panicking; the checksum or verify hash
// then no longer matches.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod dlist;

use dlist::DList;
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

// The value of the i-th element a case creates.
#[inline(always)]
fn val_at(i: u64) -> i64 {
    mix64(i ^ 0x5A5A5A5A5A5A5A5A) as i64
}

// Hash the observable state of the list: its length, every value from front
// to back and from back to front, then the results of a few operations at
// both ends. Every link is checked against its neighbour's. The list is left
// as it was found.
fn verify_full(case_name: &str, n: u64, l: &mut DList) -> u64 {
    let mut h = FOLD_INIT;
    let len = l.len() as u64;
    fold(&mut h, len);

    let mut count: u64 = 0;
    let mut before: u64 = 0;
    let mut x = l.front();
    while x != 0 {
        if count == len {
            fail(case_name, n, "walking next() from front() visits more than len() nodes");
        }
        if l.prev(x) != before {
            fail(
                case_name,
                n,
                &format!("prev() of the node at position {} is not the node before it", count),
            );
        }
        fold(&mut h, l.get(x) as u64);
        before = x;
        count += 1;
        x = l.next(x);
    }
    if count != len {
        fail(
            case_name,
            n,
            &format!("walking next() from front() visits {} nodes, but len() = {}", count, len),
        );
    }
    if l.back() != before {
        fail(case_name, n, "back() is not the last node reached by next()");
    }

    let mut after: u64 = 0;
    count = 0;
    x = l.back();
    while x != 0 {
        if count == len {
            fail(case_name, n, "walking prev() from back() visits more than len() nodes");
        }
        if l.next(x) != after {
            fail(
                case_name,
                n,
                &format!(
                    "next() of the node {} places from the back is not the node after it",
                    count
                ),
            );
        }
        fold(&mut h, l.get(x) as u64);
        after = x;
        count += 1;
        x = l.prev(x);
    }
    if count != len {
        fail(
            case_name,
            n,
            &format!("walking prev() from back() visits {} nodes, but len() = {}", count, len),
        );
    }
    if l.front() != after {
        fail(case_name, n, "front() is not the last node reached by prev()");
    }

    // Operations at both ends, undone again.
    let a = l.push_front(I64_MIN);
    let b = l.push_back(I64_MAX);
    fold(&mut h, l.get(l.front()) as u64);
    fold(&mut h, l.get(l.back()) as u64);
    let c = l.insert_after(a, 7);
    let d = l.insert_before(b, -7);
    fold(&mut h, l.len() as u64);
    fold(&mut h, l.get(l.next(a)) as u64);
    fold(&mut h, l.get(l.prev(b)) as u64);
    fold(&mut h, if l.next(a) == c { 1 } else { 0 });
    fold(&mut h, if l.prev(b) == d { 1 } else { 0 });
    l.move_to_front(d);
    fold(&mut h, if l.front() == d { 1 } else { 0 });
    fold(&mut h, if l.next(d) == a { 1 } else { 0 });
    fold(&mut h, if l.prev(a) == d { 1 } else { 0 });
    l.move_to_front(d); // already the first: nothing changes
    fold(&mut h, l.get(l.front()) as u64);
    fold(&mut h, if l.prev(l.front()) == 0 { 1 } else { 0 });
    fold(&mut h, if l.next(l.back()) == 0 { 1 } else { 0 });
    fold(&mut h, l.len() as u64);
    fold(&mut h, l.remove(c) as u64);
    fold(&mut h, l.remove(a) as u64);
    let mut v = l.pop_front(); // d
    fold(&mut h, if v.is_some() { 1 } else { 0 });
    fold(&mut h, v.unwrap_or(0) as u64);
    v = l.pop_back(); // b
    fold(&mut h, if v.is_some() { 1 } else { 0 });
    fold(&mut h, v.unwrap_or(0) as u64);
    fold(&mut h, l.len() as u64);
    if len == 0 {
        v = l.pop_front();
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        v = l.pop_back();
        fold(&mut h, if v.is_some() { 1 } else { 0 });
        fold(&mut h, if l.front() == 0 { 1 } else { 0 });
        fold(&mut h, if l.back() == 0 { 1 } else { 0 });
    }
    h
}

// Append val_at(0..n) in order, keeping the handles (untimed setup). With a
// pool or a bump allocator the nodes end up in memory in list order.
fn build_sequential(l: &mut DList, hs: &mut [u64], n: u64) {
    for i in 0..n as usize {
        hs[i] = l.push_back(val_at(i as u64));
    }
}

// Where the j-th element of a scattered list goes: next to a random earlier
// element (`at` is that element's number, `side` says before or after).
fn scatter_plan(at: &mut [u64], side: &mut [u8], n: u64) {
    at[0] = 0;
    side[0] = 0;
    for j in 1..n {
        let r = rnd(1, j);
        at[j as usize] = (r >> 1) % j;
        side[j as usize] = (r & 1) as u8;
    }
}

// Build a list of n elements in which every element is inserted next to a
// random earlier one (untimed setup). The order of the list is then
// unrelated to the order in which the nodes were created.
fn build_scattered(l: &mut DList, hs: &mut [u64], n: u64) {
    let mut at = vec![0u64; n as usize];
    let mut side = vec![0u8; n as usize];
    scatter_plan(&mut at, &mut side, n);
    hs[0] = l.push_back(val_at(0));
    for j in 1..n as usize {
        let x = hs[at[j] as usize];
        hs[j] = if side[j] != 0 {
            l.insert_after(x, val_at(j as u64))
        } else {
            l.insert_before(x, val_at(j as u64))
        };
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
// returns, i.e. after the timer has been read and after verification (the
// cases with rounds drop one list per round, at the end of the round, also
// untimed).

// push_back: 20 rounds of n appends to an empty list. Each round builds
// a new list; the previous one is destroyed outside the timed region.
fn case_push_back(name: &str, n: u64) -> Result {
    let rounds: u64 = 20;
    let mut vs = vec![0i64; n as usize];
    let mut hs = vec![0u64; n as usize];
    for i in 0..n as usize {
        vs[i] = val_at(i as u64);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut l = DList::new();
        let t0 = Instant::now();
        for (hx, &v) in hs.iter_mut().zip(&vs) {
            *hx = l.push_back(v);
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(l.len() as u64);
        fold(&mut h, l.get(hs[(n / 2) as usize]) as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut l);
            fold(&mut h, v);
        }
        drop(l); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// insert_random: 4 rounds that each build a list of n elements by inserting
// every element immediately before or after a random element that is
// already in the list. Each round builds a new list.
fn case_insert_random(name: &str, n: u64) -> Result {
    let rounds: u64 = 4;
    let mut at = vec![0u64; n as usize];
    let mut hs = vec![0u64; n as usize];
    let mut side = vec![0u8; n as usize];
    let mut vs = vec![0i64; n as usize];
    scatter_plan(&mut at, &mut side, n);
    for i in 0..n as usize {
        vs[i] = val_at(i as u64);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut l = DList::new();
        hs[0] = l.push_back(vs[0]);
        let t0 = Instant::now();
        for j in 1..n as usize {
            let x = hs[at[j] as usize];
            hs[j] = if side[j] != 0 { l.insert_after(x, vs[j]) } else { l.insert_before(x, vs[j]) };
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        acc = acc.wrapping_add(l.len() as u64);
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut l);
            fold(&mut h, v);
        }
        drop(l); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// traverse:            walk a scattered list front to back and back to
//                      front, reading every value.
// traverse_sequential: the same on a list built by appending, 24 times over.
fn case_traverse(name: &str, n: u64, scattered: bool) -> Result {
    let passes: u64 = if scattered { 1 } else { 24 };
    let mut l = DList::new();
    let mut hs = vec![0u64; n as usize];
    if scattered {
        build_scattered(&mut l, &mut hs, n);
    } else {
        build_sequential(&mut l, &mut hs, n);
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        let mut x = l.front();
        while x != 0 {
            acc = acc.wrapping_add(l.get(x) as u64);
            x = l.next(x);
        }
        x = l.back();
        while x != 0 {
            acc = acc.wrapping_add((l.get(x) as u64) ^ 1);
            x = l.prev(x);
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * 2 * n, ns, checksum: acc, verify: verify_full(name, n, &mut l) }
}

// remove_random: 6 rounds that each remove all n elements of a list in
// random order, leaving an empty list that must still be usable. Each round
// starts from a newly built list (untimed).
fn case_remove_random(name: &str, n: u64) -> Result {
    let rounds: u64 = 6;
    let mut hs = vec![0u64; n as usize];
    let mut d = vec![0u64; n as usize];
    let mut order: Vec<u64> = (0..n).collect();
    let mut j = n - 1;
    while j > 0 {
        // a random permutation (Fisher-Yates)
        order.swap(j as usize, (rnd(2, j) % (j + 1)) as usize);
        j -= 1;
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut l = DList::new();
        build_sequential(&mut l, &mut hs, n);
        for (dx, &o) in d.iter_mut().zip(&order) {
            *dx = hs[o as usize];
        }
        let t0 = Instant::now();
        for (j, &x) in d.iter().enumerate() {
            acc = acc.wrapping_add((l.remove(x) as u64) ^ j as u64);
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut l);
            fold(&mut h, v);
            let again = n.min(100); // an emptied list must be usable again
            for i in 0..again {
                if (i & 1) != 0 {
                    l.push_front(val_at(i));
                } else {
                    l.push_back(val_at(i));
                }
            }
            let v = verify_full(name, n, &mut l);
            fold(&mut h, v);
        }
        drop(l); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// move_to_front: 6n times (6 passes over n random picks), move a random
// element to the front of a scattered list of n elements. This is what a
// least-recently-used cache does on every access.
fn case_move_to_front(name: &str, n: u64) -> Result {
    let passes: u64 = 6;
    let mut l = DList::new();
    let mut hs = vec![0u64; n as usize];
    let mut q = vec![0u64; n as usize];
    build_scattered(&mut l, &mut hs, n);
    for j in 0..n as usize {
        q[j] = hs[(rnd(3, j as u64) % n) as usize];
    }
    let t0 = Instant::now();
    for _ in 0..passes {
        for &x in &q {
            l.move_to_front(x);
        }
    }
    let ns = elapsed_ns(t0);
    let mut acc: u64 = 0; // the checksum looks at the first elements afterwards
    let mut i: u64 = 0;
    let mut x = l.front();
    while x != 0 && i < 1000 {
        acc = acc.wrapping_add((l.get(x) as u64) ^ i);
        x = l.next(x);
        i += 1;
    }
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut l) }
}

// queue: a first-in, first-out queue holding n / 8 elements: 16n times,
// append one element and remove the first.
fn case_queue(name: &str, n: u64) -> Result {
    let passes: u64 = 16;
    let held = (n / 8).max(1);
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        vs[i] = val_at(n + i as u64);
    }
    let mut l = DList::new();
    for i in 0..held {
        l.push_back(val_at(i));
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for (i, &v) in vs.iter().enumerate() {
            l.push_back(v);
            acc = acc.wrapping_add((l.pop_front().unwrap_or(0) as u64) ^ i as u64);
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * 2 * n, ns, checksum: acc, verify: verify_full(name, n, &mut l) }
}

// josephus: 6 rounds of the Josephus problem: walk round and round a
// list of n elements, removing every third one, until none is left. Each
// round starts from a newly built list (untimed).
fn case_josephus(name: &str, n: u64) -> Result {
    let rounds: u64 = 6;
    let mut hs = vec![0u64; n as usize];
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut l = DList::new();
        build_sequential(&mut l, &mut hs, n);
        let t0 = Instant::now();
        let mut x = l.front();
        for i in 0..n {
            for _ in 0..2 {
                // skip two, wrapping around
                x = l.next(x);
                if x == 0 {
                    x = l.front();
                }
            }
            let nx = l.next(x);
            acc = acc.wrapping_add((l.remove(x) as u64) ^ i);
            x = if nx != 0 { nx } else { l.front() };
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut l);
            fold(&mut h, v);
        }
        drop(l); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * n, ns, checksum: acc, verify: h }
}

// deque: 8 rounds that each add n elements, alternately at the back
// and at the front of an empty list, then remove them all, alternately from
// the front and from the back.
fn case_deque(name: &str, n: u64) -> Result {
    let rounds: u64 = 8;
    let mut vs = vec![0i64; n as usize];
    for i in 0..n as usize {
        vs[i] = val_at(i as u64);
    }
    let mut acc: u64 = 0;
    let mut ns: u64 = 0;
    let mut h = FOLD_INIT;
    for round in 0..rounds {
        let mut l = DList::new();
        let t0 = Instant::now();
        for (i, &v) in vs.iter().enumerate() {
            if (i & 1) != 0 {
                l.push_front(v);
            } else {
                l.push_back(v);
            }
        }
        for i in 0..n {
            let v = if (i & 1) != 0 { l.pop_back() } else { l.pop_front() };
            acc = acc.wrapping_add((v.unwrap_or(0) as u64) ^ i);
        }
        ns = ns.wrapping_add(elapsed_ns(t0));
        if round + 1 == rounds {
            let v = verify_full(name, n, &mut l);
            fold(&mut h, v);
        }
        drop(l); // untimed: the timer for this round has stopped
    }
    Result { ops: rounds * 2 * n, ns, checksum: acc, verify: h }
}

const OP_AFTER: u8 = 0;
const OP_BEFORE: u8 = 1;
const OP_REMOVE: u8 = 2;
const OP_GET: u8 = 3;
const OP_MOVE: u8 = 4;

// mixed: a stream of 3n operations on random elements of a list of n
// elements: 30% insert_after, 10% insert_before, 30% remove, 20% get, 10%
// move_to_front. The driver keeps the handles of all live elements in an
// array; `at` says which of them an operation works on.
fn case_mixed(name: &str, n: u64) -> Result {
    let count = 3 * n;
    let mut hs = vec![0u64; (n + count) as usize];
    let mut op = vec![0u8; count as usize];
    let mut at = vec![0u64; count as usize];
    let mut vs = vec![0i64; count as usize];
    let mut live = n;
    for j in 0..count as usize {
        let r = rnd(9, j as u64);
        let p = r % 100;
        at[j] = (r >> 8) % live;
        vs[j] = mix64(r) as i64;
        if p < 30 {
            op[j] = OP_AFTER;
            live += 1;
        } else if p < 40 {
            op[j] = OP_BEFORE;
            live += 1;
        } else if p < 70 && live > 1 {
            op[j] = OP_REMOVE;
            live -= 1;
        } else if p < 90 {
            op[j] = OP_GET;
        } else {
            op[j] = OP_MOVE;
        }
    }
    let mut l = DList::new();
    build_sequential(&mut l, &mut hs, n);
    let mut live = n as usize;
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for (j, ((&o, &a), &v)) in op.iter().zip(&at).zip(&vs).enumerate() {
        let a = a as usize;
        let x = hs[a];
        match o {
            OP_AFTER => {
                hs[live] = l.insert_after(x, v);
                live += 1;
            }
            OP_BEFORE => {
                hs[live] = l.insert_before(x, v);
                live += 1;
            }
            OP_REMOVE => {
                acc = acc.wrapping_add((l.remove(x) as u64) ^ j as u64);
                live -= 1;
                hs[a] = hs[live];
            }
            OP_GET => {
                acc = acc.wrapping_add((l.get(x) as u64) ^ j as u64);
            }
            _ => l.move_to_front(x),
        }
    }
    let ns = elapsed_ns(t0);
    acc = acc.wrapping_add(l.len() as u64);
    Result { ops: count, ns, checksum: acc, verify: verify_full(name, n, &mut l) }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "push_back",
    "insert_random",
    "traverse",
    "traverse_sequential",
    "remove_random",
    "move_to_front",
    "queue",
    "josephus",
    "deque",
    "mixed",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "push_back" => case_push_back(name, n),
        "insert_random" => case_insert_random(name, n),
        "traverse" => case_traverse(name, n, true),
        "traverse_sequential" => case_traverse(name, n, false),
        "remove_random" => case_remove_random(name, n),
        "move_to_front" => case_move_to_front(name, n),
        "queue" => case_queue(name, n),
        "josephus" => case_josephus(name, n),
        "deque" => case_deque(name, n),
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
