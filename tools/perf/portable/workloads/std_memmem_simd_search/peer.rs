use memchr::{memchr, memrchr, memmem};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x4d454d53;
const ACC_INIT: u64 = 0xcbf29ce484222325;
const MIX_MUL: u64 = 0x9e3779b97f4a7c15;
const MISS_TAG: u64 = u64::MAX;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}

#[inline(always)]
fn mix(acc: u64, val: u64) -> u64 {
    (acc ^ val).wrapping_mul(MIX_MUL)
}

#[inline(always)]
fn record_opt(acc: &mut u64, matches: &mut u64, found: Option<usize>) {
    match found {
        Some(at) => {
            *matches += 1;
            *acc = mix(*acc, (at as u64).wrapping_add(1));
        }
        None => {
            *acc = mix(*acc, MISS_TAG);
        }
    }
}

fn sha256_hex(data: &[u8]) -> String {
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
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut buf = Vec::with_capacity((data.len() + 9 + 63) & !63);
    buf.extend_from_slice(data);
    buf.push(0x80);
    while buf.len() % 64 != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());
    for block in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let delta = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(delta[i]);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        hex.push_str(&format!("{word:08x}"));
    }
    hex
}

fn write_pack(path: &Path, items: &[Vec<u8>]) {
    let total_payload: usize = items.iter().map(|x| x.len()).sum();
    let mut out = Vec::with_capacity(4 + 4 * items.len() + total_payload);
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        out.extend_from_slice(&(item.len() as u32).to_le_bytes());
    }
    for item in items {
        out.extend_from_slice(item);
    }
    fs::write(path, out).unwrap();
}

struct Pack {
    payload: Vec<u8>,
    spans: Vec<(usize, usize)>,
}

impl Pack {
    fn load(path: &Path) -> Self {
        let raw = fs::read(path).unwrap();
        assert!(raw.len() >= 4);
        let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
        let header_end = 4 + 4 * count;
        assert!(raw.len() >= header_end);
        let mut spans = Vec::with_capacity(count);
        let mut off = 0usize;
        for i in 0..count {
            let len = u32::from_le_bytes(raw[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
            spans.push((off, off + len));
            off += len;
        }
        assert_eq!(header_end + off, raw.len());
        let payload = raw[header_end..].to_vec();
        Self { payload, spans }
    }

    #[inline(always)]
    fn slice(&self, idx: usize) -> &[u8] {
        let (s, e) = self.spans[idx];
        &self.payload[s..e]
    }
}

fn prose_needles() -> Vec<Vec<u8>> {
    // 7 lengths (1, 2, 4, 8, 16, 32, 64) x 3 categories (rare, common, absent) = 21 needles.
    // All valid ASCII/UTF-8; '@' never appears in generated prose or logs.
    let list: [&[u8]; 21] = [
        // len 1
        b"~",
        b"e",
        b"@",
        // len 2
        b"qx",
        b"th",
        b"zq",
        // len 4
        b"QX7Z",
        b"the ",
        b"ZQ9X",
        // len 8
        b"QX7Z-99!",
        b"\"status\"",
        b"ZQ9X-00!",
        // len 16
        b"QX7Z-trace-9981!",
        b"\"method\":\"POST\",",
        b"ZQ9X-never-0000!",
        // len 32
        b"QX7Z-rare-marker-in-english-log!",
        b"\"lvl\":\"info\",\"method\":\"POST\",\"p\"",
        b"ZQ9X-absent-needle-thirtytwo-00!",
        // len 64
        b"QX7Z-rare-sixty-four-byte-marker-injected-late-in-haystack-9981!",
        b"\"ts\":\"2026-12-29T09:12:34Z\",\"lvl\":\"info\",\"method\":\"POST\",\"p\":\"/a",
        b"ZQ9X-absent-sixty-four-byte-pattern-that-never-appears-anywhere!",
    ];
    let expected = [1, 1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64];
    for (n, &len) in list.iter().zip(expected.iter()) {
        assert_eq!(n.len(), len);
    }
    list.iter().map(|s| s.to_vec()).collect()
}

fn make_rep(fill: u8, last: u8, len: usize) -> Vec<u8> {
    let mut v = vec![fill; len];
    v[len - 1] = last;
    v
}

fn make_dna_needle(len: usize, end_byte: u8) -> Vec<u8> {
    let base = b"ACGT";
    let mut v = Vec::with_capacity(len);
    for i in 0..len {
        v.push(base[i & 3]);
    }
    if len >= 4 {
        v[0] = b'Z';
    }
    v[len - 1] = end_byte;
    v
}

fn make_bin_needle(len: usize, end_byte: u8) -> Vec<u8> {
    let pat: [u8; 4] = [0x00, 0xaa, 0x55, 0xff];
    let mut v = Vec::with_capacity(len);
    for i in 0..len {
        v.push(pat[i & 3]);
    }
    if len >= 4 {
        v[1] = 0xfd;
    }
    v[len - 1] = end_byte;
    v
}

fn pathological_needles() -> Vec<Vec<u8>> {
    // 7 lengths (1, 2, 4, 8, 16, 32, 64) x 4 (aaaa-hit, dna-hit, bin-hit, absent) = 28 needles.
    let mut out = Vec::with_capacity(28);
    // len 1
    out.push(vec![b'b']);
    out.push(vec![b'W']);
    out.push(vec![0xfe]);
    out.push(vec![0x7f]);
    for &len in &[2usize, 4, 8, 16, 32, 64] {
        out.push(make_rep(b'a', b'b', len));
        out.push(make_dna_needle(len, b'W'));
        out.push(make_bin_needle(len, 0xfe));
        out.push(make_rep(b'a', b'd', len));
    }
    out
}

fn short_needles() -> Vec<Vec<u8>> {
    // 7 lengths (1, 2, 4, 8, 16, 32, 64) x 2 (present, absent) = 14 needles.
    let list: [&[u8]; 14] = [
        b":",
        b"@",
        b"\r\n",
        b"@!",
        b"json",
        b"ZQ9X",
        b"charset=",
        b"NOTFOUND",
        b"application/json",
        b"ZQ9X-absent-0000",
        b"stale-while-revalidate=60; x-pad",
        b"ZQ9X-absent-needle-thirtytwo-00!",
        b"hirsel-http/1.0 (linux x86_64) bench-short-header-token-01234567",
        b"ZQ9X-absent-sixty-four-byte-pattern-that-never-appears-anywhere!",
    ];
    let expected = [1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 32, 32, 64, 64];
    for (n, &len) in list.iter().zip(expected.iter()) {
        assert_eq!(n.len(), len);
    }
    list.iter().map(|s| s.to_vec()).collect()
}

fn inject(buf: &mut [u8], pos: usize, needle: &[u8]) {
    if pos + needle.len() <= buf.len() {
        buf[pos..pos + needle.len()].copy_from_slice(needle);
    }
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(SEED);

    // 1. Prose & HTTP/JSON logs: 16 haystacks x 768 KiB = 12 MiB (valid ASCII/UTF-8)
    let words: [&[u8]; 64] = [
        b"the", b"of", b"and", b"to", b"in", b"that", b"is", b"for",
        b"with", b"on", b"as", b"by", b"this", b"from", b"at", b"which",
        b"system", b"stream", b"buffer", b"search", b"needle", b"index", b"block", b"frame",
        b"packet", b"header", b"router", b"parser", b"worker", b"kernel", b"vector", b"memory",
        b"cache", b"prefix", b"suffix", b"window", b"offset", b"marker", b"record", b"signal",
        b"status", b"client", b"server", b"method", b"length", b"digest", b"verify", b"output",
        b"engine", b"scalar", b"branch", b"target", b"lookup", b"cursor", b"region", b"layout",
        b"encode", b"decode", b"string", b"binary", b"sample", b"metric", b"cycles", b"bounds",
    ];
    let methods: [&[u8]; 4] = [b"GET", b"POST", b"PUT", b"DELETE"];
    let levels: [&[u8]; 4] = [b"info", b"warn", b"debug", b"trace"];
    let paths: [&[u8]; 4] = [b"/api/v2/items/", b"/v1/orders/", b"/health/ready/", b"/metrics/cpu/"];
    let p_needles = prose_needles();
    let prose_size = 768 * 1024;
    let mut prose_hays = Vec::with_capacity(16);
    for h in 0..16usize {
        let mut buf = Vec::with_capacity(prose_size + 256);
        if h < 8 {
            let mut line_words = 0u32;
            while buf.len() < prose_size {
                let w = words[(rng.next() & 63) as usize];
                buf.extend_from_slice(w);
                line_words += 1;
                if line_words == 12 {
                    buf.extend_from_slice(b".\n");
                    line_words = 0;
                } else if (rng.next() & 7) == 0 {
                    buf.extend_from_slice(b", ");
                } else {
                    buf.push(b' ');
                }
            }
            buf.truncate(prose_size);
        } else {
            let mut line_idx = 0u64;
            while buf.len() < prose_size {
                if (line_idx & 31) == 7 {
                    buf.extend_from_slice(
                        b"{\"ts\":\"2026-12-29T09:12:34Z\",\"lvl\":\"info\",\"method\":\"POST\",\"p\":\"/api/v2/items/4821\",\"status\":200,\"lat_us\":318}\n",
                    );
                } else {
                    let m = methods[(rng.next() & 3) as usize];
                    let lvl = levels[(rng.next() & 3) as usize];
                    let p = paths[(rng.next() & 3) as usize];
                    let id = rng.next() % 10000;
                    let code = if (rng.next() & 7) == 0 { 404 } else { 200 };
                    let lat = 50 + (rng.next() % 900);
                    let line = format!(
                        "{{\"ts\":\"2026-12-29T09:12:{:02}Z\",\"lvl\":\"{}\",\"method\":\"{}\",\"p\":\"{}{}\",\"status\":{},\"lat_us\":{}}}\n",
                        line_idx % 60,
                        std::str::from_utf8(lvl).unwrap(),
                        std::str::from_utf8(m).unwrap(),
                        std::str::from_utf8(p).unwrap(),
                        id,
                        code,
                        lat,
                    );
                    buf.extend_from_slice(line.as_bytes());
                }
                line_idx += 1;
            }
            buf.truncate(prose_size);
        }
        // Inject '^' early (~14%) for reverse-scan coverage (absent after 14%).
        inject(&mut buf, (prose_size * 14) / 100 + h * 17, b"^");
        // Inject rare needles late (~78%..94%) on even haystacks (or most haystacks).
        for (k, &ni) in [0usize, 3, 6, 9, 12, 15, 18].iter().enumerate() {
            if (h + k) % 3 != 0 {
                let pos = (prose_size * (78 + k * 2)) / 100 + h * 31;
                inject(&mut buf, pos, &p_needles[ni]);
            }
        }
        assert!(std::str::from_utf8(&buf).is_ok());
        prose_hays.push(buf);
    }
    write_pack(&root.join("prose.bin"), &prose_hays);
    write_pack(&root.join("prose.needles"), &p_needles);

    // 2. Pathological repetitive binary/DNA haystacks: 12 x 1 MiB = 12 MiB
    let path_needles = pathological_needles();
    let path_size = 1024 * 1024;
    let mut path_hays = Vec::with_capacity(12);
    for h in 0..12usize {
        let mut buf = vec![0u8; path_size];
        if h < 4 {
            // aaaa...ab with false-positive near-matches aa...ac every 512 bytes
            buf.fill(b'a');
            let mut p = 256usize;
            while p + 64 < path_size {
                buf[p + 63] = if (rng.next() & 1) == 0 { b'c' } else { b'x' };
                p += 512;
            }
            if h % 2 == 0 {
                let pos = (path_size * 88) / 100 + h * 13;
                inject(&mut buf, pos, &path_needles[24]); // 63*'a' + 'b' (also contains shorter aa..ab!)
            }
        } else if h < 8 {
            // Periodic 4-byte DNA ACGT with high rare-pair (Z..W) false-positive prefix collisions
            let dna = b"ACGT";
            for (i, slot) in buf.iter_mut().enumerate() {
                *slot = dna[i & 3];
            }
            let mut p = 128usize;
            while p + 80 < path_size {
                // Match both rare probe bytes (Z at +0 and W at +63 or +31) while differing inside!
                buf[p] = b'Z';
                buf[p + 17] = b'X';
                buf[p + 31] = b'W';
                buf[p + 63] = b'W';
                p += 384;
            }
            if h % 2 == 0 {
                let pos = (path_size * 86) / 100 + h * 19;
                inject(&mut buf, pos, &path_needles[25]); // 64 B DNA needle
                inject(&mut buf, pos + 128, &path_needles[21]); // 32 B DNA needle
                inject(&mut buf, pos + 256, &path_needles[17]); // 16 B DNA needle
                inject(&mut buf, pos + 384, &path_needles[13]); // 8 B DNA needle
                inject(&mut buf, pos + 448, &path_needles[9]); // 4 B DNA needle
            }
        } else {
            // Repetitive binary 4-byte pattern [0x00, 0xaa, 0x55, 0xff] with false-positive collisions
            let pat: [u8; 4] = [0x00, 0xaa, 0x55, 0xff];
            for (i, slot) in buf.iter_mut().enumerate() {
                *slot = pat[i & 3];
            }
            let mut p = 192usize;
            while p + 80 < path_size {
                buf[p + 1] = 0xfd;
                buf[p + 19] = 0x11;
                buf[p + 31] = 0xfe;
                buf[p + 63] = 0xfe;
                p += 384;
            }
            if h % 2 == 0 {
                let pos = (path_size * 84) / 100 + h * 23;
                inject(&mut buf, pos, &path_needles[26]); // 64 B bin needle
                inject(&mut buf, pos + 128, &path_needles[22]); // 32 B bin needle
                inject(&mut buf, pos + 256, &path_needles[18]); // 16 B bin needle
                inject(&mut buf, pos + 384, &path_needles[14]); // 8 B bin needle
                inject(&mut buf, pos + 448, &path_needles[10]); // 4 B bin needle
            }
        }
        path_hays.push(buf);
    }
    write_pack(&root.join("pathological.bin"), &path_hays);
    write_pack(&root.join("pathological.needles"), &path_needles);

    // 3. 131,072 short 16 B..128 B HTTP header buffers (~9.0 MiB, all valid ASCII/UTF-8)
    let s_needles = short_needles();
    let templates: [&[u8]; 6] = [
        b"X-Request-Id: 4d454d53-9f2a-81c4-0001-abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123",
        b"Content-Type: application/json; charset=utf-8; boundary=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef01234567",
        b"Cache-Control: max-age=3600, stale-while-revalidate=60; x-pad=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef01",
        b"User-Agent: hirsel-http/1.0 (linux x86_64) bench-short-header-token-0123456789abcdef0123456789abcdef0123456789abcdef0123456789ab",
        b"X-Forwarded-For: 10.24.18.92, 198.51.100.14; proto=https; host=edge-0123456789abcdef0123456789abcdef0123456789abcdef0123456789ab",
        b"Authorization: Bearer tok_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef01234567",
    ];
    let hex = b"0123456789abcdef";
    let mut short_hays = Vec::with_capacity(131_072);
    for i in 0..131_072usize {
        let target_len = 16 + ((rng.next() % 113) as usize); // 16..=128
        let tmpl = templates[(rng.next() % 6) as usize];
        let mut buf = Vec::with_capacity(target_len);
        buf.extend_from_slice(&tmpl[..target_len - 2]);
        // Mutate a couple of trailing bytes before \r\n with deterministic hex while preserving tokens
        if target_len >= 24 && (i & 7) == 0 {
            let v = rng.next();
            buf[target_len - 4] = hex[(v & 15) as usize];
            buf[target_len - 3] = hex[((v >> 4) & 15) as usize];
        }
        if (i & 511) == 511 {
            buf[target_len - 3] = b'~';
        }
        buf.extend_from_slice(b"\r\n");
        assert_eq!(buf.len(), target_len);
        assert!(std::str::from_utf8(&buf).is_ok());
        short_hays.push(buf);
    }
    write_pack(&root.join("short.bin"), &short_hays);
    write_pack(&root.join("short.needles"), &s_needles);

    // 4. Edge-case oracle pack: empty, 1..512 boundary sizes, overlapping patterns, space-at-end, >64B needles
    let mut edge_hays: Vec<Vec<u8>> = Vec::new();
    for &len in &[
        0usize, 1, 2, 3, 4, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 128, 129, 159, 160,
        161, 256, 512,
    ] {
        let mut b = vec![b'a'; len];
        if len > 0 {
            b[len / 2] = b'b';
            b[len - 1] = b'c';
        }
        edge_hays.push(b);
    }
    edge_hays.push(b"abababababababa".to_vec());
    edge_hays.push(b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaab".to_vec());
    edge_hays.push(b" a  ab ab  a  ab ab ".to_vec());
    let mut long_edge = vec![b'x'; 256];
    for i in 0..96 {
        long_edge[100 + i] = b'A' + ((i % 26) as u8);
    }
    edge_hays.push(long_edge);
    let mut n96 = Vec::with_capacity(96);
    for i in 0..96 {
        n96.push(b'A' + ((i % 26) as u8));
    }
    let edge_needles: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"a".to_vec(),
        b"b".to_vec(),
        b"c".to_vec(),
        b"z".to_vec(),
        b"aa".to_vec(),
        b"ab".to_vec(),
        b"aba".to_vec(),
        b" a ".to_vec(),
        b" ab".to_vec(),
        b"ab ".to_vec(),
        b"aaaaab".to_vec(),
        n96,
    ];
    write_pack(&root.join("edge.bin"), &edge_hays);
    write_pack(&root.join("edge.needles"), &edge_needles);
}

fn push_opt_u64(out: &mut Vec<u8>, v: Option<usize>) {
    let raw = match v {
        Some(at) => at as u64,
        None => u64::MAX,
    };
    out.extend_from_slice(&raw.to_le_bytes());
}

fn check(root: &Path) {
    let prose = Pack::load(&root.join("prose.bin"));
    let prose_n = Pack::load(&root.join("prose.needles"));
    let path = Pack::load(&root.join("pathological.bin"));
    let path_n = Pack::load(&root.join("pathological.needles"));
    let short = Pack::load(&root.join("short.bin"));
    let short_n = Pack::load(&root.join("short.needles"));
    let edge = Pack::load(&root.join("edge.bin"));
    let edge_n = Pack::load(&root.join("edge.needles"));

    // 1. Prose oracle: memchr, memrchr, Finder::find, FinderRev::rfind, find_iter (non-overlapping)
    let mut out_prose = Vec::new();
    let prose_bytes = [b'~', b'^', b'e', b'\n', b':', b'@'];
    for &b in &prose_bytes {
        for i in 0..prose.spans.len() {
            let hay = prose.slice(i);
            push_opt_u64(&mut out_prose, memchr(b, hay));
            push_opt_u64(&mut out_prose, memrchr(b, hay));
        }
    }
    for ni in 0..prose_n.spans.len() {
        let needle = prose_n.slice(ni);
        let finder = memmem::Finder::new(needle);
        let rfinder = memmem::FinderRev::new(needle);
        for hi in 0..prose.spans.len() {
            let hay = prose.slice(hi);
            push_opt_u64(&mut out_prose, finder.find(hay));
            push_opt_u64(&mut out_prose, rfinder.rfind(hay));
        }
    }
    // Full non-overlapping hit offset stream on prose haystacks 0, 1, 8, 9 across all 21 needles
    for &hi in &[0usize, 1, 8, 9] {
        let hay = prose.slice(hi);
        for ni in 0..prose_n.spans.len() {
            let needle = prose_n.slice(ni);
            let finder = memmem::Finder::new(needle);
            let mut cnt = 0u64;
            for at in finder.find_iter(hay) {
                out_prose.extend_from_slice(&(at as u64).to_le_bytes());
                cnt += 1;
            }
            out_prose.extend_from_slice(&cnt.to_le_bytes());
        }
    }
    fs::write(root.join("peer.prose.offsets"), out_prose).unwrap();

    // 2. Pathological oracle: memchr, memrchr, Finder::find, non-overlapping find_iter
    let mut out_path = Vec::new();
    let path_bytes = [b'b', b'W', 0xfe, b'Z', b'a', 0x7f];
    for &b in &path_bytes {
        for hi in 0..path.spans.len() {
            let hay = path.slice(hi);
            push_opt_u64(&mut out_path, memchr(b, hay));
            push_opt_u64(&mut out_path, memrchr(b, hay));
        }
    }
    for ni in 0..path_n.spans.len() {
        let needle = path_n.slice(ni);
        let finder = memmem::Finder::new(needle);
        for hi in 0..path.spans.len() {
            let hay = path.slice(hi);
            push_opt_u64(&mut out_path, finder.find(hay));
        }
    }
    // Hit iteration on pathological haystacks 0, 4, 8 for rare needles
    for &hi in &[0usize, 4, 8] {
        let hay = path.slice(hi);
        for &ni in &[0usize, 1, 2, 4, 5, 6, 8, 9, 10, 24, 25, 26] {
            let needle = path_n.slice(ni);
            let finder = memmem::Finder::new(needle);
            let mut cnt = 0u64;
            for at in finder.find_iter(hay) {
                out_path.extend_from_slice(&(at as u64).to_le_bytes());
                cnt += 1;
            }
            out_path.extend_from_slice(&cnt.to_le_bytes());
        }
    }
    fs::write(root.join("peer.pathological.offsets"), out_path).unwrap();

    // 3. Short headers oracle (all 131,072 buffers): memchr, memrchr, Finder::find, find_iter
    let mut out_short = Vec::new();
    let short_bytes = [b':', b'\n', b';', b'z', b'~', b'@'];
    for &b in &short_bytes {
        for hi in 0..short.spans.len() {
            let hay = short.slice(hi);
            push_opt_u64(&mut out_short, memchr(b, hay));
            push_opt_u64(&mut out_short, memrchr(b, hay));
        }
    }
    for ni in 0..short_n.spans.len() {
        let needle = short_n.slice(ni);
        let finder = memmem::Finder::new(needle);
        for hi in 0..short.spans.len() {
            push_opt_u64(&mut out_short, finder.find(short.slice(hi)));
        }
    }
    // Non-overlapping hit iteration on first 4096 short headers across present needles
    for ni in (0..short_n.spans.len()).step_by(2) {
        let needle = short_n.slice(ni);
        let finder = memmem::Finder::new(needle);
        for hi in 0..4096usize {
            let hay = short.slice(hi);
            let mut cnt = 0u64;
            for at in finder.find_iter(hay) {
                out_short.extend_from_slice(&(at as u64).to_le_bytes());
                cnt += 1;
            }
            out_short.extend_from_slice(&cnt.to_le_bytes());
        }
    }
    fs::write(root.join("peer.short.offsets"), out_short).unwrap();

    // 4. Edge-case oracle: empty needle, all starts, single-byte, Finder, FinderRev, non-overlapping & overlapping iter
    let mut out_edge = Vec::new();
    for hi in 0..edge.spans.len() {
        let hay = edge.slice(hi);
        for &b in &[b'a', b'b', b'c', b'z', b' '] {
            push_opt_u64(&mut out_edge, memchr(b, hay));
            push_opt_u64(&mut out_edge, memrchr(b, hay));
        }
        for ni in 0..edge_n.spans.len() {
            let needle = edge_n.slice(ni);
            let finder = memmem::Finder::new(needle);
            let rfinder = memmem::FinderRev::new(needle);
            let starts = [0usize, hay.len() / 2, hay.len()];
            for &st in &starts {
                push_opt_u64(&mut out_edge, finder.find(&hay[st..]).map(|o| st + o));
            }
            push_opt_u64(&mut out_edge, rfinder.rfind(hay));
            // Non-overlapping
            let mut cnt = 0u64;
            for at in finder.find_iter(hay) {
                out_edge.extend_from_slice(&(at as u64).to_le_bytes());
                cnt += 1;
            }
            out_edge.extend_from_slice(&cnt.to_le_bytes());
            // Overlapping (for non-empty needles)
            if !needle.is_empty() {
                let mut from = 0usize;
                let mut ocnt = 0u64;
                while from <= hay.len() {
                    let Some(rel) = finder.find(&hay[from..]) else {
                        break;
                    };
                    let at = from + rel;
                    out_edge.extend_from_slice(&(at as u64).to_le_bytes());
                    ocnt += 1;
                    from = at + 1;
                }
                out_edge.extend_from_slice(&ocnt.to_le_bytes());
            }
        }
    }
    fs::write(root.join("peer.edge.offsets"), out_edge).unwrap();
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    let Some(dir) = dir else { return };
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap();
    ctl.write_all(command).unwrap();
    drop(ctl);
    let mut got = [0u8; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut got)
        .unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn timed(dir: Option<&Path>, work: impl FnOnce()) -> u128 {
    perf_ctl(dir, b"enable\n");
    let begin = Instant::now();
    work();
    let ns = begin.elapsed().as_nanos();
    perf_ctl(dir, b"disable\n");
    ns
}

fn run_byte_fwd(prose: &Pack, path: &Pack, short: &Pack, out: &mut Vec<u8>) -> (u64, u64) {
    let prose_bytes = [b'~', b'^', b'e', b'\n', b':', b'@'];
    let path_bytes = [b'b', b'W', 0xfe, b'Z', b'a', 0x7f];
    let short_bytes = [b':', b'\n', b';', b'z', b'~', b'@'];
    let mut total_matches = 0u64;
    let mut units = 0u64;
    for _pass in 0..4 {
        for &b in &prose_bytes {
            let mut acc = ACC_INIT;
            let mut m = 0u64;
            for i in 0..prose.spans.len() {
                let hay = prose.slice(i);
                units += hay.len() as u64;
                record_opt(&mut acc, &mut m, memchr(b, hay));
            }
            total_matches += m;
            out.extend_from_slice(&acc.to_le_bytes());
        }
        for &b in &path_bytes {
            let mut acc = ACC_INIT;
            let mut m = 0u64;
            for i in 0..path.spans.len() {
                let hay = path.slice(i);
                units += hay.len() as u64;
                record_opt(&mut acc, &mut m, memchr(b, hay));
            }
            total_matches += m;
            out.extend_from_slice(&acc.to_le_bytes());
        }
        for &b in &short_bytes {
            let mut acc = ACC_INIT;
            let mut m = 0u64;
            for i in 0..short.spans.len() {
                let hay = short.slice(i);
                units += hay.len() as u64;
                record_opt(&mut acc, &mut m, memchr(b, hay));
            }
            total_matches += m;
            out.extend_from_slice(&acc.to_le_bytes());
        }
    }
    (units, total_matches)
}

fn run_byte_rev(prose: &Pack, short: &Pack, out: &mut Vec<u8>) -> (u64, u64) {
    let prose_bytes = [b'^', b'~', b'e', b'\n', b':', b'@'];
    let short_bytes = [b':', b'\n', b';', b'z', b'~', b'@'];
    let mut total_matches = 0u64;
    let mut units = 0u64;
    for _pass in 0..4 {
        for &b in &prose_bytes {
            let mut acc = ACC_INIT;
            let mut m = 0u64;
            for i in 0..prose.spans.len() {
                let hay = prose.slice(i);
                units += hay.len() as u64;
                record_opt(&mut acc, &mut m, memrchr(b, hay));
            }
            total_matches += m;
            out.extend_from_slice(&acc.to_le_bytes());
        }
        for &b in &short_bytes {
            let mut acc = ACC_INIT;
            let mut m = 0u64;
            for i in 0..short.spans.len() {
                let hay = short.slice(i);
                units += hay.len() as u64;
                record_opt(&mut acc, &mut m, memrchr(b, hay));
            }
            total_matches += m;
            out.extend_from_slice(&acc.to_le_bytes());
        }
    }
    (units, total_matches)
}

fn run_find_prepared(
    pack: &Pack,
    finders: &[memmem::Finder<'_>],
    passes: usize,
    per_search: bool,
    out: &mut Vec<u8>,
) -> (u64, u64) {
    let mut total_matches = 0u64;
    let mut units = 0u64;
    for _ in 0..passes {
        for finder in finders {
            let mut acc = ACC_INIT;
            let mut m = 0u64;
            for i in 0..pack.spans.len() {
                let hay = pack.slice(i);
                units += if per_search { 1 } else { hay.len() as u64 };
                record_opt(&mut acc, &mut m, finder.find(hay));
            }
            total_matches += m;
            out.extend_from_slice(&acc.to_le_bytes());
        }
    }
    (units, total_matches)
}

fn run_hits_iter(
    prose: &Pack,
    prose_finders: &[memmem::Finder<'_>],
    short: &Pack,
    short_finders: &[memmem::Finder<'_>],
    out: &mut Vec<u8>,
) -> (u64, u64) {
    let mut total_matches = 0u64;
    let mut units = 0u64;
    let prose_hays = [0usize, 1, 8, 9];
    for finder in prose_finders {
        let mut acc = ACC_INIT;
        let mut m = 0u64;
        for &hi in &prose_hays {
            let hay = prose.slice(hi);
            units += hay.len() as u64;
            for at in finder.find_iter(hay) {
                m += 1;
                acc = mix(acc, (at as u64).wrapping_add(1));
            }
            acc = mix(acc, MISS_TAG);
        }
        total_matches += m;
        out.extend_from_slice(&acc.to_le_bytes());
    }
    for finder in short_finders {
        let mut acc = ACC_INIT;
        let mut m = 0u64;
        for hi in 0..short.spans.len() {
            let hay = short.slice(hi);
            units += hay.len() as u64;
            for at in finder.find_iter(hay) {
                m += 1;
                acc = mix(acc, (at as u64).wrapping_add(1));
            }
            acc = mix(acc, MISS_TAG);
        }
        total_matches += m;
        out.extend_from_slice(&acc.to_le_bytes());
    }
    (units, total_matches)
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let row = args[2].as_str();
    match row {
        "generate" => return generate(root),
        "check" => return check(root),
        _ => {}
    }
    let dir = args
        .get(3)
        .map(Path::new)
        .filter(|at| at.join("perf.ctl").exists());
    let mut out = vec![1u8; 4096];
    out.clear();
    let (units, matches, ns) = match row {
        "byte_fwd" => {
            let prose = Pack::load(&root.join("prose.bin"));
            let path = Pack::load(&root.join("pathological.bin"));
            let short = Pack::load(&root.join("short.bin"));
            let mut u = 0;
            let mut m = 0;
            let ns = timed(dir, || {
                let res = run_byte_fwd(&prose, &path, &short, &mut out);
                u = res.0;
                m = res.1;
            });
            (u, m, ns)
        }
        "byte_rev" => {
            let prose = Pack::load(&root.join("prose.bin"));
            let short = Pack::load(&root.join("short.bin"));
            assert!(std::str::from_utf8(&prose.payload).is_ok());
            assert!(std::str::from_utf8(&short.payload).is_ok());
            let mut u = 0;
            let mut m = 0;
            let ns = timed(dir, || {
                let res = run_byte_rev(&prose, &short, &mut out);
                u = res.0;
                m = res.1;
            });
            (u, m, ns)
        }
        "find_prose" => {
            let prose = Pack::load(&root.join("prose.bin"));
            let needles = Pack::load(&root.join("prose.needles"));
            let finders: Vec<_> = (0..needles.spans.len())
                .map(|i| memmem::Finder::new(needles.slice(i)))
                .collect();
            let mut u = 0;
            let mut m = 0;
            let ns = timed(dir, || {
                let res = run_find_prepared(&prose, &finders, 2, false, &mut out);
                u = res.0;
                m = res.1;
            });
            (u, m, ns)
        }
        "find_pathological" => {
            let path = Pack::load(&root.join("pathological.bin"));
            let needles = Pack::load(&root.join("pathological.needles"));
            // Multi-byte needles (indices 4..28: lengths 2, 4, 8, 16, 32, 64)
            let finders: Vec<_> = (4..needles.spans.len())
                .map(|i| memmem::Finder::new(needles.slice(i)))
                .collect();
            let mut u = 0;
            let mut m = 0;
            let ns = timed(dir, || {
                let res = run_find_prepared(&path, &finders, 1, false, &mut out);
                u = res.0;
                m = res.1;
            });
            (u, m, ns)
        }
        "find_short" => {
            let short = Pack::load(&root.join("short.bin"));
            let needles = Pack::load(&root.join("short.needles"));
            let finders: Vec<_> = (0..needles.spans.len())
                .map(|i| memmem::Finder::new(needles.slice(i)))
                .collect();
            let mut u = 0;
            let mut m = 0;
            let ns = timed(dir, || {
                let res = run_find_prepared(&short, &finders, 1, true, &mut out);
                u = res.0;
                m = res.1;
            });
            (u, m, ns)
        }
        "hits_iter" => {
            let prose = Pack::load(&root.join("prose.bin"));
            let prose_n = Pack::load(&root.join("prose.needles"));
            let short = Pack::load(&root.join("short.bin"));
            let short_n = Pack::load(&root.join("short.needles"));
            // 14 prose needles (2 per length: rare + common) and 7 present short needles
            let prose_indices = [0usize, 1, 3, 4, 6, 7, 9, 10, 12, 13, 15, 16, 18, 19];
            let prose_finders: Vec<_> = prose_indices
                .iter()
                .map(|&i| memmem::Finder::new(prose_n.slice(i)))
                .collect();
            let short_finders: Vec<_> = (0..short_n.spans.len())
                .step_by(2)
                .map(|i| memmem::Finder::new(short_n.slice(i)))
                .collect();
            let mut u = 0;
            let mut m = 0;
            let ns = timed(dir, || {
                let res = run_hits_iter(&prose, &prose_finders, &short, &short_finders, &mut out);
                u = res.0;
                m = res.1;
            });
            (u, m, ns)
        }
        _ => panic!("unknown row: {row}"),
    };
    let digest = sha256_hex(&out);
    println!(
        r#"{{"op":"{row}","units":{units},"matches":{matches},"digest":"{digest}","kernel_ns":{ns}}}"#
    );
}
