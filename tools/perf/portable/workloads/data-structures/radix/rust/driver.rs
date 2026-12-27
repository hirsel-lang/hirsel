// Radix tree benchmark driver (Rust). A case-by-case port of the canonical
// driver, lang/cpp/driver.cpp; it must produce identical "checksum" and
// "verify" values for a correct radix tree.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"get_hit","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload keys and arrays and, if needed,
//                      the tree
//   timed   (timed)    a tight loop of tree operations; results are combined
//                      into "checksum" (wrapping u64 arithmetic). A few cases
//                      run it in several rounds and add the times up; the
//                      work between rounds is untimed
//   verify  (untimed)  inspect the tree; results are hashed into "verify"
//
// The timed loops only read precomputed arrays and combine what the tree
// returns; they never compute a workload value from a returned value.
//
// Keys are byte strings. All the keys of a workload live in one contiguous
// byte buffer with an array of offsets (struct KeyList), built in setup; the
// tree receives each key as a slice (&[u8]) into that buffer and must copy
// whatever it keeps.
//
// All u64 arithmetic that may overflow in the C++ driver (where unsigned
// overflow wraps) uses the explicit wrapping_* methods here.

#![allow(dead_code)] // the solution may define helpers the driver never calls

mod radix;

use radix::RadixTree;
use std::io::Write;
use std::process;
use std::sync::OnceLock;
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

// The value first stored for workload key i (any i64, also negative).
#[inline(always)]
fn val_at(i: u64) -> i64 {
    mix64(i ^ 0x5DEECE66D) as i64
}

// Order-sensitive hash step (FNV-1a over 64-bit words).
const FOLD_INIT: u64 = 0xCBF29CE484222325;
#[inline(always)]
fn fold(h: &mut u64, x: u64) {
    *h = (*h ^ x).wrapping_mul(0x100000001B3);
}

#[inline(always)]
fn b2u(b: bool) -> u64 {
    if b { 1 } else { 0 }
}

fn fail(case_name: &str, n: u64, msg: &str) -> ! {
    eprintln!("FAIL {} n={}: {}", case_name, n, msg);
    process::exit(1);
}

// ------------------------------------------------------------ workload keys
//
// Workload key i (any u64 i) is a path of '/'-separated segments with an
// optional decimal tail, built from the digits of i:
//
//   d0 = i % 16, r = i / 16       d0 picks the first segment
//   m  = d0 % 4                   number of further segments (0 to 3)
//   bin = d0 == 3 || d0 == 14     binary keys (2 of the 16 groups)
//   key = SEG[bin][0][d0]
//   for level = 1 .. m:  key += '/' + SEG[bin][level][r % 32];  r /= 32
//   if r > 0:            key += '/' + decimal(r)
//
// decimal(r) is r in ASCII decimal digits, most significant first, with no
// leading zeros. SEG[bin][level][d] (level 0: d < 16; levels 1-3: d < 32) is
// a segment of 2 to 8 bytes made by make_segments() below: its first two
// "letters" are d >> 3 and d & 7, the rest are pseudo-random letters 0..25;
// text segments write letter x as the byte 'a' + x, binary segments as x / 2
// for even x and 255 - x / 2 for odd x (bytes 0x00-0x0C and 0xF3-0xFF).
//
// So keys share long prefixes at several depths (the same 16 first segments,
// the same 32 segments at each further level), vary from 2 to about 40
// bytes, and many are proper prefixes of others: the key with r == 0 ends
// where the keys of the same path with a tail begin, and the tail "/12" is a
// prefix of "/123". One key in eight is binary and starts with 0x00 or 0xFF.
//
// Distinct i give distinct keys: segments contain neither '/' nor digits,
// the two letters at the start of a segment identify its d, d0 fixes m and
// bin, and the tail (if any) gives r.
//
// No workload key contains '.', '~' or '!', and no tail is "0"; the driver
// uses this to make keys that are certainly absent.

type Segs = Vec<Vec<Vec<Vec<u8>>>>; // [bin][level][d]

static SEG: OnceLock<Segs> = OnceLock::new();

fn make_segments() {
    let mut segs: Segs = Vec::new();
    for bin in 0..2u64 {
        let mut by_level = Vec::new();
        for level in 0..4u64 {
            let count = if level == 0 { 16 } else { 32 };
            let mut by_d = Vec::new();
            for d in 0..count as u64 {
                let r = rnd(100 + level, d);
                let len = 2 + r % 7;
                let mut s = Vec::new();
                for k in 0..len {
                    let x = if k == 0 {
                        d >> 3
                    } else if k == 1 {
                        d & 7
                    } else {
                        (r >> (5 * k + 3)) % 26
                    };
                    let b: u8 = if bin == 1 {
                        (if x % 2 == 0 { x / 2 } else { 255 - x / 2 }) as u8
                    } else {
                        (b'a' as u64 + x) as u8
                    };
                    s.push(b);
                }
                by_d.push(s);
            }
            by_level.push(by_d);
        }
        segs.push(by_level);
    }
    let _ = SEG.set(segs);
}

#[inline]
fn seg(bin: u64, level: u64, d: u64) -> &'static [u8] {
    &SEG.get().expect("make_segments() runs first")[bin as usize][level as usize][d as usize]
}

// Append v in decimal (no leading zeros; "0" for 0).
fn append_decimal(out: &mut Vec<u8>, mut v: u64) {
    let mut digits = [0u8; 20];
    let mut c = 0;
    loop {
        digits[c] = b'0' + (v % 10) as u8;
        c += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    while c > 0 {
        c -= 1;
        out.push(digits[c]);
    }
}

// Append workload key i.
fn append_key(out: &mut Vec<u8>, i: u64) {
    let d0 = i % 16;
    let mut r = i / 16;
    let m = d0 % 4;
    let bin = if d0 == 3 || d0 == 14 { 1 } else { 0 };
    out.extend_from_slice(seg(bin, 0, d0));
    for level in 1..=m {
        out.push(b'/');
        out.extend_from_slice(seg(bin, level, r % 32));
        r /= 32;
    }
    if r > 0 {
        out.push(b'/');
        append_decimal(out, r);
    }
}

// Many keys in one contiguous buffer: key j is bytes[off[j] .. off[j + 1]).
// Append a key's bytes to `bytes`, then call close().
struct KeyList {
    bytes: Vec<u8>,
    off: Vec<usize>,
}

impl KeyList {
    fn new() -> KeyList {
        KeyList { bytes: Vec::new(), off: vec![0] }
    }
    fn close(&mut self) {
        self.off.push(self.bytes.len());
    }
    fn count(&self) -> u64 {
        (self.off.len() - 1) as u64
    }
    // Length of the key being built.
    fn last_len(&self) -> u64 {
        (self.bytes.len() - *self.off.last().unwrap()) as u64
    }
    #[inline(always)]
    fn key(&self, j: u64) -> &[u8] {
        let j = j as usize;
        &self.bytes[self.off[j]..self.off[j + 1]]
    }
}

// Workload keys 0 .. count-1.
fn workload_keys(count: u64) -> KeyList {
    let mut kl = KeyList::new();
    for i in 0..count {
        append_key(&mut kl.bytes, i);
        kl.close();
    }
    kl
}

// Insert keys[i] with val_at(i) for every i, in index order (untimed setup).
fn fill(t: &mut RadixTree, keys: &KeyList) {
    for i in 0..keys.count() {
        t.insert(keys.key(i), val_at(i));
    }
}

// A pseudo-random permutation of 0 .. n-1 (Fisher-Yates driven by `salt`).
fn permutation(n: u64, salt: u64) -> Vec<u64> {
    let mut p: Vec<u64> = (0..n).collect();
    let mut i = n;
    while i > 1 {
        let j = rnd(salt, i) % i;
        p.swap((i - 1) as usize, j as usize);
        i -= 1;
    }
    p
}

// --------------------------------------------------------------- checking

fn repeat_byte(b: u8, count: u64) -> Vec<u8> {
    vec![b; count as usize]
}

// node_count() and height() must be possible for a compressed trie of len
// keys: it has the root plus at most 2 * len - 1 further nodes, at least one
// node per key, and every edge consumes at least one byte of a key of at
// most 255 bytes, and at least one key below each step.
fn check_shape(case_name: &str, n: u64, len: u64, nodes: u64, height: u64) {
    let lo = len.max(1);
    let hi = (2 * len).max(1);
    if nodes < lo || nodes > hi {
        fail(
            case_name,
            n,
            &format!(
                "node_count() = {} is impossible for a compressed trie of {} keys (it must lie between {} and {})",
                nodes, len, lo, hi
            ),
        );
    }
    if height > len || height > 255 {
        fail(
            case_name,
            n,
            &format!(
                "height() = {} is impossible for a compressed trie of {} keys of at most 255 bytes",
                height, len
            ),
        );
    }
}

fn expect(case_name: &str, n: u64, ok: bool, what: &str) {
    if !ok {
        fail(case_name, n, &format!("small tree: {}", what));
    }
}

fn expect_shape(case_name: &str, n: u64, s: &RadixTree, len: u64, nodes: u64, height: u64, after: &str) {
    let where_ = format!(" after {}", after);
    expect(
        case_name,
        n,
        s.len() as u64 == len,
        &format!("len() = {}, expected {}{}", s.len(), len, where_),
    );
    expect(
        case_name,
        n,
        s.node_count() as u64 == nodes,
        &format!("node_count() = {}, expected {}{}", s.node_count(), nodes, where_),
    );
    expect(
        case_name,
        n,
        s.height() as u64 == height,
        &format!("height() = {}, expected {}{}", s.height(), height, where_),
    );
}

const WORDS: [&str; 7] = ["romane", "romanus", "romulus", "rubens", "ruber", "rubicon", "rubicundus"];

// A small tree with known shape, built and taken apart again: checks
// node_count() and height() exactly against the definition in the
// specification, including the splits and merges.
fn check_small_tree(case_name: &str, n: u64) -> u64 {
    let mut h = FOLD_INIT;
    let mut s = RadixTree::new();
    let e: &[u8] = &[];
    let mut out = [0i64; 16];
    expect_shape(case_name, n, &s, 0, 1, 0, "new()");
    expect(case_name, n, s.get(e).is_none(), "get(\"\") on an empty tree found a value");
    expect(case_name, n, s.prefix_count(e) == 0, "prefix_count(\"\") on an empty tree");
    expect(case_name, n, s.prefix_values(e, &mut out[..16]) == 0, "prefix_values(\"\") on an empty tree");
    expect(case_name, n, s.longest_prefix(b"rom").is_none(), "longest_prefix on an empty tree found a key");
    expect(case_name, n, !s.remove(b"rom"), "remove on an empty tree");

    for (j, w) in WORDS.iter().enumerate() {
        let ok = s.insert(w.as_bytes(), j as i64 + 1);
        expect(case_name, n, ok, &format!("insert(\"{}\") of a new key returned false", w));
    }
    // root, r, rom, roman, romane, romanus, romulus, rub, rube, rubens,
    // ruber, rubic, rubicon, rubicundus
    expect_shape(case_name, n, &s, 7, 14, 4, "inserting romane romanus romulus rubens ruber rubicon rubicundus");
    s.insert(b"rom", 10); // a key at an existing branching node
    expect_shape(case_name, n, &s, 8, 14, 4, "inserting rom");
    s.insert(b"ro", 11); // splits the edge r -> rom
    expect_shape(case_name, n, &s, 9, 15, 5, "inserting ro");
    let ok = s.insert(b"ro", 12);
    expect(case_name, n, !ok, "insert(\"ro\") of a present key returned true");

    let mut mt = s.longest_prefix(b"romanesque");
    expect(
        case_name,
        n,
        mt == Some((6, 1)),
        "longest_prefix(\"romanesque\") should be romane (length 6, value 1)",
    );
    mt = s.longest_prefix(b"romb");
    expect(case_name, n, mt == Some((3, 10)), "longest_prefix(\"romb\") should be rom (length 3, value 10)");
    mt = s.longest_prefix(b"r");
    expect(case_name, n, mt.is_none(), "longest_prefix(\"r\") should be absent");
    expect(case_name, n, s.prefix_count(b"rom") == 4, "prefix_count(\"rom\") != 4");
    expect(case_name, n, s.prefix_count(b"ru") == 4, "prefix_count(\"ru\") != 4");
    expect(case_name, n, s.prefix_count(b"rubi") == 2, "prefix_count(\"rubi\") != 2");
    expect(case_name, n, s.prefix_count(b"romanes") == 0, "prefix_count(\"romanes\") != 0");
    expect(case_name, n, s.prefix_count(e) == 9, "prefix_count(\"\") != 9");
    let c = s.prefix_values(b"r", &mut out[..16]) as u64;
    expect(case_name, n, c == 9, "prefix_values(\"r\", limit 16) did not return 9 values");
    // ro rom romane romanus romulus rubens ruber rubicon rubicundus
    let order: [i64; 9] = [12, 10, 1, 2, 3, 4, 5, 6, 7];
    for x in 0..9 {
        expect(case_name, n, out[x] == order[x], "prefix_values(\"r\") did not return the values in key order");
    }
    let c = s.prefix_values(b"rub", &mut out[..3]) as u64;
    expect(
        case_name,
        n,
        c == 3 && out[0] == 4 && out[1] == 5 && out[2] == 6,
        "prefix_values(\"rub\", limit 3) should be the values of rubens ruber rubicon",
    );
    expect(case_name, n, s.prefix_values(b"rub", &mut out[..0]) == 0, "prefix_values with limit 0 returned values");

    let ok = s.remove(b"romulus");
    expect(case_name, n, ok, "remove(\"romulus\") returned false");
    expect_shape(case_name, n, &s, 8, 14, 5, "removing romulus");
    s.remove(b"rom"); // rom is left with one child: merged
    expect_shape(case_name, n, &s, 7, 13, 4, "removing rom");
    s.remove(b"ro"); // ro is left with one child: merged
    expect_shape(case_name, n, &s, 6, 12, 4, "removing ro");
    s.remove(b"ruber");
    expect_shape(case_name, n, &s, 5, 10, 4, "removing ruber");
    s.remove(b"romane");
    expect_shape(case_name, n, &s, 4, 8, 4, "removing romane");
    s.remove(b"romanus"); // r is left with one child: merged
    expect_shape(case_name, n, &s, 3, 6, 3, "removing romanus");
    let ok = s.remove(b"romanus");
    expect(case_name, n, !ok, "remove(\"romanus\") of an absent key returned true");
    let ok = s.remove(b"rub");
    expect(case_name, n, !ok, "remove(\"rub\") of a key that is only a branching point returned true");
    s.remove(b"rubens");
    expect_shape(case_name, n, &s, 2, 4, 2, "removing rubens");
    s.remove(b"rubicon");
    expect_shape(case_name, n, &s, 1, 2, 1, "removing rubicon");
    mt = s.longest_prefix(b"rubicundusx");
    expect(
        case_name,
        n,
        mt == Some((10, 7)),
        "longest_prefix(\"rubicundusx\") should be rubicundus (length 10, value 7)",
    );
    s.remove(b"rubicundus");
    expect_shape(case_name, n, &s, 0, 1, 0, "removing every key");

    // The empty key lives at the root.
    let ok = s.insert(e, I64_MIN);
    expect(case_name, n, ok, "insert(\"\") of a new key returned false");
    expect_shape(case_name, n, &s, 1, 1, 0, "inserting the empty key into an empty tree");
    s.insert(b"a", I64_MAX);
    expect_shape(case_name, n, &s, 2, 2, 1, "inserting \"\" and \"a\"");
    mt = s.longest_prefix(b"b");
    expect(case_name, n, mt == Some((0, I64_MIN)), "longest_prefix(\"b\") should be the empty key");
    s.remove(e);
    expect_shape(case_name, n, &s, 1, 2, 1, "removing the empty key from {\"\", \"a\"}");
    let v = s.get(b"a");
    expect(case_name, n, v == Some(I64_MAX), "get(\"a\") lost its value");
    fold(&mut h, s.len() as u64);
    h
}

// Keys inserted during verification. None of them is a workload key.
fn special_keys() -> Vec<Vec<u8>> {
    let mut ks = Vec::new();
    ks.push(repeat_byte(0x00, 1));
    ks.push(repeat_byte(0xFF, 1));
    ks.push(repeat_byte(0x00, 64));
    ks.push(repeat_byte(0x00, 255));
    ks.push(repeat_byte(0xFF, 255));
    let mut alt = Vec::new();
    for x in 0..32u64 {
        alt.push(if x % 2 == 0 { 0x00 } else { 0xFF });
    }
    ks.push(alt);
    let mut ext = Vec::new(); // a workload key extended by a 0x00 byte
    append_key(&mut ext, 0);
    ext.push(0x00);
    ks.push(ext);
    let mut one = Vec::new(); // the first byte of a workload key alone
    append_key(&mut one, 0);
    one.truncate(1);
    ks.push(one);
    ks
}

const SPECIAL_VALS: [i64; 8] = [I64_MIN, I64_MAX, -1, 0, 1, I64_MIN + 1, 42, -42];

fn fold_match(h: &mut u64, mt: Option<(usize, i64)>) {
    fold(h, b2u(mt.is_some()));
    fold(h, mt.map_or(0, |m| m.0 as u64));
    fold(h, mt.map_or(0, |m| m.1 as u64));
}

// Hash the observable state of the tree: its length and shape, every value
// in key order, point lookups and prefix queries; then insert and remove
// special keys (the empty key, long runs of 0x00 and 0xFF bytes, extreme
// values) and check that the shape returns to what it was; check that the
// tree copies its keys; and check a small tree of known shape. The tree is
// left with the keys it had.
fn verify_full(case_name: &str, n: u64, t: &mut RadixTree) -> u64 {
    let mut h = FOLD_INIT;
    let len = t.len() as u64;
    fold(&mut h, len);
    let nodes0 = t.node_count() as u64;
    let height0 = t.height() as u64;
    check_shape(case_name, n, len, nodes0, height0);
    fold(&mut h, nodes0);
    fold(&mut h, height0);

    // Every value, in key order.
    let e: &[u8] = &[];
    let mut all = vec![0i64; (len + 1) as usize];
    let mut c = t.prefix_values(e, &mut all) as u64;
    if c != len {
        fail(case_name, n, &format!("prefix_values(\"\") returned {} values but len() = {}", c, len));
    }
    for x in 0..c as usize {
        fold(&mut h, all[x] as u64);
    }
    let pc = t.prefix_count(e) as u64;
    if pc != len {
        fail(case_name, n, &format!("prefix_count(\"\") = {} but len() = {}", pc, len));
    }

    // Point lookups and prefix queries around workload keys.
    let mut out = vec![0i64; 4097];
    for j in 0..64u64 {
        let mut k = Vec::new();
        append_key(&mut k, rnd(101, j) % (2 * n));
        let v = t.get(&k);
        fold(&mut h, b2u(v.is_some()));
        fold(&mut h, v.map_or(0, |x| x as u64));

        let mut q = k.clone();
        q.push(b'/');
        append_decimal(&mut q, rnd(102, j) % 1000);
        fold_match(&mut h, t.longest_prefix(&q));

        let mut p = k.clone();
        p.truncate((rnd(103, j) % (k.len() as u64 + 1)) as usize);
        let cnt = t.prefix_count(&p) as u64;
        fold(&mut h, cnt);
        let mut got = t.prefix_values(&p, &mut out[..16]) as u64;
        if got != cnt.min(16) {
            fail(
                case_name,
                n,
                &format!(
                    "prefix_values with limit 16 returned {} values for a prefix with prefix_count() = {}",
                    got, cnt
                ),
            );
        }
        for x in 0..got as usize {
            fold(&mut h, out[x] as u64);
        }
        if cnt < 4096 {
            got = t.prefix_values(&p, &mut out[..4097]) as u64;
            if got != cnt {
                fail(
                    case_name,
                    n,
                    &format!("prefix_values returned {} values for a prefix with prefix_count() = {}", got, cnt),
                );
            }
            for x in 0..got as usize {
                fold(&mut h, out[x] as u64);
            }
        }
    }

    // The empty key.
    let mut v = t.get(e);
    fold(&mut h, b2u(v.is_some()));
    let r = t.insert(e, I64_MIN);
    fold(&mut h, b2u(r));
    let r = t.insert(e, I64_MAX); // replaces the value
    fold(&mut h, b2u(r));
    v = t.get(e);
    fold(&mut h, v.map_or(0, |x| x as u64));
    let mut probe = Vec::new();
    append_key(&mut probe, n);
    probe.push(b'~');
    fold_match(&mut h, t.longest_prefix(&probe)); // at least the empty key
    fold_match(&mut h, t.longest_prefix(e));
    fold(&mut h, t.prefix_count(e) as u64);
    fold(&mut h, t.len() as u64);
    let r = t.remove(e);
    fold(&mut h, b2u(r));
    let r = t.remove(e); // already removed
    fold(&mut h, b2u(r));
    v = t.get(e);
    fold(&mut h, b2u(v.is_some()));

    // Special keys: runs of 0x00 and 0xFF up to the longest key, keys that
    // are prefixes of each other, a key that extends a workload key and a
    // one-byte key that splits an edge near the root.
    let sk = special_keys();
    for j in 0..sk.len() {
        let r = t.insert(&sk[j], SPECIAL_VALS[j]);
        fold(&mut h, b2u(r));
    }
    let len1 = t.len() as u64;
    let nodes1 = t.node_count() as u64;
    let height1 = t.height() as u64;
    check_shape(case_name, n, len1, nodes1, height1);
    fold(&mut h, len1);
    fold(&mut h, nodes1);
    fold(&mut h, height1);
    for j in 0..sk.len() {
        v = t.get(&sk[j]);
        fold(&mut h, b2u(v.is_some()));
        fold(&mut h, v.map_or(0, |x| x as u64));
    }
    fold_match(&mut h, t.longest_prefix(&repeat_byte(0x00, 255)));
    fold_match(&mut h, t.longest_prefix(&repeat_byte(0x00, 200)));
    fold_match(&mut h, t.longest_prefix(&repeat_byte(0xFF, 254)));
    let zf: [u8; 2] = [0x00, 0x01];
    fold_match(&mut h, t.longest_prefix(&zf));
    let z = repeat_byte(0x00, 1);
    let f = repeat_byte(0xFF, 1);
    fold(&mut h, t.prefix_count(&z) as u64);
    fold(&mut h, t.prefix_count(&f) as u64);
    fold(&mut h, t.prefix_count(&repeat_byte(0x00, 64)) as u64);
    fold(&mut h, t.prefix_count(&repeat_byte(0x00, 65)) as u64);
    c = t.prefix_values(&z, &mut out[..8]) as u64;
    fold(&mut h, c);
    for x in 0..c as usize {
        fold(&mut h, out[x] as u64);
    }
    c = t.prefix_values(&f, &mut out[..8]) as u64;
    fold(&mut h, c);
    for x in 0..c as usize {
        fold(&mut h, out[x] as u64);
    }
    for j in 0..sk.len() {
        let r = t.insert(&sk[j], j as i64);
        fold(&mut h, b2u(r));
    }
    for j in 0..sk.len() {
        let r = t.remove(&sk[j]);
        fold(&mut h, b2u(r));
    }
    for j in 0..sk.len() {
        let r = t.remove(&sk[j]);
        fold(&mut h, b2u(r));
    }
    let len2 = t.len() as u64;
    let nodes2 = t.node_count() as u64;
    let height2 = t.height() as u64;
    if len2 != len || nodes2 != nodes0 || height2 != height0 {
        fail(
            case_name,
            n,
            &format!(
                "after inserting and removing again some keys, len() = {}, node_count() = {}, height() = {}, but they were {}, {}, {} before (removal must merge nodes back)",
                len2, nodes2, height2, len, nodes0, height0
            ),
        );
    }

    // The tree must copy the keys it keeps: the caller's buffer is reused.
    let mut buf = Vec::new();
    append_key(&mut buf, 1);
    buf.push(b'!');
    let same = buf.clone();
    let r = t.insert(&buf, 77);
    fold(&mut h, b2u(r));
    buf.fill(b'x');
    v = t.get(&same);
    if v != Some(77) {
        fail(case_name, n, "the tree does not keep its own copy of a key");
    }
    let r = t.remove(&same);
    fold(&mut h, b2u(r));

    let s = check_small_tree(case_name, n);
    fold(&mut h, s);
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
// returns, i.e. after the timer has been read and after verification.

// insert: n inserts of the workload keys in random order into an empty tree,
// which splits edges as it grows.
fn case_insert(name: &str, n: u64) -> Result {
    let keys = workload_keys(n);
    let order = permutation(n, 1);
    let vals: Vec<i64> = order.iter().map(|&i| val_at(i)).collect();
    let mut t = RadixTree::new();
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for (&i, &v) in order.iter().zip(&vals) {
        acc = acc.wrapping_add(b2u(t.insert(keys.key(i), v)));
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// get_hit: n lookups of present keys, in random order.
fn case_get_hit(name: &str, n: u64) -> Result {
    let keys = workload_keys(n);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let q: Vec<u64> = (0..n).map(|j| rnd(3, j) % n).collect();
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for &i in &q {
        if let Some(v) = t.get(keys.key(i)) {
            acc = acc.wrapping_add((v as u64).wrapping_add(1));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// get_miss: n lookups of absent keys that share long prefixes with present
// ones, on a tree of n keys. For query j, with r = rnd(4, j) and i = r % n:
//   (r >> 32) % 3 == 0: key i followed by "/0" (extends a present key)
//   (r >> 32) % 3 == 1: key i with its last byte replaced by '.'
//   (r >> 32) % 3 == 2: key n + i (the same path as key i, another tail)
fn case_get_miss(name: &str, n: u64) -> Result {
    let keys = workload_keys(n);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let mut q = KeyList::new();
    for j in 0..n {
        let r = rnd(4, j);
        let i = r % n;
        let kind = (r >> 32) % 3;
        if kind == 0 {
            append_key(&mut q.bytes, i);
            q.bytes.push(b'/');
            q.bytes.push(b'0');
        } else if kind == 1 {
            append_key(&mut q.bytes, i);
            *q.bytes.last_mut().unwrap() = b'.';
        } else {
            append_key(&mut q.bytes, n + i);
        }
        q.close();
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for j in 0..n {
        if let Some(v) = t.get(q.key(j)) {
            acc = acc.wrapping_add((v as u64).wrapping_add(1));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// longest_prefix: n longest-prefix queries on a tree of n keys.
// Query j, with r = rnd(5, j), is workload key r % (2n) (present or absent)
// followed by, depending on (r >> 40) % 4: nothing; three more digits
// (100 + (r >> 48) % 900); '/' and two digits (10 + (r >> 48) % 90); or the
// bytes 0x00 0xFF.
fn case_longest_prefix(name: &str, n: u64) -> Result {
    let keys = workload_keys(n);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let mut q = KeyList::new();
    for j in 0..n {
        let r = rnd(5, j);
        append_key(&mut q.bytes, r % (2 * n));
        let ext = (r >> 40) % 4;
        if ext == 1 {
            append_decimal(&mut q.bytes, 100 + (r >> 48) % 900);
        } else if ext == 2 {
            q.bytes.push(b'/');
            append_decimal(&mut q.bytes, 10 + (r >> 48) % 90);
        } else if ext == 3 {
            q.bytes.push(0x00);
            q.bytes.push(0xFF);
        }
        q.close();
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for j in 0..n {
        if let Some((length, value)) = t.longest_prefix(q.key(j)) {
            acc = acc.wrapping_add((value as u64).wrapping_add((length as u64) << 40));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: n, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// prefix_count: 4 passes of n counts on a tree of n keys. Prefix j, with
// r = rnd(6, j), is workload key r % n cut to (r >> 32) % (len + 1) bytes,
// so answers range from 1 key to the whole tree.
fn case_prefix_count(name: &str, n: u64) -> Result {
    let passes: u64 = 4;
    let keys = workload_keys(n);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let mut q = KeyList::new();
    for j in 0..n {
        let r = rnd(6, j);
        append_key(&mut q.bytes, r % n);
        let len = q.last_len();
        let cut = *q.off.last().unwrap() + ((r >> 32) % (len + 1)) as usize;
        q.bytes.truncate(cut);
        q.close();
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for j in 0..n {
            acc = acc.wrapping_add(t.prefix_count(q.key(j)) as u64);
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// autocomplete: 2 passes of n prefix_values queries with limit 8 on a tree of
// n keys (the first 8 completions of a typed prefix). Prefix j, with
// r = rnd(7, j), is workload key r % n cut to 1 + (r >> 32) % len bytes.
fn case_autocomplete(name: &str, n: u64) -> Result {
    let passes: u64 = 2;
    let limit: usize = 8;
    let keys = workload_keys(n);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let mut q = KeyList::new();
    for j in 0..n {
        let r = rnd(7, j);
        append_key(&mut q.bytes, r % n);
        let len = q.last_len();
        let cut = *q.off.last().unwrap() + (1 + (r >> 32) % len) as usize;
        q.bytes.truncate(cut);
        q.close();
    }
    let mut out = vec![0i64; limit];
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for j in 0..n {
            let c = t.prefix_values(q.key(j), &mut out);
            acc = acc.wrapping_add(c as u64);
            for (x, &v) in out[..c].iter().enumerate() {
                acc = acc.wrapping_add((v as u64) ^ (x as u64));
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * n, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// scan: 8 passes that read every value of large subtrees in key order with
// prefix_values (no limit): the whole tree (prefix ""), each of the 16
// subtrees of a first segment, and each of the 384 subtrees of a first and
// second segment. A pass makes 401 calls and reads about 2.75n values.
fn case_scan(name: &str, n: u64) -> Result {
    let passes: u64 = 8;
    let keys = workload_keys(n);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let mut q = KeyList::new();
    q.close(); // the empty prefix
    for d0 in 0..16u64 {
        let bin = if d0 == 3 || d0 == 14 { 1 } else { 0 };
        q.bytes.extend_from_slice(seg(bin, 0, d0));
        q.close();
    }
    for d0 in 0..16u64 {
        let bin = if d0 == 3 || d0 == 14 { 1 } else { 0 };
        if d0 % 4 == 0 {
            continue; // keys of this group have no second segment
        }
        for d1 in 0..32u64 {
            q.bytes.extend_from_slice(seg(bin, 0, d0));
            q.bytes.push(b'/');
            q.bytes.extend_from_slice(seg(bin, 1, d1));
            q.close();
        }
    }
    let count = q.count();
    let mut out = vec![0i64; n as usize];
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..passes {
        for j in 0..count {
            let c = t.prefix_values(q.key(j), &mut out);
            acc = acc.wrapping_add(c as u64);
            for (x, &v) in out[..c].iter().enumerate() {
                acc = acc.wrapping_add((v as u64) ^ (x as u64));
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: passes * count, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// remove: n removes that take all n keys out of a tree in random order,
// merging nodes all the way back to an empty tree, which must still be
// usable.
fn case_remove(name: &str, n: u64) -> Result {
    let keys = workload_keys(n);
    let order = permutation(n, 8);
    let mut t = RadixTree::new();
    fill(&mut t, &keys);
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for &i in &order {
        acc = acc.wrapping_add(b2u(t.remove(keys.key(i))));
    }
    let ns = elapsed_ns(t0);

    let mut h = verify_full(name, n, &mut t);
    let again = n.min(100); // an emptied tree must be usable again
    for i in 0..again {
        let r = t.insert(keys.key(i), val_at(i));
        fold(&mut h, b2u(r));
    }
    let v = verify_full(name, n, &mut t);
    fold(&mut h, v);
    Result { ops: n, ns, checksum: acc, verify: h }
}

const OP_GET: u8 = 0;
const OP_LONGEST: u8 = 1;
const OP_COUNT: u8 = 2;
const OP_VALUES: u8 = 3;
const OP_INSERT: u8 = 4;
const OP_REMOVE: u8 = 5;

// mixed: a read-heavy stream of n operations on a tree that starts with n
// keys, over a domain of the 2n workload keys 0 .. 2n-1, where op j has
// r = rnd(9, j), p = r % 100 and key k = (r >> 8) % (2n):
//   p < 60  get(key k)
//   p < 70  longest_prefix(key k + '/' + two digits 10 + (r >> 48) % 90)
//   p < 75  prefix_count(key k without its last byte)
//   p < 80  prefix_values(key k without its last byte, limit 4)
//   p < 90  insert(key k, value (i64)mix64(r))
//   else    remove(key k)
fn case_mixed(name: &str, n: u64) -> Result {
    let limit: usize = 4;
    let domain = 2 * n;
    let count = n;
    let keys = workload_keys(domain);
    let mut t = RadixTree::new();
    for i in 0..n {
        t.insert(keys.key(i), val_at(i));
    }
    let mut op = vec![0u8; count as usize];
    let mut a = vec![0u64; count as usize];
    let mut b = vec![0i64; count as usize];
    let mut q = KeyList::new(); // the derived keys of longest_prefix, prefix_count and prefix_values
    for j in 0..count as usize {
        let r = rnd(9, j as u64);
        let p = r % 100;
        let k = (r >> 8) % domain;
        a[j] = k;
        b[j] = 0;
        if p < 60 {
            op[j] = OP_GET;
        } else if p < 80 {
            op[j] = if p < 70 {
                OP_LONGEST
            } else if p < 75 {
                OP_COUNT
            } else {
                OP_VALUES
            };
            append_key(&mut q.bytes, k);
            if p < 70 {
                q.bytes.push(b'/');
                append_decimal(&mut q.bytes, 10 + (r >> 48) % 90);
            } else {
                q.bytes.pop();
            }
            q.close();
            a[j] = q.count() - 1; // index into q
        } else if p < 90 {
            op[j] = OP_INSERT;
            b[j] = mix64(r) as i64;
        } else {
            op[j] = OP_REMOVE;
        }
    }
    let mut out = vec![0i64; limit];
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for ((&o, &x), &y) in op.iter().zip(&a).zip(&b) {
        match o {
            OP_GET => {
                if let Some(v) = t.get(keys.key(x)) {
                    acc = acc.wrapping_add((v as u64).wrapping_add(1));
                }
            }
            OP_LONGEST => {
                if let Some((length, value)) = t.longest_prefix(q.key(x)) {
                    acc = acc.wrapping_add((value as u64).wrapping_add((length as u64) << 40));
                }
            }
            OP_COUNT => {
                acc = acc.wrapping_add(t.prefix_count(q.key(x)) as u64);
            }
            OP_VALUES => {
                let c = t.prefix_values(q.key(x), &mut out);
                acc = acc.wrapping_add(c as u64);
                for (i, &v) in out[..c].iter().enumerate() {
                    acc = acc.wrapping_add((v as u64) ^ (i as u64));
                }
            }
            OP_INSERT => {
                acc = acc.wrapping_add(b2u(t.insert(keys.key(x), y)));
            }
            _ => {
                acc = acc.wrapping_add(b2u(t.remove(keys.key(x))));
            }
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// churn: 3n inserts and removes on a small tree that stays inside the CPU
// caches. The domain is the workload keys 0 .. D-1 with D = 2 * min(n, 16384);
// the tree starts with keys 0 .. D/2 - 1. Op j, with r = rnd(10, j), works on
// key (r >> 1) % D: an insert with value (i64)mix64(r) if r is odd, else a
// remove. Inserts of absent keys split edges, removes merge nodes again.
fn case_churn(name: &str, n: u64) -> Result {
    let domain = 2 * n.min(16384);
    let count = 3 * n;
    let keys = workload_keys(domain);
    let mut t = RadixTree::new();
    for i in 0..domain / 2 {
        t.insert(keys.key(i), val_at(i));
    }
    let mut op = vec![0u8; count as usize];
    let mut a = vec![0u64; count as usize];
    let mut b = vec![0i64; count as usize];
    for j in 0..count as usize {
        let r = rnd(10, j as u64);
        a[j] = (r >> 1) % domain;
        if r & 1 != 0 {
            op[j] = OP_INSERT;
            b[j] = mix64(r) as i64;
        } else {
            op[j] = OP_REMOVE;
            b[j] = 0;
        }
    }
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for ((&o, &x), &y) in op.iter().zip(&a).zip(&b) {
        if o == OP_INSERT {
            acc = acc.wrapping_add(b2u(t.insert(keys.key(x), y)));
        } else {
            acc = acc.wrapping_add(b2u(t.remove(keys.key(x))));
        }
    }
    let ns = elapsed_ns(t0);
    Result { ops: count, ns, checksum: acc, verify: verify_full(name, n, &mut t) }
}

// ------------------------------------------------------------------- main

const CASES: [&str; 10] = [
    "insert",
    "get_hit",
    "get_miss",
    "longest_prefix",
    "prefix_count",
    "autocomplete",
    "scan",
    "remove",
    "mixed",
    "churn",
];

fn run_case(name: &str, n: u64) -> Result {
    match name {
        "insert" => case_insert(name, n),
        "get_hit" => case_get_hit(name, n),
        "get_miss" => case_get_miss(name, n),
        "longest_prefix" => case_longest_prefix(name, n),
        "prefix_count" => case_prefix_count(name, n),
        "autocomplete" => case_autocomplete(name, n),
        "scan" => case_scan(name, n),
        "remove" => case_remove(name, n),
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
    make_segments();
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
