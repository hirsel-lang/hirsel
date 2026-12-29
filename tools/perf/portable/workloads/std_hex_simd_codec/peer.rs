use faster_hex::{hex_check, hex_decode, hex_decode_array, hex_encode, hex_encode_upper, hex_string, hex_string_upper, hex_validate, Error};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x4845_5831;
const FIXED32_COUNT: usize = 524_288;
const ODD_COUNT: usize = 65_536;
const INVALID_COUNT: usize = 4_096;
const BULK_SIZES: [usize; 9] = [
    4096, 4096, 4096,
    65536, 65536, 65536,
    1_048_576, 1_048_576, 1_048_576,
];

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let word = self.next().to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
    }
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut compress = |block: &[u8]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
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
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    };
    let full = data.len() / 64 * 64;
    for chunk in data[..full].chunks_exact(64) {
        compress(chunk);
    }
    let rem = &data[full..];
    let mut tail = [0u8; 128];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    let total_len = if rem.len() < 56 { 64 } else { 128 };
    let bits = (data.len() as u64) * 8;
    tail[total_len - 8..total_len].copy_from_slice(&bits.to_be_bytes());
    compress(&tail[..64]);
    if total_len == 128 {
        compress(&tail[64..128]);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        for b in word.to_be_bytes() {
            const LUT: &[u8; 16] = b"0123456789abcdef";
            out.push(LUT[(b >> 4) as usize] as char);
            out.push(LUT[(b & 15) as usize] as char);
        }
    }
    out
}

fn encode_case_mix(raw: &[u8], out: &mut [u8], mode: usize, record_idx: usize) {
    match mode {
        0 => {
            hex_encode(raw, out).unwrap();
        }
        1 => {
            hex_encode_upper(raw, out).unwrap();
        }
        _ => {
            hex_encode(raw, out).unwrap();
            for (j, byte) in out.iter_mut().enumerate() {
                if ((record_idx + j) & 1) == 1 && *byte >= b'a' && *byte <= b'f' {
                    *byte -= 32;
                }
            }
        }
    }
}

fn write_framed(path: &Path, lengths: &[u32], payload: &[u8]) {
    let mut buf = Vec::with_capacity(4 + lengths.len() * 4 + payload.len());
    buf.extend_from_slice(&(lengths.len() as u32).to_le_bytes());
    for &len in lengths {
        buf.extend_from_slice(&len.to_le_bytes());
    }
    buf.extend_from_slice(payload);
    fs::write(path, buf).unwrap();
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(SEED);

    // 1. 524,288 fixed-size 32-byte payloads (16 MiB binary, 32 MiB lower/upper/mixed hex)
    let mut fixed32_bin = vec![0u8; FIXED32_COUNT * 32];
    rng.fill(&mut fixed32_bin);
    let mut fixed32_hex = vec![0u8; FIXED32_COUNT * 64];
    for i in 0..FIXED32_COUNT {
        encode_case_mix(
            &fixed32_bin[i * 32..(i + 1) * 32],
            &mut fixed32_hex[i * 64..(i + 1) * 64],
            i % 3,
            i,
        );
    }
    fs::write(root.join("fixed32.bin"), &fixed32_bin).unwrap();
    fs::write(root.join("fixed32.hex"), &fixed32_hex).unwrap();

    // 2. 65,536 unaligned odd-length payloads (1..255 B stressing scalar tail fallback)
    let mut odd_lens = Vec::with_capacity(ODD_COUNT);
    let mut odd_total = 0usize;
    for i in 0..ODD_COUNT {
        let len = if i < 128 {
            2 * i + 1
        } else {
            1 + 2 * ((rng.next() % 128) as usize)
        };
        odd_lens.push(len as u32);
        odd_total += len;
    }
    let mut odd_raw = vec![0u8; odd_total];
    rng.fill(&mut odd_raw);
    let mut odd_hex = vec![0u8; odd_total * 2];
    let mut raw_off = 0usize;
    let mut hex_off = 0usize;
    for (i, &len_u32) in odd_lens.iter().enumerate() {
        let len = len_u32 as usize;
        encode_case_mix(
            &odd_raw[raw_off..raw_off + len],
            &mut odd_hex[hex_off..hex_off + 2 * len],
            i % 3,
            i,
        );
        raw_off += len;
        hex_off += 2 * len;
    }
    write_framed(&root.join("odd.bin"), &odd_lens, &odd_raw);
    fs::write(root.join("odd.hex"), &odd_hex).unwrap();

    // 3. Large contiguous buffers (4 KiB, 64 KiB, 1 MiB) in lowercase, uppercase and mixed-case
    let bulk_lens: Vec<u32> = BULK_SIZES.iter().map(|&n| n as u32).collect();
    let bulk_total: usize = BULK_SIZES.iter().sum();
    let mut bulk_raw = vec![0u8; bulk_total];
    rng.fill(&mut bulk_raw);
    let mut bulk_hex = vec![0u8; bulk_total * 2];
    raw_off = 0;
    hex_off = 0;
    for (i, &len) in BULK_SIZES.iter().enumerate() {
        encode_case_mix(
            &bulk_raw[raw_off..raw_off + len],
            &mut bulk_hex[hex_off..hex_off + 2 * len],
            i % 3,
            i,
        );
        raw_off += len;
        hex_off += 2 * len;
    }
    write_framed(&root.join("bulk.bin"), &bulk_lens, &bulk_raw);
    fs::write(root.join("bulk.hex"), &bulk_hex).unwrap();

    // 4. 4,096 negative invalid-hex inputs:
    //    - odd lengths
    //    - non-hex ASCII at first/middle/last lane
    //    - control bytes (0x00..=0x1f, 0x7f)
    //    - high-bit UTF-8 and raw high-bit bytes (0x80..=0xff)
    const HEX_MIXED: &[u8; 22] = b"0123456789abcdefABCDEF";
    const ODD_BAD_LENS: [usize; 16] = [1, 3, 5, 7, 15, 17, 31, 33, 63, 65, 127, 129, 255, 511, 1025, 2049];
    const EVEN_BAD_LENS: [usize; 16] = [2, 4, 14, 16, 18, 30, 32, 34, 62, 64, 66, 128, 256, 512, 2048, 2112];
    const ASCII_BAD: [u8; 16] = [b'/', b':', b'@', b'G', b'Z', b'[', b'`', b'g', b'z', b' ', b'\t', b'\n', b'\r', b'!', b'~', b'_'];
    const CTRL_BAD: [u8; 16] = [0x00, 0x01, 0x02, 0x07, 0x08, 0x0b, 0x0c, 0x0e, 0x0f, 0x10, 0x18, 0x1b, 0x1c, 0x1e, 0x1f, 0x7f];
    const HIGH_RAW: [u8; 16] = [0x80, 0x81, 0x9f, 0xa0, 0xb0, 0xc0, 0xc1, 0xc2, 0xd0, 0xe0, 0xee, 0xf0, 0xf4, 0xf8, 0xfe, 0xff];

    let mut inv_lens = Vec::with_capacity(INVALID_COUNT);
    let mut inv_raw = Vec::new();
    for i in 0..INVALID_COUNT {
        let cat = i / 1024;
        let k = i % 1024;
        let mut item = if cat == 0 {
            let len = ODD_BAD_LENS[k % ODD_BAD_LENS.len()];
            let mut v = vec![0u8; len];
            for b in &mut v {
                *b = HEX_MIXED[(rng.next() % 22) as usize];
            }
            v
        } else {
            let len = EVEN_BAD_LENS[k % EVEN_BAD_LENS.len()];
            let mut v = vec![0u8; len];
            for b in &mut v {
                *b = HEX_MIXED[(rng.next() % 22) as usize];
            }
            let pos = match (k / 16) % 6 {
                0 => 0,
                1 => 1,
                2 => (len / 2).saturating_sub(1),
                3 => len / 2,
                4 => len.saturating_sub(2),
                _ => len - 1,
            };
            match cat {
                1 => {
                    v[pos] = ASCII_BAD[(k / 96) % ASCII_BAD.len()];
                }
                2 => {
                    v[pos] = CTRL_BAD[(k / 96) % CTRL_BAD.len()];
                }
                _ => {
                    if k % 3 == 0 && len >= 2 {
                        // Valid 2-byte UTF-8 ('é' = c3 a9) placed at even lane boundary
                        let p = if pos + 1 < len { pos } else { len - 2 };
                        v[p] = 0xc3;
                        v[p + 1] = 0xa9;
                    } else if k % 3 == 1 && len >= 4 {
                        // Valid 3-byte UTF-8 ('€' = e2 82 ac)
                        let p = if pos + 2 < len { pos } else { len - 3 };
                        v[p] = 0xe2;
                        v[p + 1] = 0x82;
                        v[p + 2] = 0xac;
                    } else {
                        v[pos] = HIGH_RAW[(k / 96) % HIGH_RAW.len()];
                    }
                }
            }
            v
        };
        inv_lens.push(item.len() as u32);
        inv_raw.append(&mut item);
    }
    write_framed(&root.join("invalid.bin"), &inv_lens, &inv_raw);
}

struct Framed {
    raw: Vec<u8>,
    spans: Vec<(usize, usize)>,
    total_bytes: usize,
}

fn load_framed(path: &Path) -> Framed {
    let raw = fs::read(path).unwrap();
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut off = 4 + count * 4;
    let mut spans = Vec::with_capacity(count);
    let mut total_bytes = 0usize;
    for i in 0..count {
        let len = u32::from_le_bytes(raw[4 + i * 4..8 + i * 4].try_into().unwrap()) as usize;
        spans.push((off, off + len));
        off += len;
        total_bytes += len;
    }
    assert_eq!(off, raw.len());
    Framed { raw, spans, total_bytes }
}

fn load_hex_spans(path: &Path, raw_spans: &[(usize, usize)]) -> (Vec<u8>, Vec<(usize, usize)>) {
    let hex = fs::read(path).unwrap();
    let mut spans = Vec::with_capacity(raw_spans.len());
    let mut off = 0usize;
    for &(lo, hi) in raw_spans {
        let hlen = (hi - lo) * 2;
        spans.push((off, off + hlen));
        off += hlen;
    }
    assert_eq!(off, hex.len());
    (hex, spans)
}

fn check(root: &Path) {
    // 1. fixed32
    let f_bin = fs::read(root.join("fixed32.bin")).unwrap();
    let f_hex = fs::read(root.join("fixed32.hex")).unwrap();
    assert_eq!(f_bin.len(), FIXED32_COUNT * 32);
    assert_eq!(f_hex.len(), FIXED32_COUNT * 64);
    let mut f_lower = vec![0u8; FIXED32_COUNT * 64];
    let mut f_upper = vec![0u8; FIXED32_COUNT * 64];
    let mut f_dec = vec![0u8; FIXED32_COUNT * 32];
    let mut dec_scratch = [0u8; 32];
    for i in 0..FIXED32_COUNT {
        let src = &f_bin[i * 32..(i + 1) * 32];
        let hsrc = &f_hex[i * 64..(i + 1) * 64];
        hex_encode(src, &mut f_lower[i * 64..(i + 1) * 64]).unwrap();
        hex_encode_upper(src, &mut f_upper[i * 64..(i + 1) * 64]).unwrap();
        if i < 1024 {
            assert_eq!(hex_string(src).as_bytes(), &f_lower[i * 64..(i + 1) * 64]);
            assert_eq!(hex_string_upper(src).as_bytes(), &f_upper[i * 64..(i + 1) * 64]);
        }
        let arr = hex_decode_array::<32>(hsrc).unwrap();
        hex_decode(hsrc, &mut dec_scratch).unwrap();
        assert_eq!(arr, dec_scratch);
        assert_eq!(arr.as_slice(), src);
        f_dec[i * 32..(i + 1) * 32].copy_from_slice(&arr);
    }
    fs::write(root.join("peer.fixed32.lower"), &f_lower).unwrap();
    fs::write(root.join("peer.fixed32.upper"), &f_upper).unwrap();
    fs::write(root.join("peer.fixed32.dec"), &f_dec).unwrap();

    // 2. odd
    let odd = load_framed(&root.join("odd.bin"));
    let (odd_hex, odd_hspans) = load_hex_spans(&root.join("odd.hex"), &odd.spans);
    let mut odd_lower = vec![0u8; odd.total_bytes * 2];
    let mut odd_upper = vec![0u8; odd.total_bytes * 2];
    let mut odd_dec = vec![0u8; odd.total_bytes];
    let mut raw_out = 0usize;
    let mut hex_out = 0usize;
    for i in 0..odd.spans.len() {
        let (rlo, rhi) = odd.spans[i];
        let (hlo, hhi) = odd_hspans[i];
        let src = &odd.raw[rlo..rhi];
        let hsrc = &odd_hex[hlo..hhi];
        hex_encode(src, &mut odd_lower[hex_out..hex_out + 2 * src.len()]).unwrap();
        hex_encode_upper(src, &mut odd_upper[hex_out..hex_out + 2 * src.len()]).unwrap();
        hex_decode(hsrc, &mut odd_dec[raw_out..raw_out + src.len()]).unwrap();
        assert_eq!(&odd_dec[raw_out..raw_out + src.len()], src);
        raw_out += src.len();
        hex_out += 2 * src.len();
    }
    fs::write(root.join("peer.odd.lower"), &odd_lower).unwrap();
    fs::write(root.join("peer.odd.upper"), &odd_upper).unwrap();
    fs::write(root.join("peer.odd.dec"), &odd_dec).unwrap();

    // 3. bulk
    let bulk = load_framed(&root.join("bulk.bin"));
    let (bulk_hex, bulk_hspans) = load_hex_spans(&root.join("bulk.hex"), &bulk.spans);
    let mut bulk_lower = vec![0u8; bulk.total_bytes * 2];
    let mut bulk_upper = vec![0u8; bulk.total_bytes * 2];
    let mut bulk_dec = vec![0u8; bulk.total_bytes];
    raw_out = 0;
    hex_out = 0;
    for i in 0..bulk.spans.len() {
        let (rlo, rhi) = bulk.spans[i];
        let (hlo, hhi) = bulk_hspans[i];
        let src = &bulk.raw[rlo..rhi];
        let hsrc = &bulk_hex[hlo..hhi];
        hex_encode(src, &mut bulk_lower[hex_out..hex_out + 2 * src.len()]).unwrap();
        hex_encode_upper(src, &mut bulk_upper[hex_out..hex_out + 2 * src.len()]).unwrap();
        assert_eq!(hex_string(src).as_bytes(), &bulk_lower[hex_out..hex_out + 2 * src.len()]);
        assert_eq!(hex_string_upper(src).as_bytes(), &bulk_upper[hex_out..hex_out + 2 * src.len()]);
        hex_decode(hsrc, &mut bulk_dec[raw_out..raw_out + src.len()]).unwrap();
        assert_eq!(&bulk_dec[raw_out..raw_out + src.len()], src);
        raw_out += src.len();
        hex_out += 2 * src.len();
    }
    fs::write(root.join("peer.bulk.lower"), &bulk_lower).unwrap();
    fs::write(root.join("peer.bulk.upper"), &bulk_upper).unwrap();
    fs::write(root.join("peer.bulk.dec"), &bulk_dec).unwrap();

    // 4. invalid (4,096 negative cases)
    let invalid = load_framed(&root.join("invalid.bin"));
    assert_eq!(invalid.spans.len(), INVALID_COUNT);
    let mut status = Vec::with_capacity(INVALID_COUNT * 3);
    let mut guard = vec![0u8; 4096];
    for &(lo, hi) in &invalid.spans {
        let case = &invalid.raw[lo..hi];
        if case.len() % 2 == 0 {
            assert!(!hex_check(case));
        }
        assert!(hex_validate(case).is_err());
        let need = case.len() / 2;
        guard[..need.max(4)].fill(0x5a);
        let s_dec = match hex_decode(case, &mut guard[..need]) {
            Ok(_) => panic!("invalid hex unexpectedly decoded"),
            Err(Error::OddLength) => 1u8,
            Err(Error::InvalidChar { .. }) => 2u8,
            Err(e) => panic!("unexpected decode error: {e:?}"),
        };
        assert!(guard[..need.max(4)].iter().all(|&b| b == 0x5a));
        let (s_str, s_f32) = if std::str::from_utf8(case).is_ok() {
            let f32_code = match hex_decode_array::<32>(case) {
                Ok(_) => panic!("invalid hex unexpectedly decoded by fixed32"),
                Err(Error::OddLength | Error::LengthMismatch { .. }) => 1u8,
                Err(Error::InvalidChar { .. }) => 2u8,
                Err(e) => panic!("unexpected fixed32 error: {e:?}"),
            };
            (s_dec, f32_code)
        } else {
            (3u8, 3u8)
        };
        status.push(s_dec);
        status.push(s_str);
        status.push(s_f32);
    }
    fs::write(root.join("peer.invalid.status"), &status).unwrap();
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    let Some(dir) = dir else { return };
    let mut ctl = OpenOptions::new().write(true).open(dir.join("perf.ctl")).unwrap();
    ctl.write_all(command).unwrap();
    drop(ctl);
    let mut got = [0u8; 5];
    File::open(dir.join("perf.ack")).unwrap().read_exact(&mut got).unwrap();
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

    let (units, checksum, digest, ns) = match row {
        "encode-lower-32" | "encode-upper-32" => {
            let upper = row == "encode-upper-32";
            let iters: u64 = 16;
            let raw = fs::read(root.join("fixed32.bin")).unwrap();
            let mut dst = vec![1u8; FIXED32_COUNT * 64];
            // Warm pass
            for i in 0..FIXED32_COUNT {
                if upper {
                    hex_encode_upper(&raw[i * 32..(i + 1) * 32], &mut dst[i * 64..(i + 1) * 64]).unwrap();
                } else {
                    hex_encode(&raw[i * 32..(i + 1) * 32], &mut dst[i * 64..(i + 1) * 64]).unwrap();
                }
            }
            let mut acc = 0u64;
            let ns = timed(dir, || {
                for _ in 0..iters {
                    for i in 0..FIXED32_COUNT {
                        let out = &mut dst[i * 64..(i + 1) * 64];
                        if upper {
                            hex_encode_upper(&raw[i * 32..(i + 1) * 32], out).unwrap();
                        } else {
                            hex_encode(&raw[i * 32..(i + 1) * 32], out).unwrap();
                        }
                    }
                    acc = acc.wrapping_add(dst[0] as u64).wrapping_add(dst[dst.len() - 1] as u64);
                }
            });
            ((FIXED32_COUNT as u64) * 32 * iters, acc, sha256_hex(&dst), ns)
        }
        "decode-fixed32" => {
            let iters: u64 = 16;
            let hex = fs::read(root.join("fixed32.hex")).unwrap();
            let mut dst = vec![1u8; FIXED32_COUNT * 32];
            for i in 0..FIXED32_COUNT {
                let arr = hex_decode_array::<32>(&hex[i * 64..(i + 1) * 64]).unwrap();
                dst[i * 32..(i + 1) * 32].copy_from_slice(&arr);
            }
            let mut acc = 0u64;
            let ns = timed(dir, || {
                for _ in 0..iters {
                    for i in 0..FIXED32_COUNT {
                        let arr = hex_decode_array::<32>(&hex[i * 64..(i + 1) * 64]).unwrap();
                        dst[i * 32..(i + 1) * 32].copy_from_slice(&arr);
                    }
                    acc = acc.wrapping_add(dst[0] as u64).wrapping_add(dst[dst.len() - 1] as u64);
                }
            });
            ((FIXED32_COUNT as u64) * 32 * iters, acc, sha256_hex(&dst), ns)
        }
        "encode-lower-odd" | "encode-upper-odd" => {
            let upper = row == "encode-upper-odd";
            let iters: u64 = 32;
            let odd = load_framed(&root.join("odd.bin"));
            let mut dst = vec![1u8; odd.total_bytes * 2];
            let mut out_off = 0usize;
            for &(lo, hi) in &odd.spans {
                let n = hi - lo;
                if upper {
                    hex_encode_upper(&odd.raw[lo..hi], &mut dst[out_off..out_off + 2 * n]).unwrap();
                } else {
                    hex_encode(&odd.raw[lo..hi], &mut dst[out_off..out_off + 2 * n]).unwrap();
                }
                out_off += 2 * n;
            }
            let mut acc = 0u64;
            let ns = timed(dir, || {
                for _ in 0..iters {
                    let mut pos = 0usize;
                    for &(lo, hi) in &odd.spans {
                        let n = hi - lo;
                        if upper {
                            hex_encode_upper(&odd.raw[lo..hi], &mut dst[pos..pos + 2 * n]).unwrap();
                        } else {
                            hex_encode(&odd.raw[lo..hi], &mut dst[pos..pos + 2 * n]).unwrap();
                        }
                        pos += 2 * n;
                    }
                    acc = acc.wrapping_add(dst[0] as u64).wrapping_add(dst[dst.len() - 1] as u64);
                }
            });
            ((odd.total_bytes as u64) * iters, acc, sha256_hex(&dst), ns)
        }
        "decode-odd" => {
            let iters: u64 = 32;
            let odd = load_framed(&root.join("odd.bin"));
            let (odd_hex, hspans) = load_hex_spans(&root.join("odd.hex"), &odd.spans);
            let mut dst = vec![1u8; odd.total_bytes];
            let mut out_off = 0usize;
            for &(hlo, hhi) in &hspans {
                let n = (hhi - hlo) / 2;
                hex_decode(&odd_hex[hlo..hhi], &mut dst[out_off..out_off + n]).unwrap();
                out_off += n;
            }
            let mut acc = 0u64;
            let ns = timed(dir, || {
                for _ in 0..iters {
                    let mut pos = 0usize;
                    for &(hlo, hhi) in &hspans {
                        let n = (hhi - hlo) / 2;
                        hex_decode(&odd_hex[hlo..hhi], &mut dst[pos..pos + n]).unwrap();
                        pos += n;
                    }
                    acc = acc.wrapping_add(dst[0] as u64).wrapping_add(dst[dst.len() - 1] as u64);
                }
            });
            ((odd.total_bytes as u64) * iters, acc, sha256_hex(&dst), ns)
        }
        "encode-lower-bulk" | "encode-upper-bulk" => {
            let upper = row == "encode-upper-bulk";
            let iters: u64 = 80;
            let bulk = load_framed(&root.join("bulk.bin"));
            let mut dst = vec![1u8; bulk.total_bytes * 2];
            let mut out_off = 0usize;
            for &(lo, hi) in &bulk.spans {
                let n = hi - lo;
                if upper {
                    hex_encode_upper(&bulk.raw[lo..hi], &mut dst[out_off..out_off + 2 * n]).unwrap();
                } else {
                    hex_encode(&bulk.raw[lo..hi], &mut dst[out_off..out_off + 2 * n]).unwrap();
                }
                out_off += 2 * n;
            }
            let mut acc = 0u64;
            let ns = timed(dir, || {
                for _ in 0..iters {
                    let mut pos = 0usize;
                    for &(lo, hi) in &bulk.spans {
                        let n = hi - lo;
                        if upper {
                            hex_encode_upper(&bulk.raw[lo..hi], &mut dst[pos..pos + 2 * n]).unwrap();
                        } else {
                            hex_encode(&bulk.raw[lo..hi], &mut dst[pos..pos + 2 * n]).unwrap();
                        }
                        pos += 2 * n;
                    }
                    acc = acc.wrapping_add(dst[0] as u64).wrapping_add(dst[dst.len() - 1] as u64);
                }
            });
            ((bulk.total_bytes as u64) * iters, acc, sha256_hex(&dst), ns)
        }
        "decode-bulk" => {
            let iters: u64 = 80;
            let bulk = load_framed(&root.join("bulk.bin"));
            let (bulk_hex, hspans) = load_hex_spans(&root.join("bulk.hex"), &bulk.spans);
            let mut dst = vec![1u8; bulk.total_bytes];
            let mut out_off = 0usize;
            for &(hlo, hhi) in &hspans {
                let n = (hhi - hlo) / 2;
                hex_decode(&bulk_hex[hlo..hhi], &mut dst[out_off..out_off + n]).unwrap();
                out_off += n;
            }
            let mut acc = 0u64;
            let ns = timed(dir, || {
                for _ in 0..iters {
                    let mut pos = 0usize;
                    for &(hlo, hhi) in &hspans {
                        let n = (hhi - hlo) / 2;
                        hex_decode(&bulk_hex[hlo..hhi], &mut dst[pos..pos + n]).unwrap();
                        pos += n;
                    }
                    acc = acc.wrapping_add(dst[0] as u64).wrapping_add(dst[dst.len() - 1] as u64);
                }
            });
            ((bulk.total_bytes as u64) * iters, acc, sha256_hex(&dst), ns)
        }
        _ => panic!("unknown row: {row}"),
    };

    println!(
        r#"{{"op":"{row}","units":{units},"checksum":{checksum},"digest":"{digest}","kernel_ns":{ns}}}"#
    );
}
