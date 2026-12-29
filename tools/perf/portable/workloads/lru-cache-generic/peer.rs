use foldhash::fast::FixedState;
use lru::LruCache;
use std::fs::{metadata, read, File, OpenOptions};
use std::hash::Hash;
use std::io::{BufWriter, Read, Write};
use std::num::NonZeroUsize;
use std::time::Instant;

const VALUES: usize = 4096;
const HASH_SEED: u64 = 0x4c525531;

const GET: u32 = 0;
const PUT: u32 = 1;
const PEEK: u32 = 2;
const REMOVE: u32 = 3;

fn mix64(x: u64) -> u64 {
    let mut z = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn sm64(s: &mut u64) -> u64 {
    *s = s.wrapping_add(0x9e3779b97f4a7c15);
    mix64(*s)
}

fn text_keys(n: u64) -> Vec<String> {
    let kinds =
        ["dns/", "route/", "session/", "symbol/", "registry/", "store/", "keld/", "lsp/"];
    let tail = ".example.internal/v2";
    (0..n)
        .map(|i| {
            let x = mix64(i);
            format!("{}{:016x}{}", kinds[(i % 8) as usize], x, &tail[..(x % 20) as usize])
        })
        .collect()
}

fn word_values() -> Vec<u64> {
    (0..VALUES as u64).map(|i| mix64(i ^ 0x76616c7565)).collect()
}

fn byte_values() -> Vec<Vec<u8>> {
    word_values()
        .into_iter()
        .map(|seed| {
            let n = 32 + (seed % 481) as usize;
            let mut rng = seed;
            let mut body = Vec::with_capacity(n);
            while body.len() < n {
                let w = sm64(&mut rng).to_le_bytes();
                body.extend_from_slice(&w[..(n - body.len()).min(8)]);
            }
            body
        })
        .collect()
}

trait Item: Clone {
    fn word(&self) -> u64;
    fn put(&self, out: &mut dyn Write);
}

impl Item for u64 {
    #[inline]
    fn word(&self) -> u64 {
        *self
    }
    fn put(&self, out: &mut dyn Write) {
        out.write_all(&self.to_le_bytes()).unwrap();
    }
}

impl Item for Vec<u8> {
    #[inline]
    fn word(&self) -> u64 {
        u64::from_le_bytes(self[..8].try_into().unwrap()).wrapping_add(self.len() as u64)
    }
    fn put(&self, out: &mut dyn Write) {
        (self.len() as u64).put(out);
        out.write_all(self).unwrap();
    }
}

impl Item for String {
    fn word(&self) -> u64 {
        self.len() as u64
    }
    fn put(&self, out: &mut dyn Write) {
        (self.len() as u64).put(out);
        out.write_all(self.as_bytes()).unwrap();
    }
}

#[derive(Default)]
struct Tally {
    hits: u64,
    displaced: u64,
    removed: u64,
    popped: u64,
    sum: u64,
}

// Applies the whole trace to a fresh cache and drops it, with everything it still holds.
#[inline(never)]
fn drive<K: Item + Hash + Eq, V: Item>(
    ops: &[u32],
    keys: &[K],
    values: &[V],
    cap: NonZeroUsize,
) -> Tally {
    let mut c: LruCache<K, V, FixedState> =
        LruCache::with_hasher(cap, FixedState::with_seed(HASH_SEED));
    let mut t = Tally::default();
    for (i, &op) in ops.iter().enumerate() {
        let id = (op >> 3) as usize;
        match op & 7 {
            GET => {
                if let Some(v) = c.get(&keys[id]) {
                    t.hits += 1;
                    t.sum = t.sum.wrapping_add(v.word());
                }
            }
            PUT => {
                if let Some((_, v)) = c.push(keys[id].clone(), values[i % VALUES].clone()) {
                    t.displaced += 1;
                    t.sum = t.sum.wrapping_add(v.word());
                }
            }
            PEEK => {
                if let Some(v) = c.peek(&keys[id]) {
                    t.hits += 1;
                    t.sum = t.sum.wrapping_add(v.word());
                }
            }
            REMOVE => {
                if let Some(v) = c.pop(&keys[id]) {
                    t.removed += 1;
                    t.sum = t.sum.wrapping_add(v.word());
                }
            }
            _ => {
                if let Some((_, v)) = c.pop_lru() {
                    t.popped += 1;
                    t.sum = t.sum.wrapping_add(v.word());
                }
            }
        }
    }
    drop(c);
    t
}

// Writes every outcome, the counters and the final entries from most to least recently used.
// lru-rs has no capacity of zero, so `None` stands for one here and refuses every entry.
fn record<K: Item + Hash + Eq, V: Item>(ops: &[u32], keys: &[K], values: &[V], cap: usize) {
    let mut out = BufWriter::with_capacity(1 << 20, std::io::stdout().lock());
    let mut cache: Option<LruCache<K, V, FixedState>> = NonZeroUsize::new(cap)
        .map(|n| LruCache::with_hasher(n, FixedState::with_seed(HASH_SEED)));
    let mut n = [0u64; 10];
    for (i, &op) in ops.iter().enumerate() {
        let id = (op >> 3) as usize;
        let kind = match op & 7 {
            GET | PEEK => {
                let found = match cache.as_mut() {
                    Some(c) if op & 7 == GET => c.get(&keys[id]),
                    Some(c) => c.peek(&keys[id]),
                    None => None,
                };
                out.write_all(&[found.is_some() as u8]).unwrap();
                if let Some(v) = found {
                    v.put(&mut out);
                }
                found.is_some() as usize
            }
            PUT => {
                let (key, value) = (keys[id].clone(), values[i % VALUES].clone());
                let (kind, back) = match cache.as_mut() {
                    None => (5, Some((key, value))),
                    Some(c) => {
                        let had = c.contains(&key);
                        match c.push(key, value) {
                            None => (2, None),
                            Some(old) => (if had { 3 } else { 4 }, Some(old)),
                        }
                    }
                };
                out.write_all(&[kind as u8]).unwrap();
                if let Some((k, v)) = back {
                    if kind == 3 {
                        assert!(k == keys[id]);
                    } else {
                        k.put(&mut out);
                    }
                    v.put(&mut out);
                }
                kind
            }
            REMOVE => match cache.as_mut().and_then(|c| c.pop(&keys[id])) {
                Some(v) => {
                    out.write_all(&[6]).unwrap();
                    v.put(&mut out);
                    6
                }
                None => {
                    out.write_all(&[7]).unwrap();
                    7
                }
            },
            _ => match cache.as_mut().and_then(|c| c.pop_lru()) {
                Some((k, v)) => {
                    out.write_all(&[8]).unwrap();
                    k.put(&mut out);
                    v.put(&mut out);
                    8
                }
                None => {
                    out.write_all(&[9]).unwrap();
                    9
                }
            },
        };
        n[kind] += 1;
        assert!(cache.as_ref().map_or(0, |c| c.len()) <= cap);
    }
    for count in n {
        count.put(&mut out);
    }
    (cache.as_ref().map_or(0, |c| c.len()) as u64).put(&mut out);
    for (k, v) in cache.iter().flat_map(|c| c.iter()) {
        k.put(&mut out);
        v.put(&mut out);
    }
    out.flush().unwrap();
}

fn perf_ctl(dir: Option<&String>, command: &str) {
    let Some(dir) = dir.filter(|d| metadata(format!("{d}/perf.ctl")).is_ok()) else { return };
    let mut ctl = OpenOptions::new().write(true).open(format!("{dir}/perf.ctl")).unwrap();
    ctl.write_all(command.as_bytes()).unwrap();
    drop(ctl);
    let mut got = [0u8; 5];
    File::open(format!("{dir}/perf.ack")).unwrap().read_exact(&mut got).unwrap();
    assert!(&got == b"ack\n\0");
}

fn timed<K: Item + Hash + Eq, V: Item>(
    ops: &[u32],
    keys: &[K],
    values: &[V],
    cap: usize,
    passes: u64,
    dir: Option<&String>,
) -> (Tally, u128) {
    let cap = NonZeroUsize::new(cap).unwrap();
    let mut t = Tally::default();
    perf_ctl(dir, "enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        t = drive(ops, keys, values, cap);
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(dir, "disable\n");
    (t, ns)
}

// log|run u64-u64|string-u64|string-bytes TRACE SLOTS CAPACITY [PASSES COUNTERS]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (mode, pair) = (args[1].as_str(), args[2].as_str());
    let raw = read(format!("{}.trace", args[3])).unwrap();
    let ops: Vec<u32> =
        raw.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let n = args[4].parse::<u64>().unwrap() * 16;
    let cap: usize = args[5].parse().unwrap();
    let numbers = word_values();
    let words = || (0..n).map(mix64).collect::<Vec<u64>>();
    if mode == "log" {
        match pair {
            "u64-u64" => record(&ops, &words(), &numbers, cap),
            "string-u64" => record(&ops, &text_keys(n), &numbers, cap),
            "string-bytes" => record(&ops, &text_keys(n), &byte_values(), cap),
            _ => panic!("unknown pair {pair}"),
        }
        return;
    }
    assert!(mode == "run");
    let passes: u64 = args[6].parse().unwrap();
    let dir = args.get(7);
    let (t, ns) = match pair {
        "u64-u64" => timed(&ops, &words(), &numbers, cap, passes, dir),
        "string-u64" => timed(&ops, &text_keys(n), &numbers, cap, passes, dir),
        "string-bytes" => timed(&ops, &text_keys(n), &byte_values(), cap, passes, dir),
        _ => panic!("unknown pair {pair}"),
    };
    println!(
        "{{\"pair\":\"{pair}\",\"ops\":{},\"hits\":{},\"displaced\":{},\"removed\":{},\"popped\":{},\"sum\":\"{:016x}\",\"kernel_ns\":{ns}}}",
        ops.len() as u64 * passes, t.hits, t.displaced, t.removed, t.popped, t.sum
    );
}
