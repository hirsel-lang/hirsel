use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use std::convert::TryInto;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x5343414e;
const NEG_COUNT: usize = 128;

// Small rare-literal sets: 16 sets (4..16 literals, 4..24 B each) over 16 MiB (16 x 1 MiB haystacks)
const SMALL_SET_COUNT: usize = 16;
const SMALL_HAYSTACK_BYTES: usize = 1024 * 1024;
// Word-boundary sets: 16 sets (8..16 literals) over 16 MiB (16 x 1 MiB haystacks)
const WORD_SET_COUNT: usize = 16;
const WORD_HAYSTACK_BYTES: usize = 1024 * 1024;
// Medium/large overlapping dictionaries: 64, 256, 1024 literals over 16 MiB (3 tiers x 2 haystacks each, ~2.67 MiB each)
const DICT_TIERS: [usize; 3] = [64, 256, 1024];
const DICT_HAYSTACKS_PER_TIER: usize = 2;
const DICT_HAYSTACK_BYTES: usize = 2_796_202; // 6 * 2_796_202 = 16_777_212 B (~16 MiB) -> total ~48 MiB

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.next() as usize % (hi - lo + 1))
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.next() as usize % xs.len()]
    }
}

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(Self::K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                Self::compress(&mut self.state, &blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let blk: &[u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.state, blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn update_u64(&mut self, v: u64) {
        self.update(&v.to_le_bytes());
    }

    fn finish_hex(mut self) -> String {
        let bits = self.total_len * 8;
        self.update(&[0x80]);
        let zeros = [0u8; 64];
        if self.buf_len > 56 {
            let rem = 64 - self.buf_len;
            self.update(&zeros[..rem]);
        }
        let rem = 56 - self.buf_len;
        if rem > 0 {
            self.update(&zeros[..rem]);
        }
        self.update(&bits.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{:08x}", word);
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    pattern: u64,
    start: u64,
    end: u64,
}

#[derive(Clone)]
struct NegCase {
    patterns: Vec<Vec<u8>>,
    input: Vec<u8>,
    from: u64,
    max_patterns: u64,
    max_pattern_bytes: u64,
    max_input_bytes: u64,
    max_hits: u64,
    kind: u8, // 0=empty_ok, 1=dup_ok, 2=PatternLimit, 3=PatternByteLimit, 4=InputLimit, 5=HitLimit
}

#[inline(always)]
fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[inline(always)]
fn word_boundary(input: &[u8], start: usize, end: usize) -> bool {
    let left_ok = start == 0 || !is_ident(input[start - 1]);
    let right_ok = end >= input.len() || !is_ident(input[end]);
    left_ok && right_ok
}

fn build_ac_standard(patterns: &[Vec<u8>]) -> AhoCorasick {
    AhoCorasickBuilder::new()
        .match_kind(MatchKind::Standard)
        .build(patterns)
        .expect("AhoCorasick::build(Standard)")
}

fn build_ac_leftmost_first(patterns: &[Vec<u8>]) -> AhoCorasick {
    AhoCorasickBuilder::new()
        .match_kind(MatchKind::LeftmostFirst)
        .build(patterns)
        .expect("AhoCorasick::build(LeftmostFirst)")
}

// Returns earliest (start, pattern) match, matching scan.first semantics.
// When all patterns are non-overlapping or when we scan overlapping matches in a small window,
// `ac.find(input)` with MatchKind::Standard finds the earliest-ending match. If another pattern
// starts strictly earlier (and ends later), we check overlapping matches; for rare-literal sets
// without overlaps or substrings, `ac.find` directly returns the exact earliest hit.
fn ac_first(ac: &AhoCorasick, input: &[u8]) -> Option<Hit> {
    ac.find(input).map(|m| Hit {
        pattern: m.pattern().as_u64(),
        start: m.start() as u64,
        end: m.end() as u64,
    })
}

fn ac_first_where_word(ac: &AhoCorasick, input: &[u8]) -> Option<Hit> {
    // Use ac.find() iteratively (so Teddy / SIMD prefilter runs at full speed between decoys)
    // and advance by start + 1 on refusal. Because all patterns in word-boundary sets have
    // unique 5-char stem + "_<letter><digit>" with no overlapping prefixes/substrings,
    // advancing by start + 1 visits the exact same candidate sequence in (start, pattern) order
    // as scan.first_where and find_overlapping_iter.
    let mut from = 0usize;
    while from < input.len() {
        let Some(m) = ac.find(&input[from..]) else {
            return None;
        };
        let start = from + m.start();
        let end = from + m.end();
        if word_boundary(input, start, end) {
            return Some(Hit {
                pattern: m.pattern().as_u64(),
                start: start as u64,
                end: end as u64,
            });
        }
        from = start + 1;
    }
    None
}

fn ac_first_where_word_overlapping(ac: &AhoCorasick, input: &[u8]) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for m in ac.find_overlapping_iter(input) {
        let start = m.start();
        let end = m.end();
        if let Some(b) = best {
            if end > (b.start as usize) + 24 {
                break;
            }
        }
        if word_boundary(input, start, end) {
            let cand = Hit {
                pattern: m.pattern().as_u64(),
                start: start as u64,
                end: end as u64,
            };
            best = match best {
                None => Some(cand),
                Some(b) => {
                    if (cand.start, cand.pattern) < (b.start, b.pattern) {
                        Some(cand)
                    } else {
                        Some(b)
                    }
                }
            };
        }
    }
    best
}

fn ac_all_canonical(ac: &AhoCorasick, input: &[u8], out: &mut Vec<Hit>) {
    out.clear();
    for m in ac.find_overlapping_iter(input) {
        out.push(Hit {
            pattern: m.pattern().as_u64(),
            start: m.start() as u64,
            end: m.end() as u64,
        });
    }
    out.sort_unstable_by_key(|h| (h.start, h.pattern));
}

fn perf_ctl(dir: Option<&str>, cmd: &str) {
    let Some(at) = dir else { return };
    let ctl_path = format!("{}/perf.ctl", at);
    let ack_path = format!("{}/perf.ack", at);
    let mut ctl = OpenOptions::new().write(true).open(&ctl_path).expect("open perf.ctl");
    ctl.write_all(cmd.as_bytes()).expect("write perf.ctl");
    drop(ctl);
    let mut ack = File::open(&ack_path).expect("open perf.ack");
    let mut buf = [0u8; 5];
    ack.read_exact(&mut buf).expect("read perf.ack");
    assert_eq!(&buf, b"ack\n\x00", "perf did not acknowledge");
}

// Corpus generation helpers
const PROSE_WORDS: &[&[u8]] = &[
    b"the", b"quick", b"brown", b"fox", b"jumps", b"over", b"lazy", b"dog",
    b"network", b"packet", b"service", b"handler", b"request", b"response", b"latency", b"buffer",
    b"stream", b"channel", b"cluster", b"storage", b"segment", b"journal", b"replica", b"snapshot",
    b"context", b"session", b"payload", b"header", b"timeout", b"backoff", b"metrics", b"counter",
    b"routing", b"gateway", b"ingress", b"egress", b"balance", b"backend", b"frontend", b"runtime",
    b"process", b"manager", b"monitor", b"watcher", b"scanner", b"matcher", b"pattern", b"literal",
    b"through", b"between", b"against", b"without", b"within", b"during", b"before", b"after",
    b"system", b"engine", b"module", b"kernel", b"memory", b"thread", b"worker", b"queue",
];

const LOG_KEYS: &[&[u8]] = &[
    b"ts", b"lvl", b"svc", b"req", b"lat_ms", b"status", b"path", b"method",
    b"host", b"region", b"shard", b"bytes", b"agent", b"trace", b"span", b"msg",
];

const LOG_VALS: &[&[u8]] = &[
    b"INFO", b"WARN", b"DEBUG", b"GET", b"POST", b"PUT", b"200", b"201",
    b"204", b"304", b"400", b"404", b"500", b"us-east-1", b"eu-west-1", b"ap-south-1",
    b"/v1/health", b"/v1/items", b"/v2/search", b"/v2/events", b"/api/batch", b"/metrics",
    b"edge-gw", b"auth-svc", b"store-node", b"ingest-01", b"ok", b"accepted",
];

fn gen_prose(rng: &mut Rng, target_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target_len + 64);
    let mut col = 0usize;
    while out.len() < target_len {
        let w = *rng.pick(PROSE_WORDS);
        if col > 0 {
            let sep = match rng.next() % 16 {
                0 => b", ".as_slice(),
                1 => b". ".as_slice(),
                2 => b"; ".as_slice(),
                _ => b" ".as_slice(),
            };
            out.extend_from_slice(sep);
            col += sep.len();
        }
        out.extend_from_slice(w);
        col += w.len();
        if col >= 76 {
            out.push(b'\n');
            col = 0;
        }
    }
    out.truncate(target_len);
    out
}

fn gen_http_json_log(rng: &mut Rng, target_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target_len + 256);
    let mut seq = 100000u64;
    while out.len() < target_len {
        seq += 1;
        out.extend_from_slice(b"{\"ts\":173546");
        let s = format!("{}", seq);
        out.extend_from_slice(s.as_bytes());
        for k_idx in 1..7 {
            out.extend_from_slice(b",\"");
            out.extend_from_slice(LOG_KEYS[(k_idx + (rng.next() as usize % 10)) % LOG_KEYS.len()]);
            out.extend_from_slice(b"\":\"");
            out.extend_from_slice(rng.pick(LOG_VALS));
            out.push(b'"');
        }
        out.extend_from_slice(b"}\n");
    }
    out.truncate(target_len);
    out
}

fn gen_small_sets(rng: &mut Rng) -> (Vec<Vec<Vec<u8>>>, Vec<Vec<u8>>) {
    let mut sets = Vec::with_capacity(SMALL_SET_COUNT);
    let mut haystacks = Vec::with_capacity(SMALL_SET_COUNT);
    let rare_alphabet = b"abcdefghijklmnopqrstuvwxyz0123456789-_/:";
    let prefixes: [&[u8]; 16] = [
        b"xq", b"zj", b"kv", b"wx", b"qz", b"jv", b"vx", b"kz",
        b"jq", b"zx", b"wv", b"kq", b"xz", b"vj", b"qw", b"jk",
    ];
    for idx in 0..SMALL_SET_COUNT {
        let count = 4 + (idx % 13); // 4..16 literals
        let mut pats: Vec<Vec<u8>> = Vec::with_capacity(count);
        for p_idx in 0..count {
            let plen = rng.range(4, 24);
            let mut pat = Vec::with_capacity(plen);
            // Give each literal a distinct rare 2-byte prefix (no shared prefix across the set)
            // so both Hirsel's nibble/anchor filter and aho-corasick's Teddy SIMD prefilter run!
            let pref = prefixes[(p_idx + idx) % prefixes.len()];
            pat.push(pref[0]);
            pat.push(pref[1]);
            pat.push(b'0' + ((idx % 10) as u8));
            pat.push(b'A' + ((p_idx % 26) as u8));
            while pat.len() < plen {
                pat.push(rare_alphabet[rng.next() as usize % rare_alphabet.len()]);
            }
            pats.push(pat);
        }
        let mut hay = if idx % 2 == 0 {
            gen_prose(rng, SMALL_HAYSTACK_BYTES)
        } else {
            gen_http_json_log(rng, SMALL_HAYSTACK_BYTES)
        };
        // Plant one winning literal in the back third of the haystack (and leave 2 haystacks as full-scan misses)
        if idx % 8 != 7 {
            let winner = idx % count;
            let pos = (SMALL_HAYSTACK_BYTES * 2) / 3 + (rng.next() as usize % (SMALL_HAYSTACK_BYTES / 4));
            let pat = &pats[winner];
            if pos + pat.len() <= hay.len() {
                hay[pos..pos + pat.len()].copy_from_slice(pat);
            }
        }
        sets.push(pats);
        haystacks.push(hay);
    }
    (sets, haystacks)
}

const WORD_STEMS: &[&[u8]] = &[
    b"token", b"quota", b"lease", b"shard", b"route", b"frame", b"chunk", b"index",
    b"cache", b"guard", b"state", b"epoch", b"grant", b"scope", b"claim", b"audit",
    b"batch", b"codec", b"drain", b"flush", b"probe", b"retry", b"slice", b"tuple",
    b"vault", b"watch", b"yield", b"align", b"bound", b"check", b"delta", b"entry",
];

fn gen_word_sets(rng: &mut Rng) -> (Vec<Vec<Vec<u8>>>, Vec<Vec<u8>>) {
    let mut sets = Vec::with_capacity(WORD_SET_COUNT);
    let mut haystacks = Vec::with_capacity(WORD_SET_COUNT);
    let suffixes: &[&[u8]] = &[b"s", b"ed", b"er", b"ing", b"_id", b"_v2", b"01", b"x"];
    let prefixes: &[&[u8]] = &[b"re", b"un", b"sub_", b"pre_", b"x", b"my_"];
    for idx in 0..WORD_SET_COUNT {
        let count = 8 + (idx % 9); // 8..16 literals
        let mut pats = Vec::with_capacity(count);
        for p_idx in 0..count {
            let stem = WORD_STEMS[(idx * 5 + p_idx) % WORD_STEMS.len()];
            let mut pat = Vec::with_capacity(stem.len() + 3);
            pat.extend_from_slice(stem);
            pat.push(b'_');
            pat.push(b'a' + ((idx % 16) as u8));
            pat.push(b'0' + ((p_idx % 10) as u8));
            pats.push(pat);
        }
        let mut hay = if idx % 2 == 0 {
            gen_prose(rng, WORD_HAYSTACK_BYTES)
        } else {
            gen_http_json_log(rng, WORD_HAYSTACK_BYTES)
        };
        // Sprinkle ~450 partial-identifier decoys throughout the haystack so `first_where`
        // invokes the word-boundary predicate closure hundreds of times and rejects them before
        // accepting a true whole-word match near the end (or rejecting all on 1/8 of haystacks).
        let decoy_count = 450usize;
        let stride = (WORD_HAYSTACK_BYTES * 7 / 8) / decoy_count;
        for d in 0..decoy_count {
            let pat = &pats[rng.next() as usize % count];
            let base = d * stride + (rng.next() as usize % (stride.saturating_sub(48).max(1)));
            let mut decoy = Vec::with_capacity(32);
            decoy.push(b' ');
            match rng.next() % 3 {
                0 => {
                    decoy.extend_from_slice(pat);
                    decoy.extend_from_slice(rng.pick(suffixes));
                }
                1 => {
                    decoy.extend_from_slice(rng.pick(prefixes));
                    decoy.extend_from_slice(pat);
                }
                _ => {
                    decoy.extend_from_slice(rng.pick(prefixes));
                    decoy.extend_from_slice(pat);
                    decoy.extend_from_slice(rng.pick(suffixes));
                }
            }
            decoy.push(b' ');
            if base + decoy.len() <= hay.len() {
                hay[base..base + decoy.len()].copy_from_slice(&decoy);
            }
        }
        // Plant one valid whole-word hit near the end (except 2 full-scan negative haystacks)
        if idx % 8 != 7 {
            let pat = &pats[idx % count];
            let pos = (WORD_HAYSTACK_BYTES * 9) / 10 + (rng.next() as usize % (WORD_HAYSTACK_BYTES / 16));
            let mut valid = Vec::with_capacity(pat.len() + 2);
            valid.push(b' ');
            valid.extend_from_slice(pat);
            valid.push(b' ');
            if pos + valid.len() <= hay.len() {
                hay[pos..pos + valid.len()].copy_from_slice(&valid);
            }
        }
        sets.push(pats);
        haystacks.push(hay);
    }
    (sets, haystacks)
}

fn gen_dict_sets(rng: &mut Rng) -> (Vec<Vec<Vec<u8>>>, Vec<Vec<u8>>) {
    let mut sets = Vec::with_capacity(DICT_TIERS.len());
    let mut haystacks = Vec::with_capacity(DICT_TIERS.len() * DICT_HAYSTACKS_PER_TIER);
    let roots: &[&[u8]] = &[
        b"http", b"auth", b"sync", b"node", b"disk", b"lock", b"meta", b"data",
        b"peer", b"raft", b"grpc", b"quic", b"json", b"scan", b"pack", b"tree",
    ];
    let mids: &[&[u8]] = &[
        b"_req", b"_rsp", b"_err", b"_ack", b"_log", b"_key", b"_val", b"_buf",
        b".v1", b".v2", b"/api", b"/ops", b"-tx", b"-rx", b":in", b":out",
    ];
    let tails: &[&[u8]] = &[
        b"_ok", b"_fail", b"_fast", b"_slow", b"_retry", b"_done", b"_drop", b"_keep",
        b"_full", b"_part", b"_head", b"_tail", b"_init", b"_fini", b"_open", b"_shut",
    ];

    for (tier_idx, &dict_size) in DICT_TIERS.iter().enumerate() {
        let mut pats: Vec<Vec<u8>> = Vec::with_capacity(dict_size);
        let mut seen = std::collections::HashSet::new();
        // First add short roots and nested prefix/substring families to guarantee rich
        // overlapping failure-link chains (`root`, `root+mid`, `root+mid+tail`, `mid`, `mid+tail`).
        for r in roots {
            if pats.len() < dict_size && seen.insert(r.to_vec()) {
                pats.push(r.to_vec());
            }
        }
        for m in mids {
            if pats.len() < dict_size && seen.insert(m.to_vec()) {
                pats.push(m.to_vec());
            }
        }
        for r in roots {
            for m in mids {
                if pats.len() >= dict_size {
                    break;
                }
                let mut p = Vec::with_capacity(r.len() + m.len());
                p.extend_from_slice(r);
                p.extend_from_slice(m);
                if seen.insert(p.clone()) {
                    pats.push(p);
                }
            }
        }
        for r in roots {
            for m in mids {
                for t in tails {
                    if pats.len() >= dict_size {
                        break;
                    }
                    let mut p = Vec::with_capacity(r.len() + m.len() + t.len());
                    p.extend_from_slice(r);
                    p.extend_from_slice(m);
                    p.extend_from_slice(t);
                    if seen.insert(p.clone()) {
                        pats.push(p);
                    }
                }
            }
        }
        // Fill any remaining up to dict_size with deterministic overlapping substrings
        let mut seq = 0usize;
        while pats.len() < dict_size {
            seq += 1;
            let r = roots[seq % roots.len()];
            let m = mids[(seq / roots.len()) % mids.len()];
            let mut p = Vec::new();
            p.extend_from_slice(r);
            p.extend_from_slice(m);
            p.extend_from_slice(format!("_{}", seq).as_bytes());
            if seen.insert(p.clone()) {
                pats.push(p);
            }
        }

        // Generate 2 haystacks per dictionary tier with planted overlapping compound tokens
        for h_idx in 0..DICT_HAYSTACKS_PER_TIER {
            let mut hay = if (tier_idx + h_idx) % 2 == 0 {
                gen_prose(rng, DICT_HAYSTACK_BYTES)
            } else {
                gen_http_json_log(rng, DICT_HAYSTACK_BYTES)
            };
            // Plant ~2500 dictionary hits per haystack (some nested compound patterns triggering
            // multiple overlapping hits per start and across failure links).
            let plants = 2500usize;
            let stride = DICT_HAYSTACK_BYTES / plants;
            for k in 0..plants {
                let pat = &pats[rng.next() as usize % pats.len()];
                let pos = k * stride + (rng.next() as usize % (stride.saturating_sub(32).max(1)));
                if pos + pat.len() <= hay.len() {
                    hay[pos..pos + pat.len()].copy_from_slice(pat);
                }
            }
            haystacks.push(hay);
        }
        sets.push(pats);
    }
    (sets, haystacks)
}

fn gen_neg_cases(rng: &mut Rng) -> Vec<NegCase> {
    let mut out = Vec::with_capacity(NEG_COUNT);
    for i in 0..NEG_COUNT {
        let kind = (i % 6) as u8;
        let case = match kind {
            0 => {
                // Empty pattern set -> compiles ok, first/all return None/empty
                let hay = gen_prose(rng, 256);
                NegCase {
                    patterns: vec![],
                    input: hay,
                    from: (i % 32) as u64,
                    max_patterns: 16,
                    max_pattern_bytes: 128,
                    max_input_bytes: 1024,
                    max_hits: 64,
                    kind: 0,
                }
            }
            1 => {
                // Duplicate literals (including overlapping substrings + repeated entries)
                let base = format!("dup{}", i);
                let sub = format!("dup{}", i % 10);
                let mut hay = gen_prose(rng, 384);
                let b = base.as_bytes();
                hay[40..40 + b.len()].copy_from_slice(b);
                hay[180..180 + b.len()].copy_from_slice(b);
                NegCase {
                    patterns: vec![b.to_vec(), sub.as_bytes().to_vec(), b.to_vec()],
                    input: hay,
                    from: 0,
                    max_patterns: 8,
                    max_pattern_bytes: 128,
                    max_input_bytes: 1024,
                    max_hits: 64,
                    kind: 1,
                }
            }
            2 => {
                // Exceeds max_patterns
                let count = 5 + (i % 6);
                let pats: Vec<Vec<u8>> = (0..count)
                    .map(|k| format!("p{}_{}", i, k).into_bytes())
                    .collect();
                NegCase {
                    patterns: pats,
                    input: b"sample haystack".to_vec(),
                    from: 0,
                    max_patterns: (count - 1) as u64,
                    max_pattern_bytes: 1024,
                    max_input_bytes: 1024,
                    max_hits: 64,
                    kind: 2,
                }
            }
            3 => {
                // Exceeds max_pattern_bytes
                let p1 = format!("long_pattern_alpha_{}", i).into_bytes();
                let p2 = format!("long_pattern_beta_{}", i).into_bytes();
                let total = p1.len() + p2.len();
                NegCase {
                    patterns: vec![p1, p2],
                    input: b"sample haystack".to_vec(),
                    from: 0,
                    max_patterns: 8,
                    max_pattern_bytes: (total - 1) as u64,
                    max_input_bytes: 1024,
                    max_hits: 64,
                    kind: 3,
                }
            }
            4 => {
                // Exceeds max_input_bytes
                let hay = gen_prose(rng, 256 + (i % 64));
                let from = (i % 16) as u64;
                let suffix = hay.len() as u64 - from;
                NegCase {
                    patterns: vec![b"the".to_vec(), b"fox".to_vec()],
                    input: hay,
                    from,
                    max_patterns: 8,
                    max_pattern_bytes: 128,
                    max_input_bytes: suffix - 1,
                    max_hits: 64,
                    kind: 4,
                }
            }
            _ => {
                // Exceeds max_hits
                let mut hay = Vec::new();
                for _ in 0..20 {
                    hay.extend_from_slice(b"abc abc ");
                }
                NegCase {
                    patterns: vec![b"abc".to_vec(), b"bc".to_vec()],
                    input: hay,
                    from: 0,
                    max_patterns: 8,
                    max_pattern_bytes: 128,
                    max_input_bytes: 1024,
                    max_hits: 5,
                    kind: 5,
                }
            }
        };
        out.push(case);
    }
    out
}

fn write_pattern_sets(path: &Path, sets: &[Vec<Vec<u8>>]) {
    let mut f = File::create(path).expect("create pattern sets");
    f.write_all(&(sets.len() as u32).to_le_bytes()).unwrap();
    for set in sets {
        f.write_all(&(set.len() as u32).to_le_bytes()).unwrap();
        for pat in set {
            f.write_all(&(pat.len() as u32).to_le_bytes()).unwrap();
            f.write_all(pat).unwrap();
        }
    }
}

fn read_pattern_sets(path: &Path) -> Vec<Vec<Vec<u8>>> {
    let raw = fs::read(path).expect("read pattern sets");
    let mut at = 0usize;
    let nsets = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
    at += 4;
    let mut sets = Vec::with_capacity(nsets);
    for _ in 0..nsets {
        let npats = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let mut pats = Vec::with_capacity(npats);
        for _ in 0..npats {
            let plen = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
            at += 4;
            pats.push(raw[at..at + plen].to_vec());
            at += plen;
        }
        sets.push(pats);
    }
    assert_eq!(at, raw.len());
    sets
}

fn write_haystacks(path: &Path, hays: &[Vec<u8>]) {
    let mut f = File::create(path).expect("create haystacks");
    f.write_all(&(hays.len() as u32).to_le_bytes()).unwrap();
    for hay in hays {
        f.write_all(&(hay.len() as u32).to_le_bytes()).unwrap();
        f.write_all(hay).unwrap();
    }
}

fn read_haystacks(path: &Path) -> Vec<Vec<u8>> {
    let raw = fs::read(path).expect("read haystacks");
    let mut at = 0usize;
    let n = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
    at += 4;
    let mut hays = Vec::with_capacity(n);
    for _ in 0..n {
        let len = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        hays.push(raw[at..at + len].to_vec());
        at += len;
    }
    assert_eq!(at, raw.len());
    hays
}

fn write_neg_cases(path: &Path, cases: &[NegCase]) {
    let mut f = File::create(path).expect("create neg cases");
    f.write_all(&(cases.len() as u32).to_le_bytes()).unwrap();
    for c in cases {
        f.write_all(&[c.kind]).unwrap();
        f.write_all(&c.from.to_le_bytes()).unwrap();
        f.write_all(&c.max_patterns.to_le_bytes()).unwrap();
        f.write_all(&c.max_pattern_bytes.to_le_bytes()).unwrap();
        f.write_all(&c.max_input_bytes.to_le_bytes()).unwrap();
        f.write_all(&c.max_hits.to_le_bytes()).unwrap();
        f.write_all(&(c.patterns.len() as u32).to_le_bytes()).unwrap();
        for p in &c.patterns {
            f.write_all(&(p.len() as u32).to_le_bytes()).unwrap();
            f.write_all(p).unwrap();
        }
        f.write_all(&(c.input.len() as u32).to_le_bytes()).unwrap();
        f.write_all(&c.input).unwrap();
    }
}

fn read_neg_cases(path: &Path) -> Vec<NegCase> {
    let raw = fs::read(path).expect("read neg cases");
    let mut at = 0usize;
    let n = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
    at += 4;
    let mut cases = Vec::with_capacity(n);
    for _ in 0..n {
        let kind = raw[at];
        at += 1;
        let from = u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        at += 8;
        let max_patterns = u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        at += 8;
        let max_pattern_bytes = u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        at += 8;
        let max_input_bytes = u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        at += 8;
        let max_hits = u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        at += 8;
        let npats = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let mut patterns = Vec::with_capacity(npats);
        for _ in 0..npats {
            let plen = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
            at += 4;
            patterns.push(raw[at..at + plen].to_vec());
            at += plen;
        }
        let ilen = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let input = raw[at..at + ilen].to_vec();
        at += ilen;
        cases.push(NegCase {
            patterns,
            input,
            from,
            max_patterns,
            max_pattern_bytes,
            max_input_bytes,
            max_hits,
            kind,
        });
    }
    assert_eq!(at, raw.len());
    cases
}

fn hash_optional_hits(hits: &[Option<Hit>]) -> String {
    let mut h = Sha256::new();
    h.update_u64(hits.len() as u64);
    for opt in hits {
        match opt {
            None => h.update(&[0u8]),
            Some(hit) => {
                h.update(&[1u8]);
                h.update_u64(hit.pattern);
                h.update_u64(hit.start);
                h.update_u64(hit.end);
            }
        }
    }
    h.finish_hex()
}

fn hash_hit_lists(lists: &[Vec<Hit>]) -> String {
    let mut h = Sha256::new();
    h.update_u64(lists.len() as u64);
    for list in lists {
        h.update_u64(list.len() as u64);
        for hit in list {
            h.update_u64(hit.pattern);
            h.update_u64(hit.start);
            h.update_u64(hit.end);
        }
    }
    h.finish_hex()
}

fn eval_neg_case(c: &NegCase) -> (u8, Vec<Hit>) {
    // Enforce identical limit checks as scan.compile / scan.first / scan.all:
    if c.patterns.len() as u64 > c.max_patterns {
        return (2, vec![]); // PatternLimit
    }
    let total_pat_bytes: u64 = c.patterns.iter().map(|p| p.len() as u64).sum();
    if total_pat_bytes > c.max_pattern_bytes {
        return (3, vec![]); // PatternByteLimit
    }
    if (c.from as usize) < c.input.len() && (c.input.len() as u64 - c.from) > c.max_input_bytes {
        return (4, vec![]); // InputLimit
    }
    if c.patterns.is_empty() || (c.from as usize) > c.input.len() {
        return (0, vec![]);
    }
    // Build on deduplicated unique patterns so BurntSushi/aho-corasick reports each distinct
    // pattern bytes once, then expand to every duplicate index matching those bytes.
    let mut unique_pats: Vec<Vec<u8>> = Vec::new();
    let mut index_map: Vec<Vec<u64>> = Vec::new();
    for (pid, pat) in c.patterns.iter().enumerate() {
        if let Some(pos) = unique_pats.iter().position(|u| u == pat) {
            index_map[pos].push(pid as u64);
        } else {
            unique_pats.push(pat.clone());
            index_map.push(vec![pid as u64]);
        }
    }
    let ac = build_ac_standard(&unique_pats);
    let mut hits = Vec::new();
    let slice = &c.input[c.from as usize..];
    for m in ac.find_overlapping_iter(slice) {
        for &pid in &index_map[m.pattern().as_usize()] {
            if hits.len() as u64 == c.max_hits {
                return (5, vec![]); // HitLimit
            }
            hits.push(Hit {
                pattern: pid,
                start: c.from + m.start() as u64,
                end: c.from + m.end() as u64,
            });
        }
    }
    hits.sort_unstable_by_key(|h| (h.start, h.pattern));
    (0, hits)
}

fn generate_corpus(dir: &Path) {
    let mut rng = Rng::new(SEED);
    let (small_sets, small_hays) = gen_small_sets(&mut rng);
    let (word_sets, word_hays) = gen_word_sets(&mut rng);
    let (dict_sets, dict_hays) = gen_dict_sets(&mut rng);
    let neg_cases = gen_neg_cases(&mut rng);

    write_pattern_sets(&dir.join("small_patterns.bin"), &small_sets);
    write_haystacks(&dir.join("small_haystacks.bin"), &small_hays);
    write_pattern_sets(&dir.join("word_patterns.bin"), &word_sets);
    write_haystacks(&dir.join("word_haystacks.bin"), &word_hays);
    write_pattern_sets(&dir.join("dict_patterns.bin"), &dict_sets);
    write_haystacks(&dir.join("dict_haystacks.bin"), &dict_hays);
    write_neg_cases(&dir.join("negative_cases.bin"), &neg_cases);
}

fn verify_all(dir: &Path) {
    let small_sets = read_pattern_sets(&dir.join("small_patterns.bin"));
    let small_hays = read_haystacks(&dir.join("small_haystacks.bin"));
    let word_sets = read_pattern_sets(&dir.join("word_patterns.bin"));
    let word_hays = read_haystacks(&dir.join("word_haystacks.bin"));
    let dict_sets = read_pattern_sets(&dir.join("dict_patterns.bin"));
    let dict_hays = read_haystacks(&dir.join("dict_haystacks.bin"));
    let neg_cases = read_neg_cases(&dir.join("negative_cases.bin"));

    // Compile both Standard (for overlapping all + oracle) and LeftmostFirst (for Teddy prefiltered first/first_where)
    let mut small_acs = Vec::with_capacity(small_sets.len());
    let mut small_acs_std = Vec::with_capacity(small_sets.len());
    for s in &small_sets {
        small_acs.push(build_ac_leftmost_first(s));
        small_acs_std.push(build_ac_standard(s));
    }
    let mut word_acs = Vec::with_capacity(word_sets.len());
    let mut word_acs_std = Vec::with_capacity(word_sets.len());
    for s in &word_sets {
        word_acs.push(build_ac_leftmost_first(s));
        word_acs_std.push(build_ac_standard(s));
    }
    let mut dict_acs = Vec::with_capacity(dict_sets.len());
    for s in &dict_sets {
        dict_acs.push(build_ac_standard(s));
    }

    // 1. small-set first (verify LeftmostFirst/Teddy matches Standard oracle)
    let mut first_hits = Vec::with_capacity(small_sets.len());
    for i in 0..small_sets.len() {
        let fast = ac_first(&small_acs[i], &small_hays[i]);
        let std_hit = ac_first(&small_acs_std[i], &small_hays[i]);
        assert_eq!(fast, std_hit, "first LeftmostFirst vs Standard mismatch at {}", i);
        first_hits.push(std_hit);
    }
    let first_digest = hash_optional_hits(&first_hits);

    // 2. word-boundary first_where (verify LeftmostFirst/Teddy find-loop matches Standard find_overlapping_iter oracle)
    let mut word_hits = Vec::with_capacity(word_sets.len());
    for i in 0..word_sets.len() {
        let fast = ac_first_where_word(&word_acs[i], &word_hays[i]);
        let over = ac_first_where_word_overlapping(&word_acs_std[i], &word_hays[i]);
        assert_eq!(fast, over, "word-boundary fast vs overlapping mismatch at {}", i);
        word_hits.push(over);
    }
    let word_digest = hash_optional_hits(&word_hits);

    // 3. dict overlapping all
    let mut all_lists = Vec::with_capacity(dict_hays.len());
    let mut total_all_hits = 0usize;
    for t in 0..dict_sets.len() {
        for h in 0..DICT_HAYSTACKS_PER_TIER {
            let mut hits = Vec::new();
            ac_all_canonical(&dict_acs[t], &dict_hays[t * DICT_HAYSTACKS_PER_TIER + h], &mut hits);
            total_all_hits += hits.len();
            all_lists.push(hits);
        }
    }
    let all_digest = hash_hit_lists(&all_lists);

    // 4. negative & boundary cases
    let mut neg_h = Sha256::new();
    neg_h.update_u64(neg_cases.len() as u64);
    for c in &neg_cases {
        let (code, hits) = eval_neg_case(c);
        let expected_code = if c.kind <= 1 { 0 } else { c.kind };
        assert_eq!(code, expected_code, "unexpected negative case status");
        neg_h.update(&[code]);
        neg_h.update_u64(hits.len() as u64);
        for hit in &hits {
            neg_h.update_u64(hit.pattern);
            neg_h.update_u64(hit.start);
            neg_h.update_u64(hit.end);
        }
    }
    let neg_digest = neg_h.finish_hex();

    // Compile digest: total compiled sets + pattern counts + first hit on first small haystack per set
    let mut comp_h = Sha256::new();
    let total_sets = (small_sets.len() + word_sets.len() + dict_sets.len()) as u64;
    comp_h.update_u64(total_sets);
    for s in small_sets.iter().chain(word_sets.iter()).chain(dict_sets.iter()) {
        comp_h.update_u64(s.len() as u64);
    }
    let compile_digest = comp_h.finish_hex();

    println!("compile {} {}", total_sets, compile_digest);
    println!("first {} {}", first_hits.len(), first_digest);
    println!("first_where {} {}", word_hits.len(), word_digest);
    println!("all {} {}", total_all_hits, all_digest);
    println!("negative {} {}", neg_cases.len(), neg_digest);
}

fn run_timed(dir: &Path, op: &str, fifo: Option<&str>, profile: bool) {
    match op {
        "compile" => {
            let small_sets = read_pattern_sets(&dir.join("small_patterns.bin"));
            let word_sets = read_pattern_sets(&dir.join("word_patterns.bin"));
            let dict_sets = read_pattern_sets(&dir.join("dict_patterns.bin"));
            let all_sets: Vec<Vec<Vec<u8>>> = small_sets
                .into_iter()
                .chain(word_sets.into_iter())
                .chain(dict_sets.into_iter())
                .collect();
            let rounds: usize = if profile { 120 } else { 60 };
            let mut total_compiled = 0u64;
            let mut last_counts = Vec::with_capacity(all_sets.len());

            perf_ctl(fifo, "enable\n");
            let t0 = Instant::now();
            for r in 0..rounds {
                let keep = r + 1 == rounds;
                for s in &all_sets {
                    let ac = build_ac_standard(s);
                    let cnt = ac.patterns_len() as u64;
                    if keep {
                        last_counts.push(cnt);
                    }
                    std::hint::black_box(&ac);
                    total_compiled += 1;
                }
            }
            let ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(fifo, "disable\n");

            let mut h = Sha256::new();
            h.update_u64(last_counts.len() as u64);
            for c in last_counts {
                h.update_u64(c);
            }
            let digest = h.finish_hex();
            println!(
                "{{\"op\":\"compile\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                total_compiled, digest, ns
            );
        }
        "first" => {
            let small_sets = read_pattern_sets(&dir.join("small_patterns.bin"));
            let small_hays = read_haystacks(&dir.join("small_haystacks.bin"));
            let acs: Vec<AhoCorasick> = small_sets.iter().map(|s| build_ac_leftmost_first(s)).collect();
            let rounds: usize = if profile { 64 } else { 32 };
            let mut last_hits = Vec::with_capacity(small_hays.len());
            let mut total_bytes = 0u64;

            perf_ctl(fifo, "enable\n");
            let t0 = Instant::now();
            for r in 0..rounds {
                let keep = r + 1 == rounds;
                for i in 0..small_hays.len() {
                    let hit = ac_first(&acs[i], &small_hays[i]);
                    total_bytes += small_hays[i].len() as u64;
                    if keep {
                        last_hits.push(hit);
                    } else {
                        std::hint::black_box(hit);
                    }
                }
            }
            let ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(fifo, "disable\n");

            let digest = hash_optional_hits(&last_hits);
            println!(
                "{{\"op\":\"first\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                total_bytes, digest, ns
            );
        }
        "first_where" => {
            let word_sets = read_pattern_sets(&dir.join("word_patterns.bin"));
            let word_hays = read_haystacks(&dir.join("word_haystacks.bin"));
            let acs: Vec<AhoCorasick> = word_sets.iter().map(|s| build_ac_leftmost_first(s)).collect();
            let rounds: usize = if profile { 40 } else { 20 };
            let mut last_hits = Vec::with_capacity(word_hays.len());
            let mut total_bytes = 0u64;

            perf_ctl(fifo, "enable\n");
            let t0 = Instant::now();
            for r in 0..rounds {
                let keep = r + 1 == rounds;
                for i in 0..word_hays.len() {
                    let hit = ac_first_where_word(&acs[i], &word_hays[i]);
                    total_bytes += word_hays[i].len() as u64;
                    if keep {
                        last_hits.push(hit);
                    } else {
                        std::hint::black_box(hit);
                    }
                }
            }
            let ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(fifo, "disable\n");

            let digest = hash_optional_hits(&last_hits);
            println!(
                "{{\"op\":\"first_where\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                total_bytes, digest, ns
            );
        }
        "all" => {
            let dict_sets = read_pattern_sets(&dir.join("dict_patterns.bin"));
            let dict_hays = read_haystacks(&dir.join("dict_haystacks.bin"));
            let acs: Vec<AhoCorasick> = dict_sets.iter().map(|s| build_ac_standard(s)).collect();
            let rounds: usize = if profile { 8 } else { 4 };
            let mut last_lists: Vec<Vec<Hit>> = Vec::with_capacity(dict_hays.len());
            let mut scratch: Vec<Hit> = Vec::new();
            let mut total_bytes = 0u64;

            perf_ctl(fifo, "enable\n");
            let t0 = Instant::now();
            for r in 0..rounds {
                let keep = r + 1 == rounds;
                for t in 0..dict_sets.len() {
                    for h in 0..DICT_HAYSTACKS_PER_TIER {
                        let hay = &dict_hays[t * DICT_HAYSTACKS_PER_TIER + h];
                        ac_all_canonical(&acs[t], hay, &mut scratch);
                        total_bytes += hay.len() as u64;
                        if keep {
                            last_lists.push(scratch.clone());
                        } else {
                            std::hint::black_box(scratch.len());
                        }
                    }
                }
            }
            let ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(fifo, "disable\n");

            let digest = hash_hit_lists(&last_lists);
            println!(
                "{{\"op\":\"all\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                total_bytes, digest, ns
            );
        }
        _ => panic!("unknown op: {}", op),
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: peer <generate|verify|compile|first|first_where|all> <dir> [perf_dir|profile]");
        std::process::exit(2);
    }
    let op = args[1].as_str();
    let dir = Path::new(&args[2]);
    let arg3 = args.get(3).map(|s| s.as_str());
    match op {
        "generate" => generate_corpus(dir),
        "verify" => verify_all(dir),
        "compile" | "first" | "first_where" | "all" => {
            let profile = arg3 == Some("profile");
            let fifo = if profile { None } else { arg3.filter(|d| Path::new(d).join("perf.ctl").exists()) };
            run_timed(dir, op, fifo, profile);
        }
        _ => {
            eprintln!("unknown op: {}", op);
            std::process::exit(2);
        }
    }
}
