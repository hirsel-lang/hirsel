extern crate bs58;
extern crate five8;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x4235_3831;
const SHORT20_COUNT: usize = 65_536;
const SHORT32_COUNT: usize = 131_072;
const SHORT64_COUNT: usize = 65_536;
const LARGE_COUNT: usize = 16_384;
const INVALID_COUNT: usize = 4_096;
const REFUSE_PASSES: usize = 16;

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn fill_bytes(&mut self, buf: &mut [u8]) {
        let mut i = 0;
        while i + 8 <= buf.len() {
            buf[i..i + 8].copy_from_slice(&self.next().to_le_bytes());
            i += 8;
        }
        if i < buf.len() {
            let tail = self.next().to_le_bytes();
            let rem = buf.len() - i;
            buf[i..].copy_from_slice(&tail[..rem]);
        }
    }
}

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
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

    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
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
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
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
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: &[u8; 64] = data[..64].try_into().unwrap();
            self.compress(block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let bits = self.total_len * 8;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = String::with_capacity(64);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for word in self.h {
            for byte in word.to_be_bytes() {
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0xf) as usize] as char);
            }
        }
        out
    }

    fn hex(data: &[u8]) -> String {
        let mut s = Self::new();
        s.update(data);
        s.finish_hex()
    }
}

#[inline(always)]
fn mix64(h: u64, x: u64) -> u64 {
    (h ^ x).wrapping_mul(1_099_511_628_211)
}

#[inline(always)]
fn fold_bytes(mut acc: u64, b: &[u8]) -> u64 {
    let len = b.len() as u64;
    acc = mix64(acc, len);
    if len > 0 {
        acc = mix64(acc, b[0] as u64);
        acc = mix64(acc, b[b.len() / 2] as u64);
        acc = mix64(acc, b[b.len() - 1] as u64);
    }
    acc
}

fn perf_ctl(dir: Option<&str>, command: &str) {
    let Some(at) = dir else { return };
    let ctl_path = Path::new(at).join("perf.ctl");
    if !ctl_path.exists() {
        return;
    }
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(&ctl_path)
        .expect("open perf.ctl");
    ctl.write_all(command.as_bytes()).expect("write perf.ctl");
    drop(ctl);
    let ack_path = Path::new(at).join("perf.ack");
    let mut ack = File::open(&ack_path).expect("open perf.ack");
    let mut buf = [0u8; 5];
    ack.read_exact(&mut buf).expect("read perf.ack");
    assert_eq!(&buf, b"ack\n\x00", "perf did not acknowledge");
}

fn alphabet_of(code: u8) -> &'static bs58::Alphabet {
    match code {
        0 => bs58::Alphabet::BITCOIN,
        1 => bs58::Alphabet::FLICKR,
        _ => panic!("unknown alphabet code {code}"),
    }
}

fn write_fixed_bin(path: &Path, items: &[Vec<u8>]) {
    let mut out = Vec::with_capacity(4 + items.iter().map(|v| v.len()).sum::<usize>());
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        out.extend_from_slice(item);
    }
    fs::write(path, out).expect("write fixed bin");
}

fn read_fixed_bin<const N: usize>(path: &Path) -> Vec<[u8; N]> {
    let raw = fs::read(path).expect("read fixed bin");
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    assert_eq!(raw.len(), 4 + count * N);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let mut arr = [0u8; N];
        arr.copy_from_slice(&raw[4 + i * N..4 + (i + 1) * N]);
        out.push(arr);
    }
    out
}

fn write_len_prefixed(path: &Path, items: &[Vec<u8>]) {
    let mut out = Vec::with_capacity(4 + items.iter().map(|v| 4 + v.len()).sum::<usize>());
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        out.extend_from_slice(&(item.len() as u32).to_le_bytes());
        out.extend_from_slice(item);
    }
    fs::write(path, out).expect("write len prefixed");
}

fn read_len_prefixed(path: &Path) -> Vec<String> {
    let raw = fs::read(path).expect("read len prefixed");
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut at = 4usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let len = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        let s = String::from_utf8(raw[at..at + len].to_vec()).expect("valid utf8");
        at += len;
        out.push(s);
    }
    assert_eq!(at, raw.len());
    out
}

fn write_tagged_bin(path: &Path, items: &[(u8, Vec<u8>)]) {
    let mut out = Vec::with_capacity(4 + items.iter().map(|(_, v)| 5 + v.len()).sum::<usize>());
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for (alpha, item) in items {
        out.push(*alpha);
        out.extend_from_slice(&(item.len() as u32).to_le_bytes());
        out.extend_from_slice(item);
    }
    fs::write(path, out).expect("write tagged bin");
}

fn read_tagged_bytes(path: &Path) -> Vec<(u8, Vec<u8>)> {
    let raw = fs::read(path).expect("read tagged bytes");
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut at = 4usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let alpha = raw[at];
        let len = u32::from_le_bytes(raw[at + 1..at + 5].try_into().unwrap()) as usize;
        at += 5;
        out.push((alpha, raw[at..at + len].to_vec()));
        at += len;
    }
    assert_eq!(at, raw.len());
    out
}

fn read_tagged_strings(path: &Path) -> Vec<(u8, String)> {
    read_tagged_bytes(path)
        .into_iter()
        .map(|(a, b)| (a, String::from_utf8(b).expect("valid utf8")))
        .collect()
}

fn gen_short(rng: &mut SplitMix64, count: usize, len: usize) -> Vec<Vec<u8>> {
    let mut items = Vec::with_capacity(count);
    items.push(vec![0u8; len]);
    items.push(vec![0xffu8; len]);
    for i in 2..count {
        let mut buf = vec![0u8; len];
        rng.fill_bytes(&mut buf);
        let lz = i % 7;
        for b in &mut buf[..lz] {
            *b = 0;
        }
        buf[lz] |= 1;
        items.push(buf);
    }
    items
}

fn generate(dir: &Path) {
    let mut rng = SplitMix64::new(SEED);

    let s20 = gen_short(&mut rng, SHORT20_COUNT, 20);
    let s32 = gen_short(&mut rng, SHORT32_COUNT, 32);
    let s64 = gen_short(&mut rng, SHORT64_COUNT, 64);

    write_fixed_bin(&dir.join("short20.bin"), &s20);
    write_fixed_bin(&dir.join("short32.bin"), &s32);
    write_fixed_bin(&dir.join("short64.bin"), &s64);

    let s20_b58: Vec<Vec<u8>> = s20
        .iter()
        .map(|v| bs58::encode(v).into_string().into_bytes())
        .collect();
    let s32_b58: Vec<Vec<u8>> = s32
        .iter()
        .map(|v| bs58::encode(v).into_string().into_bytes())
        .collect();
    let s64_b58: Vec<Vec<u8>> = s64
        .iter()
        .map(|v| bs58::encode(v).into_string().into_bytes())
        .collect();
    write_len_prefixed(&dir.join("short20.b58"), &s20_b58);
    write_len_prefixed(&dir.join("short32.b58"), &s32_b58);
    write_len_prefixed(&dir.join("short64.b58"), &s64_b58);

    // Large payloads: 16,384 items spanning 256..2048 B across Bitcoin & Flickr alphabets.
    // Includes all-zero and all-0xFF boundary cases at 256 B and 2048 B, plus 0..6 leading zeros.
    // Size tiers weight smaller large payloads slightly higher while spanning the full 256..2048 B range,
    // yielding ~11.5 MiB raw (~21 MiB total raw across short+large, ~50 MiB raw+encoded).
    let mut large_raw: Vec<(u8, Vec<u8>)> = Vec::with_capacity(LARGE_COUNT);
    large_raw.push((0, vec![0u8; 256]));
    large_raw.push((1, vec![0u8; 256]));
    large_raw.push((0, vec![0xffu8; 256]));
    large_raw.push((1, vec![0xffu8; 256]));
    large_raw.push((0, vec![0u8; 2048]));
    large_raw.push((1, vec![0u8; 2048]));
    large_raw.push((0, vec![0xffu8; 2048]));
    large_raw.push((1, vec![0xffu8; 2048]));
    for i in 8..LARGE_COUNT {
        let alpha = (i & 1) as u8;
        let bucket = i % 16;
        let len = if bucket < 8 {
            256 + (rng.next() as usize % 257) // 256..512
        } else if bucket < 13 {
            513 + (rng.next() as usize % 512) // 513..1024
        } else {
            1025 + (rng.next() as usize % 1024) // 1025..2048
        };
        let mut buf = vec![0u8; len];
        rng.fill_bytes(&mut buf);
        let lz = i % 7;
        for b in &mut buf[..lz] {
            *b = 0;
        }
        buf[lz] |= 1;
        large_raw.push((alpha, buf));
    }
    write_tagged_bin(&dir.join("large.bin"), &large_raw);
    let large_b58: Vec<(u8, Vec<u8>)> = large_raw
        .iter()
        .map(|(a, v)| {
            (
                *a,
                bs58::encode(v)
                    .with_alphabet(alphabet_of(*a))
                    .into_string()
                    .into_bytes(),
            )
        })
        .collect();
    write_tagged_bin(&dir.join("large.b58"), &large_b58);

    // Boundary oracle payloads around 160-byte encode and 240-digit decode thresholds + edge sizes.
    let boundary_lens = [
        0usize, 1, 2, 3, 6, 7, 8, 15, 16, 19, 20, 31, 32, 33, 63, 64, 65, 127, 128, 158, 159, 160,
        161, 162, 166, 167, 174, 175, 176, 177, 178, 255, 256, 512, 1024, 2048,
    ];
    let mut boundary: Vec<(u8, Vec<u8>)> = Vec::new();
    for &len in &boundary_lens {
        for alpha in [0u8, 1u8] {
            boundary.push((alpha, vec![0u8; len]));
            if len > 0 {
                boundary.push((alpha, vec![0xffu8; len]));
                for lz in 0..=6usize.min(len - 1) {
                    let mut buf = vec![0u8; len];
                    rng.fill_bytes(&mut buf);
                    for b in &mut buf[..lz] {
                        *b = 0;
                    }
                    buf[lz] |= 1;
                    boundary.push((alpha, buf));
                }
            }
        }
    }
    write_tagged_bin(&dir.join("boundary.bin"), &boundary);

    // Explicit decode boundary strings with n - zeros in {238, 239, 240, 241, 242} and 0..6 leading '1's.
    let mut boundary_dec: Vec<(u8, Vec<u8>)> = Vec::new();
    let btc_chars = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let flk_chars = b"123456789abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";
    for &digits in &[1usize, 10, 11, 20, 21, 238, 239, 240, 241, 242, 250, 260, 261] {
        for lz in 0..=6usize {
            for alpha in [0u8, 1u8] {
                let table = if alpha == 0 { btc_chars } else { flk_chars };
                // Max value (all highest digit)
                let mut hi = vec![b'1'; lz + digits];
                for c in &mut hi[lz..] {
                    *c = table[57];
                }
                boundary_dec.push((alpha, hi));
                // Min non-zero value ('2' followed by '1's)
                let mut lo = vec![b'1'; lz + digits];
                lo[lz] = table[1];
                boundary_dec.push((alpha, lo));
                // Random valid string
                let mut mid = vec![b'1'; lz + digits];
                mid[lz] = table[1 + (rng.next() as usize % 57)];
                for c in &mut mid[lz + 1..] {
                    *c = table[rng.next() as usize % 58];
                }
                boundary_dec.push((alpha, mid));
            }
        }
    }
    write_tagged_bin(&dir.join("boundary_dec.b58"), &boundary_dec);

    // 4,096 malformed valid-UTF-8 strings (both Hirsel String and bs58 receive these).
    let bad_ascii: &[u8] = b"0OIl \t\n\r+/=-_!~@\x00\x01\x1f\x7f";
    let bad_utf8: &[&str] = &["\u{00e9}", "\u{20ac}", "\u{1f600}", "\u{0661}"];
    let mut invalid: Vec<(u8, Vec<u8>)> = Vec::with_capacity(INVALID_COUNT);
    for i in 0..INVALID_COUNT {
        let alpha = (i & 1) as u8;
        let table = if alpha == 0 { btc_chars } else { flk_chars };
        let base_len = match i % 8 {
            0 => 28,
            1 => 44,
            2 => 88,
            3 => 239,
            4 => 240,
            5 => 241,
            6 => 360,
            _ => 1024,
        };
        let mut s = vec![b'1'; base_len];
        let lz = (i / 8) % 5;
        if lz < base_len {
            s[lz] = table[1 + (rng.next() as usize % 57)];
            for c in &mut s[lz + 1..] {
                *c = table[rng.next() as usize % 58];
            }
        }
        let pos = match (i / 40) % 4 {
            0 => 0,
            1 => lz,
            2 => base_len / 2,
            _ => base_len - 1,
        };
        if i % 16 == 15 {
            let ch = bad_utf8[(i / 16) % bad_utf8.len()].as_bytes();
            let mut out = Vec::with_capacity(base_len + ch.len());
            out.extend_from_slice(&s[..pos]);
            out.extend_from_slice(ch);
            out.extend_from_slice(&s[pos + 1..]);
            invalid.push((alpha, out));
        } else {
            s[pos] = bad_ascii[(i / 8) % bad_ascii.len()];
            invalid.push((alpha, s));
        }
    }
    write_tagged_bin(&dir.join("invalid.bin"), &invalid);

    // 64 malformed non-UTF-8 byte sequences (bs58 rejects with NonAsciiCharacter; Hirsel rejects at string.from_utf8).
    let nonutf8_patterns: &[&[u8]] = &[
        &[0x80],
        &[0xff],
        &[0xc3],
        &[0xc0, 0xaf],
        &[0xed, 0xa0, 0x80],
        &[0xf0, 0x90, 0x80],
        &[0xfe, 0xff],
        &[0x80, 0x81, 0x82],
    ];
    let mut nonutf8: Vec<(u8, Vec<u8>)> = Vec::with_capacity(64);
    for i in 0..64 {
        let alpha = (i & 1) as u8;
        let pat = nonutf8_patterns[i % nonutf8_patterns.len()];
        let s = b"112gPihUTjt3FJqf1VpidgrY5cZ6PuyMccGVwQHRfjMPZG".to_vec();
        let pos = match (i / 8) % 4 {
            0 => 0,
            1 => 2,
            2 => s.len() / 2,
            _ => s.len(),
        };
        let mut out = Vec::with_capacity(s.len() + pat.len());
        out.extend_from_slice(&s[..pos]);
        out.extend_from_slice(pat);
        if pos < s.len() {
            out.extend_from_slice(&s[pos..]);
        }
        nonutf8.push((alpha, out));
    }
    write_tagged_bin(&dir.join("invalid_nonutf8.bin"), &nonutf8);
}

fn bs58_err_tag(err: bs58::decode::Error) -> &'static str {
    match err {
        bs58::decode::Error::InvalidCharacter { .. } => "InvalidCharacter",
        bs58::decode::Error::NonAsciiCharacter { .. } => "NonAsciiCharacter",
        bs58::decode::Error::BufferTooSmall => "BufferTooSmall",
        _ => "Other",
    }
}

fn check(dir: &Path) {
    let mut report = String::new();

    // Check short20, short32, short64 in both Bitcoin & Flickr alphabets + five8 on 32/64 Bitcoin
    let s20 = read_fixed_bin::<20>(&dir.join("short20.bin"));
    let s20_b58 = read_len_prefixed(&dir.join("short20.b58"));
    let mut h_e_btc = Sha256::new();
    let mut h_d_btc = Sha256::new();
    let mut h_e_flk = Sha256::new();
    let mut h_d_flk = Sha256::new();
    for (raw, pre) in s20.iter().zip(s20_b58.iter()) {
        let eb = bs58::encode(raw).into_string();
        assert_eq!(&eb, pre, "short20 pre-encoded mismatch");
        let db = bs58::decode(&eb).into_vec().expect("short20 btc decode");
        assert_eq!(db.as_slice(), raw.as_slice());
        h_e_btc.update(eb.as_bytes());
        h_e_btc.update(b"\n");
        h_d_btc.update(&db);

        let ef = bs58::encode(raw)
            .with_alphabet(bs58::Alphabet::FLICKR)
            .into_string();
        let df = bs58::decode(&ef)
            .with_alphabet(bs58::Alphabet::FLICKR)
            .into_vec()
            .expect("short20 flk decode");
        assert_eq!(df.as_slice(), raw.as_slice());
        h_e_flk.update(ef.as_bytes());
        h_e_flk.update(b"\n");
        h_d_flk.update(&df);
    }
    report.push_str(&format!("short20_btc_enc\t{}\n", h_e_btc.finish_hex()));
    report.push_str(&format!("short20_btc_dec\t{}\n", h_d_btc.finish_hex()));
    report.push_str(&format!("short20_flk_enc\t{}\n", h_e_flk.finish_hex()));
    report.push_str(&format!("short20_flk_dec\t{}\n", h_d_flk.finish_hex()));

    let s32 = read_fixed_bin::<32>(&dir.join("short32.bin"));
    let s32_b58 = read_len_prefixed(&dir.join("short32.b58"));
    let mut h_e_btc = Sha256::new();
    let mut h_d_btc = Sha256::new();
    let mut h_e_flk = Sha256::new();
    let mut h_d_flk = Sha256::new();
    let mut f58_ebuf = [0u8; five8::BASE58_ENCODED_32_MAX_LEN];
    let mut f58_dbuf = [0u8; 32];
    let mut bs58_buf32 = [0u8; 44];
    let mut bs58_dec32 = [0u8; 64];
    for (raw, pre) in s32.iter().zip(s32_b58.iter()) {
        let eb = bs58::encode(raw).into_string();
        assert_eq!(&eb, pre, "short32 pre-encoded mismatch");
        let n = bs58::encode(raw).onto(&mut bs58_buf32[..]).unwrap();
        assert_eq!(&bs58_buf32[..n], pre.as_bytes(), "bs58 onto short32 mismatch");
        let db = bs58::decode(&eb).into_vec().expect("short32 btc decode");
        assert_eq!(db.as_slice(), raw.as_slice());
        let n = bs58::decode(pre).onto(&mut bs58_dec32[..]).unwrap();
        assert_eq!(&bs58_dec32[..n], raw.as_slice(), "bs58 onto decode32 mismatch");
        let flen = five8::encode_32(raw, &mut f58_ebuf) as usize;
        assert_eq!(&f58_ebuf[..flen], eb.as_bytes(), "five8 encode_32 mismatch");
        five8::decode_32(eb.as_bytes(), &mut f58_dbuf).expect("five8 decode_32");
        assert_eq!(&f58_dbuf, raw, "five8 decode_32 mismatch");
        h_e_btc.update(eb.as_bytes());
        h_e_btc.update(b"\n");
        h_d_btc.update(&db);

        let ef = bs58::encode(raw)
            .with_alphabet(bs58::Alphabet::FLICKR)
            .into_string();
        let df = bs58::decode(&ef)
            .with_alphabet(bs58::Alphabet::FLICKR)
            .into_vec()
            .expect("short32 flk decode");
        assert_eq!(df.as_slice(), raw.as_slice());
        h_e_flk.update(ef.as_bytes());
        h_e_flk.update(b"\n");
        h_d_flk.update(&df);
    }
    report.push_str(&format!("short32_btc_enc\t{}\n", h_e_btc.finish_hex()));
    report.push_str(&format!("short32_btc_dec\t{}\n", h_d_btc.finish_hex()));
    report.push_str(&format!("short32_flk_enc\t{}\n", h_e_flk.finish_hex()));
    report.push_str(&format!("short32_flk_dec\t{}\n", h_d_flk.finish_hex()));

    let s64 = read_fixed_bin::<64>(&dir.join("short64.bin"));
    let s64_b58 = read_len_prefixed(&dir.join("short64.b58"));
    let mut h_e_btc = Sha256::new();
    let mut h_d_btc = Sha256::new();
    let mut h_e_flk = Sha256::new();
    let mut h_d_flk = Sha256::new();
    let mut f58_ebuf64 = [0u8; five8::BASE58_ENCODED_64_MAX_LEN];
    let mut f58_dbuf64 = [0u8; 64];
    let mut bs58_buf64 = [0u8; 88];
    for (raw, pre) in s64.iter().zip(s64_b58.iter()) {
        let eb = bs58::encode(raw).into_string();
        assert_eq!(&eb, pre, "short64 pre-encoded mismatch");
        let n = bs58::encode(raw).onto(&mut bs58_buf64[..]).unwrap();
        assert_eq!(&bs58_buf64[..n], pre.as_bytes(), "bs58 onto short64 mismatch");
        let db = bs58::decode(&eb).into_vec().expect("short64 btc decode");
        assert_eq!(db.as_slice(), raw.as_slice());
        let flen = five8::encode_64(raw, &mut f58_ebuf64) as usize;
        assert_eq!(&f58_ebuf64[..flen], eb.as_bytes(), "five8 encode_64 mismatch");
        five8::decode_64(eb.as_bytes(), &mut f58_dbuf64).expect("five8 decode_64");
        assert_eq!(&f58_dbuf64, raw, "five8 decode_64 mismatch");
        h_e_btc.update(eb.as_bytes());
        h_e_btc.update(b"\n");
        h_d_btc.update(&db);

        let ef = bs58::encode(raw)
            .with_alphabet(bs58::Alphabet::FLICKR)
            .into_string();
        let df = bs58::decode(&ef)
            .with_alphabet(bs58::Alphabet::FLICKR)
            .into_vec()
            .expect("short64 flk decode");
        assert_eq!(df.as_slice(), raw.as_slice());
        h_e_flk.update(ef.as_bytes());
        h_e_flk.update(b"\n");
        h_d_flk.update(&df);
    }
    report.push_str(&format!("short64_btc_enc\t{}\n", h_e_btc.finish_hex()));
    report.push_str(&format!("short64_btc_dec\t{}\n", h_d_btc.finish_hex()));
    report.push_str(&format!("short64_flk_enc\t{}\n", h_e_flk.finish_hex()));
    report.push_str(&format!("short64_flk_dec\t{}\n", h_d_flk.finish_hex()));

    let large = read_tagged_bytes(&dir.join("large.bin"));
    let large_b58 = read_tagged_strings(&dir.join("large.b58"));
    let mut h_le = Sha256::new();
    let mut h_ld = Sha256::new();
    for ((a, raw), (a2, pre)) in large.iter().zip(large_b58.iter()) {
        assert_eq!(a, a2);
        let e = bs58::encode(raw).with_alphabet(alphabet_of(*a)).into_string();
        assert_eq!(&e, pre);
        let d = bs58::decode(&e)
            .with_alphabet(alphabet_of(*a))
            .into_vec()
            .expect("large decode");
        assert_eq!(d.as_slice(), raw.as_slice());
        h_le.update(e.as_bytes());
        h_le.update(b"\n");
        h_ld.update(&d);
    }
    report.push_str(&format!("large_enc\t{}\n", h_le.finish_hex()));
    report.push_str(&format!("large_dec\t{}\n", h_ld.finish_hex()));

    let boundary = read_tagged_bytes(&dir.join("boundary.bin"));
    let mut h_be = Sha256::new();
    let mut h_bd = Sha256::new();
    for (a, raw) in &boundary {
        let e = bs58::encode(raw).with_alphabet(alphabet_of(*a)).into_string();
        let d = bs58::decode(&e)
            .with_alphabet(alphabet_of(*a))
            .into_vec()
            .expect("boundary decode");
        assert_eq!(d.as_slice(), raw.as_slice());
        h_be.update(e.as_bytes());
        h_be.update(b"\n");
        h_bd.update(&d);
    }
    report.push_str(&format!("boundary_enc\t{}\n", h_be.finish_hex()));
    report.push_str(&format!("boundary_dec_rt\t{}\n", h_bd.finish_hex()));

    let boundary_dec = read_tagged_strings(&dir.join("boundary_dec.b58"));
    let mut h_bde = Sha256::new();
    for (a, s) in &boundary_dec {
        let d = bs58::decode(s)
            .with_alphabet(alphabet_of(*a))
            .into_vec()
            .expect("boundary_dec decode");
        let rt = bs58::encode(&d).with_alphabet(alphabet_of(*a)).into_string();
        assert_eq!(&rt, s, "boundary_dec canonical round-trip mismatch");
        h_bde.update(&(d.len() as u32).to_le_bytes());
        h_bde.update(&d);
    }
    report.push_str(&format!("boundary_dec_explicit\t{}\n", h_bde.finish_hex()));

    let invalid = read_tagged_strings(&dir.join("invalid.bin"));
    let mut refused = 0usize;
    let mut verdicts = String::new();
    for (i, (a, s)) in invalid.iter().enumerate() {
        let err = bs58::decode(s)
            .with_alphabet(alphabet_of(*a))
            .into_vec()
            .expect_err("invalid input must be refused");
        refused += 1;
        if i < 64 {
            verdicts.push_str(&format!("utf8_{i:02}\trefused:{}\n", bs58_err_tag(err)));
        }
    }
    let nonutf8 = read_tagged_bytes(&dir.join("invalid_nonutf8.bin"));
    let mut nonutf8_refused = 0usize;
    for (i, (a, raw)) in nonutf8.iter().enumerate() {
        let err = bs58::decode(raw)
            .with_alphabet(alphabet_of(*a))
            .into_vec()
            .expect_err("non-utf8 input must be refused");
        nonutf8_refused += 1;
        verdicts.push_str(&format!("nonutf8_{i:02}\trefused:{}\n", bs58_err_tag(err)));
    }
    report.push_str(&format!("invalid_refused\t{refused}\n"));
    report.push_str(&format!("nonutf8_refused\t{nonutf8_refused}\n"));
    fs::write(dir.join("peer.answers"), report).expect("write peer.answers");
    fs::write(dir.join("peer.verdicts"), verdicts).expect("write peer.verdicts");
}

fn encode_onto<const N: usize, const CAP: usize>(
    path: &Path,
    perf_dir: Option<&str>,
    mut acc: u64,
) -> (u64, u64, u64) {
    let items = read_fixed_bin::<N>(path);
    let mut buf = [0u8; CAP];
    let mut units = 0u64;
    perf_ctl(perf_dir, "enable\n");
    let t0 = Instant::now();
    for item in &items {
        let len = bs58::encode(black_box(item)).onto(&mut buf[..]).unwrap();
        acc = fold_bytes(acc, &buf[..len]);
        units += 1;
    }
    let ns = t0.elapsed().as_nanos() as u64;
    perf_ctl(perf_dir, "disable\n");
    (ns, units, acc)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: peer DIR generate|check|ENGINE OP [PERF_DIR]");
        std::process::exit(2);
    }
    let dir = Path::new(&args[1]);
    if args[2] == "generate" {
        generate(dir);
        return;
    }
    if args[2] == "check" {
        check(dir);
        return;
    }
    if args.len() < 4 {
        eprintln!("usage: peer DIR ENGINE OP [PERF_DIR]");
        std::process::exit(2);
    }
    let engine = args[2].as_str();
    let op = args[3].as_str();
    let perf_dir = args.get(4).map(|s| s.as_str());

    let mut units = 0u64;
    let mut acc = 14_695_981_039_346_656_037u64;
    let ns: u64;

    match (engine, op) {
        ("bs58", "encode-20") => {
            let items = read_fixed_bin::<20>(&dir.join("short20.bin"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let s = bs58::encode(black_box(item)).into_string();
                acc = fold_bytes(acc, s.as_bytes());
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "decode-20") => {
            let items = read_len_prefixed(&dir.join("short20.b58"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let v = bs58::decode(black_box(item.as_str())).into_vec().unwrap();
                acc = fold_bytes(acc, &v);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "encode-32") => {
            let items = read_fixed_bin::<32>(&dir.join("short32.bin"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let s = bs58::encode(black_box(item)).into_string();
                acc = fold_bytes(acc, s.as_bytes());
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58-onto", "encode-32-onto") => {
            (ns, units, acc) = encode_onto::<32, 44>(&dir.join("short32.bin"), perf_dir, acc);
        }
        ("bs58-onto", "encode-64-onto") => {
            (ns, units, acc) = encode_onto::<64, 88>(&dir.join("short64.bin"), perf_dir, acc);
        }
        ("five8", "encode-32") | ("five8", "encode-32-onto") => {
            let items = read_fixed_bin::<32>(&dir.join("short32.bin"));
            let mut buf = [0u8; five8::BASE58_ENCODED_32_MAX_LEN];
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let len = five8::encode_32(black_box(item), &mut buf) as usize;
                acc = fold_bytes(acc, &buf[..len]);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "decode-32") => {
            let items = read_len_prefixed(&dir.join("short32.b58"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let v = bs58::decode(black_box(item.as_str())).into_vec().unwrap();
                acc = fold_bytes(acc, &v);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58-onto", "decode-32-onto") => {
            let items = read_len_prefixed(&dir.join("short32.b58"));
            let mut buf = [0u8; 64];
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let len = bs58::decode(black_box(item.as_str())).onto(&mut buf[..]).unwrap();
                acc = fold_bytes(acc, &buf[..len]);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("five8", "decode-32") | ("five8", "decode-32-onto") => {
            let items = read_len_prefixed(&dir.join("short32.b58"));
            let mut buf = [0u8; 32];
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                five8::decode_32(black_box(item.as_bytes()), &mut buf).unwrap();
                acc = fold_bytes(acc, &buf);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "encode-64") => {
            let items = read_fixed_bin::<64>(&dir.join("short64.bin"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let s = bs58::encode(black_box(item)).into_string();
                acc = fold_bytes(acc, s.as_bytes());
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("five8", "encode-64") | ("five8", "encode-64-onto") => {
            let items = read_fixed_bin::<64>(&dir.join("short64.bin"));
            let mut buf = [0u8; five8::BASE58_ENCODED_64_MAX_LEN];
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let len = five8::encode_64(black_box(item), &mut buf) as usize;
                acc = fold_bytes(acc, &buf[..len]);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "decode-64") => {
            let items = read_len_prefixed(&dir.join("short64.b58"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                let v = bs58::decode(black_box(item.as_str())).into_vec().unwrap();
                acc = fold_bytes(acc, &v);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("five8", "decode-64") => {
            let items = read_len_prefixed(&dir.join("short64.b58"));
            let mut buf = [0u8; 64];
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for item in &items {
                five8::decode_64(black_box(item.as_bytes()), &mut buf).unwrap();
                acc = fold_bytes(acc, &buf);
                units += 1;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "encode-large") => {
            let items = read_tagged_bytes(&dir.join("large.bin"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for (a, item) in &items {
                let s = bs58::encode(black_box(item.as_slice()))
                    .with_alphabet(alphabet_of(*a))
                    .into_string();
                acc = fold_bytes(acc, s.as_bytes());
                units += item.len() as u64;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "decode-large") => {
            let items = read_tagged_strings(&dir.join("large.b58"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for (a, item) in &items {
                let v = bs58::decode(black_box(item.as_str()))
                    .with_alphabet(alphabet_of(*a))
                    .into_vec()
                    .unwrap();
                acc = fold_bytes(acc, &v);
                units += v.len() as u64;
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        ("bs58", "refuse") => {
            let items = read_tagged_strings(&dir.join("invalid.bin"));
            perf_ctl(perf_dir, "enable\n");
            let t0 = Instant::now();
            for _ in 0..REFUSE_PASSES {
                for (i, (a, item)) in items.iter().enumerate() {
                    if bs58::decode(black_box(item.as_str()))
                        .with_alphabet(alphabet_of(*a))
                        .into_vec()
                        .is_ok()
                    {
                        panic!("invalid item {i} accepted");
                    }
                    acc = mix64(acc, i as u64);
                    units += 1;
                }
            }
            ns = t0.elapsed().as_nanos() as u64;
            perf_ctl(perf_dir, "disable\n");
        }
        _ => {
            eprintln!("unsupported engine/op: {engine} {op}");
            std::process::exit(2);
        }
    }

    let digest = Sha256::hex(format!("{units}:{acc}").as_bytes());
    println!(
        "{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{digest}\",\"kernel_ns\":{ns}}}"
    );
}
