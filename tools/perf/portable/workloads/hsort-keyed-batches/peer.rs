use std::cmp::Ordering;
use std::env;
use std::fs::OpenOptions;
use std::hint::black_box;
use std::io::{self, Read, Write};
use std::process;
use std::time::Instant;

const BATCH_COUNT: usize = 4096;
const SIZES: [usize; 4] = [8, 32, 96, 127];
const SEED: u64 = 0x4853_4f52_5434_3301;
const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const HEX: &[u8; 16] = b"0123456789abcdef";

#[derive(Clone, Copy)]
struct Options {
    numeric: bool,
    reverse: bool,
    unique: bool,
    separator: Option<u8>,
    first: usize,
    last: usize,
}

#[derive(Clone, Copy)]
struct Row {
    prefix: u64,
    lo: u32,
    hi: u32,
}

fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn push_hex4(out: &mut Vec<u8>, v: usize) {
    out.push(HEX[(v >> 12) & 15]);
    out.push(HEX[(v >> 8) & 15]);
    out.push(HEX[(v >> 4) & 15]);
    out.push(HEX[v & 15]);
}

fn push_hex3(out: &mut Vec<u8>, v: usize) {
    out.push(HEX[(v >> 8) & 15]);
    out.push(HEX[(v >> 4) & 15]);
    out.push(HEX[v & 15]);
}

fn push_random_chars(out: &mut Vec<u8>, state: &mut u64, count: usize) {
    let mut i = 0;
    while i < count {
        let mut r = next_u64(state);
        let mut k = 0;
        while k < 8 && i < count {
            out.push(ALPHABET[(r % 36) as usize]);
            r /= 36;
            k += 1;
            i += 1;
        }
    }
}

fn shared_prefix_bytes(kind: u64) -> Vec<u8> {
    match kind % 4 {
        0 => b"pfx8____".to_vec(),
        1 => b"shared12_key".to_vec(),
        2 => b"long_shared_16__".to_vec(),
        _ => b"very_long_shared_20_".to_vec(),
    }
}

fn random_key(state: &mut u64, min_len: usize, span: usize) -> Vec<u8> {
    let r = next_u64(state) as usize;
    let len = min_len + (r % span);
    let mut out = Vec::with_capacity(len);
    push_random_chars(&mut out, state, len);
    out
}

fn shared_key(state: &mut u64, kind: u64, max_suffix: usize) -> Vec<u8> {
    let mut out = shared_prefix_bytes(kind);
    let r = next_u64(state) as usize;
    let suffix_len = r % (max_suffix + 1);
    push_random_chars(&mut out, state, suffix_len);
    out
}

fn push_batch_tag(out: &mut Vec<u8>, batch_idx: usize, col1_id: usize) {
    out.push(b'b');
    push_hex4(out, batch_idx);
    out.push(b'_');
    push_hex3(out, col1_id);
}

fn make_batch(rows: usize, batch_idx: usize) -> Vec<u8> {
    let mut state = SEED
        ^ (rows as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (batch_idx as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let profile = batch_idx % 8;
    let mut keys: Vec<Vec<u8>> = Vec::with_capacity(rows);
    let mut kinds: Vec<u8> = Vec::with_capacity(rows);
    if profile == 0 {
        for _ in 0..rows {
            keys.push(random_key(&mut state, 1, 20));
            kinds.push(0);
        }
    } else if profile == 1 || profile == 2 {
        for i in 0..rows {
            if i % 4 == 0 {
                let kind = next_u64(&mut state) % 4;
                keys.push(shared_key(&mut state, kind, 8));
            } else {
                keys.push(random_key(&mut state, 1, 18));
            }
            kinds.push(0);
        }
        keys.sort();
        if profile == 2 {
            keys.reverse();
        }
    } else if profile == 3 {
        let pool_sz = 2 + (next_u64(&mut state) % 5) as usize;
        let mut pool: Vec<Vec<u8>> = Vec::with_capacity(pool_sz);
        for p in 0..pool_sz {
            if p % 2 == 0 {
                pool.push(shared_key(&mut state, p as u64, 4));
            } else {
                pool.push(random_key(&mut state, 1, 12));
            }
        }
        for _ in 0..rows {
            let pick = (next_u64(&mut state) as usize) % pool_sz;
            keys.push(pool[pick].clone());
            kinds.push(0);
        }
    } else if profile == 4 {
        for _ in 0..rows {
            let r = next_u64(&mut state) % 10;
            if r < 4 {
                keys.push(Vec::new());
                kinds.push(0);
            } else if r == 4 {
                keys.push(Vec::new());
                kinds.push(1);
            } else if r == 5 {
                keys.push(Vec::new());
                kinds.push(2);
            } else {
                keys.push(random_key(&mut state, 1, 12));
                kinds.push(0);
            }
        }
    } else if profile == 5 {
        let base_kind = next_u64(&mut state) % 4;
        let use_two = (next_u64(&mut state) & 1) == 1;
        for _ in 0..rows {
            let k = if use_two && (next_u64(&mut state) & 1) == 1 {
                (base_kind + 1) % 4
            } else {
                base_kind
            };
            keys.push(shared_key(&mut state, k, 10));
            kinds.push(0);
        }
    } else if profile == 6 {
        let mut sfx_pool: Vec<Vec<u8>> = Vec::with_capacity(4);
        for _ in 0..4 {
            sfx_pool.push(random_key(&mut state, 0, 5));
        }
        for _ in 0..rows {
            let bucket = next_u64(&mut state) % 4;
            if bucket == 0 {
                keys.push(Vec::new());
            } else if bucket == 1 {
                keys.push(random_key(&mut state, 1, 7));
            } else if bucket == 2 {
                let mut k = shared_prefix_bytes(1);
                let pick = (next_u64(&mut state) as usize) % 4;
                k.extend_from_slice(&sfx_pool[pick]);
                keys.push(k);
            } else {
                keys.push(random_key(&mut state, 8, 13));
            }
            kinds.push(0);
        }
    } else {
        let dup_key = shared_key(&mut state, 2, 4);
        for _ in 0..rows {
            let r = next_u64(&mut state) % 6;
            if r == 0 {
                keys.push(dup_key.clone());
            } else if r < 3 {
                keys.push(shared_key(&mut state, 0, 8));
            } else {
                keys.push(random_key(&mut state, 1, 16));
            }
            kinds.push(0);
        }
        keys.sort();
        let swaps = (rows / 6).max(2);
        for _ in 0..swaps {
            let a = (next_u64(&mut state) as usize) % rows;
            let b = (next_u64(&mut state) as usize) % rows;
            keys.swap(a, b);
        }
    }
    let mut out = Vec::with_capacity(rows * 48);
    let mut prev_start = 0usize;
    let mut prev_end = 0usize;
    for i in 0..rows {
        if profile == 3 && i > 0 && next_u64(&mut state) % 5 == 0 {
            let dup = out[prev_start..prev_end].to_vec();
            prev_start = out.len();
            out.extend_from_slice(&dup);
            prev_end = out.len();
            continue;
        }
        prev_start = out.len();
        let col1_id = if profile == 1 {
            i
        } else if profile == 2 {
            rows - 1 - i
        } else {
            (next_u64(&mut state) as usize) % 4096
        };
        push_batch_tag(&mut out, batch_idx, col1_id);
        let kind = kinds[i];
        if kind == 1 {
            out.push(b'\n');
        } else if kind == 2 {
            out.push(b'\t');
            out.push(b'\n');
        } else {
            out.push(b'\t');
            out.extend_from_slice(&keys[i]);
            out.push(b'\t');
            let val_len = 4 + (next_u64(&mut state) as usize) % 9;
            push_random_chars(&mut out, &mut state, val_len);
            out.push(b'\n');
        }
        prev_end = out.len();
    }
    out
}

fn make_corpus(rows: usize) -> Vec<Vec<u8>> {
    let mut batches = Vec::with_capacity(BATCH_COUNT);
    for b in 0..BATCH_COUNT {
        batches.push(make_batch(rows, b));
    }
    batches
}

#[inline]
fn find_byte(b: &[u8], start: usize, needle: u8) -> Option<usize> {
    b[start..].iter().position(|&x| x == needle).map(|p| start + p)
}

#[inline]
fn field_end(b: &[u8], start: usize, sep: Option<u8>) -> usize {
    let n = b.len();
    if let Some(delim) = sep {
        return find_byte(b, start, delim).unwrap_or(n);
    }
    let mut i = start;
    while i < n && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    while i < n && b[i] != b' ' && b[i] != b'\t' {
        i += 1;
    }
    i
}

#[inline]
fn key_part<'a>(b: &'a [u8], o: Options) -> &'a [u8] {
    let n = b.len();
    let mut lo = 0usize;
    let mut field = 1usize;
    let skip = usize::from(o.separator.is_some());
    while field < o.first && lo < n {
        lo = n.min(field_end(b, lo, o.separator) + skip);
        field += 1;
    }
    if o.last == 0 {
        return &b[lo..n];
    }
    if o.last < o.first {
        return &b[lo..lo];
    }
    let mut hi = field_end(b, lo, o.separator);
    while field < o.last && hi < n {
        hi = field_end(b, hi + skip, o.separator);
        field += 1;
    }
    &b[lo..hi]
}

#[inline]
fn prefix(b: &[u8]) -> u64 {
    let n = b.len();
    if n >= 8 {
        return u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    }
    let mut p = 0u64;
    for (i, &byte) in b.iter().enumerate() {
        p |= (byte as u64) << (56 - 8 * i);
    }
    p
}

#[inline]
fn compare(data: &[u8], a: Row, b: Row, o: Options) -> Ordering {
    let mut cmp = if a.prefix != b.prefix {
        a.prefix.cmp(&b.prefix)
    } else {
        let sa = &data[a.lo as usize..a.hi as usize];
        let sb = &data[b.lo as usize..b.hi as usize];
        if o.first == 1 && o.last == 0 {
            sa.cmp(sb)
        } else {
            key_part(sa, o).cmp(key_part(sb, o))
        }
    };
    if cmp == Ordering::Equal {
        if o.unique {
            return a.lo.cmp(&b.lo);
        }
        if o.numeric || o.first != 1 || o.last != 0 {
            cmp = data[a.lo as usize..a.hi as usize].cmp(&data[b.lo as usize..b.hi as usize]);
        }
    }
    if o.reverse {
        cmp.reverse()
    } else {
        cmp
    }
}

#[inline(never)]
fn sorted(data: &[u8], o: Options) -> Vec<u8> {
    let n = data.len();
    let count = data.iter().filter(|&&b| b == b'\n').count() + 1;
    let mut rows = Vec::with_capacity(count);
    let mut lo = 0usize;
    let lexical = !o.numeric && o.first == 1 && o.last == 0;
    while lo < n {
        let hi = find_byte(data, lo, b'\n').unwrap_or(n);
        let key = if lexical {
            prefix(&data[lo..hi])
        } else {
            prefix(key_part(&data[lo..hi], o))
        };
        rows.push(Row {
            prefix: key,
            lo: lo as u32,
            hi: hi as u32,
        });
        lo = hi + 1;
    }
    rows.sort_unstable_by(|&a, &b| compare(data, a, b, o));
    let mut out = Vec::with_capacity(n + 1);
    for row in rows {
        let hi = row.hi as usize;
        if hi < n {
            out.extend_from_slice(&data[row.lo as usize..=hi]);
        } else {
            out.extend_from_slice(&data[row.lo as usize..hi]);
            out.push(b'\n');
        }
    }
    out
}

fn batch_checksum(out: &[u8]) -> u64 {
    let n = out.len();
    if n < 2 {
        return n as u64;
    }
    let a = out[0] as u64;
    let b = out[n / 2] as u64;
    let c = out[n - 2] as u64;
    a.wrapping_add(b << 8)
        .wrapping_add(c << 16)
        .wrapping_add((n as u64) << 24)
}

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    len: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0; 64],
            len: 0,
            total: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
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
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.len > 0 {
            let take = (64 - self.len).min(data.len());
            self.buf[self.len..self.len + take].copy_from_slice(&data[..take]);
            self.len += take;
            data = &data[take..];
            if self.len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.len = data.len();
        }
    }

    fn hex(mut self) -> String {
        let bits = self.total * 8;
        self.buf[self.len] = 0x80;
        self.len += 1;
        if self.len > 56 {
            for b in &mut self.buf[self.len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.len = 0;
        }
        for b in &mut self.buf[self.len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = String::with_capacity(64);
        for word in self.h {
            for shift in (0..8).rev() {
                out.push(HEX[((word >> (shift * 4)) & 15) as usize] as char);
            }
        }
        out
    }
}

fn perf_ctl(ctl: Option<&str>, ack: Option<&str>, command: &[u8]) {
    let (Some(c), Some(a)) = (ctl, ack) else {
        return;
    };
    let mut out = OpenOptions::new()
        .write(true)
        .open(c)
        .unwrap_or_else(|_| process::exit(3));
    out.write_all(command)
        .unwrap_or_else(|_| process::exit(3));
    drop(out);
    let mut inp = OpenOptions::new()
        .read(true)
        .open(a)
        .unwrap_or_else(|_| process::exit(3));
    let mut got = [0u8; 5];
    inp.read_exact(&mut got)
        .unwrap_or_else(|_| process::exit(3));
    if &got != b"ack\n\0" {
        process::exit(3);
    }
}

fn parse_dir(s: &str) -> bool {
    match s {
        "asc" => false,
        "rev" => true,
        _ => process::exit(2),
    }
}

fn field2_options(reverse: bool) -> Options {
    Options {
        numeric: false,
        reverse,
        unique: false,
        separator: Some(b'\t'),
        first: 2,
        last: 2,
    }
}

fn split_lines(data: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let n = data.len();
    let mut lo = 0;
    while lo < n {
        let hi = find_byte(data, lo, b'\n').unwrap_or(n);
        lines.push(&data[lo..hi]);
        lo = hi + 1;
    }
    lines
}

fn field2_slice(line: &[u8]) -> &[u8] {
    let n = line.len();
    let Some(t1) = find_byte(line, 0, b'\t') else {
        return &line[n..n];
    };
    let start = t1 + 1;
    let end = find_byte(line, start, b'\t').unwrap_or(n);
    &line[start..end]
}

fn verify_batch(input: &[u8], output: &[u8], rows: usize, batch_idx: usize, reverse: bool) -> bool {
    if input.len() != output.len() {
        return false;
    }
    let mut tag = Vec::with_capacity(6);
    tag.push(b'b');
    push_hex4(&mut tag, batch_idx);
    tag.push(b'_');
    let out_lines = split_lines(output);
    if out_lines.len() != rows {
        return false;
    }
    for i in 0..rows {
        let line = out_lines[i];
        if line.len() < 6 || &line[..6] != tag.as_slice() {
            return false;
        }
        if i > 0 {
            let mut cmp = field2_slice(out_lines[i - 1]).cmp(field2_slice(line));
            if cmp == Ordering::Equal {
                cmp = out_lines[i - 1].cmp(line);
            }
            if reverse {
                cmp = cmp.reverse();
            }
            if cmp == Ordering::Greater {
                return false;
            }
        }
    }
    let mut in_lines = split_lines(input);
    let mut sorted_out = out_lines;
    in_lines.sort();
    sorted_out.sort();
    in_lines == sorted_out
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        process::exit(2);
    }
    match args[1].as_str() {
        "corpus" => {
            for &rows in &SIZES {
                let batches = make_corpus(rows);
                let mut h = Sha256::new();
                for b in &batches {
                    h.update(b);
                }
                println!("{}  rows{}", h.hex(), rows);
            }
        }
        "oracle" => {
            for &rows in &SIZES {
                let batches = make_corpus(rows);
                for reverse in [false, true] {
                    let dir_name = if reverse { "rev" } else { "asc" };
                    let opts = black_box(field2_options(reverse));
                    let mut h = Sha256::new();
                    let mut total_bytes = 0u64;
                    let mut checksum = 0u64;
                    for (b, raw) in batches.iter().enumerate() {
                        let rendered = sorted(raw, opts);
                        if !verify_batch(raw, &rendered, rows, b, reverse) {
                            process::exit(4);
                        }
                        total_bytes += rendered.len() as u64;
                        checksum = checksum.wrapping_add(batch_checksum(&rendered));
                        h.update(&rendered);
                    }
                    println!(
                        "rows{}-{} {} {} {} {}",
                        rows,
                        dir_name,
                        BATCH_COUNT,
                        total_bytes,
                        checksum,
                        h.hex()
                    );
                }
            }
        }
        "dump-sorted" => {
            if args.len() < 4 {
                process::exit(2);
            }
            let rows: usize = args[2].parse().unwrap_or_else(|_| process::exit(2));
            let reverse = parse_dir(&args[3]);
            let batches = make_corpus(rows);
            let opts = black_box(field2_options(reverse));
            let stdout = io::stdout();
            let mut out = io::BufWriter::new(stdout.lock());
            for raw in &batches {
                let rendered = sorted(raw, opts);
                out.write_all(&rendered).unwrap_or_else(|_| process::exit(1));
            }
            out.flush().unwrap_or_else(|_| process::exit(1));
        }
        "sort-batch" => {
            if args.len() < 5 {
                process::exit(2);
            }
            let rows: usize = args[2].parse().unwrap_or_else(|_| process::exit(2));
            let reverse = parse_dir(&args[3]);
            let idx: usize = args[4].parse().unwrap_or_else(|_| process::exit(2));
            let raw = make_batch(rows, idx);
            let rendered = sorted(&raw, black_box(field2_options(reverse)));
            io::stdout()
                .write_all(&rendered)
                .unwrap_or_else(|_| process::exit(1));
        }
        "time" => {
            if args.len() < 5 {
                process::exit(2);
            }
            let reverse = parse_dir(&args[2]);
            let rows: usize = args[3].parse().unwrap_or_else(|_| process::exit(2));
            let iters: usize = args[4].parse().unwrap_or_else(|_| process::exit(2));
            if rows == 0 || rows >= 128 || iters == 0 {
                process::exit(2);
            }
            let (ctl, ack) = if args.len() >= 7 {
                (Some(args[5].as_str()), Some(args[6].as_str()))
            } else {
                (None, None)
            };
            let op = if reverse {
                format!("rows{}-rev", rows)
            } else {
                format!("rows{}-asc", rows)
            };
            let batches = make_corpus(rows);
            let opts = black_box(field2_options(reverse));
            let mut in_bytes = 0u64;
            let mut h = Sha256::new();
            for raw in &batches {
                in_bytes += raw.len() as u64;
                let warm = sorted(raw, opts);
                if warm.len() != raw.len() {
                    process::exit(4);
                }
                h.update(&warm);
            }
            let digest = h.hex();
            let mut acc = 0u64;
            perf_ctl(ctl, ack, b"enable\n");
            let start = Instant::now();
            for _ in 0..iters {
                for raw in &batches {
                    let rendered = sorted(black_box(raw.as_slice()), black_box(opts));
                    acc = acc.wrapping_add(batch_checksum(black_box(&rendered)));
                }
            }
            let kernel_ns = start.elapsed().as_nanos() as u64;
            perf_ctl(ctl, ack, b"disable\n");
            let total_batches = (BATCH_COUNT as u64) * (iters as u64);
            let total_rows = (rows as u64) * total_batches;
            let total_in_bytes = in_bytes * (iters as u64);
            println!(
                "{{\"op\":\"{}\",\"rows\":{},\"batches\":{},\"iters\":{},\"total_batches\":{},\"total_rows\":{},\"in_bytes\":{},\"total_in_bytes\":{},\"checksum\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                op,
                rows,
                BATCH_COUNT,
                iters,
                total_batches,
                total_rows,
                in_bytes,
                total_in_bytes,
                acc,
                digest,
                kernel_ns
            );
        }
        _ => process::exit(2),
    }
}
