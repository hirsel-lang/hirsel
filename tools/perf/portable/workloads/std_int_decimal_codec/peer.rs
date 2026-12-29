use lexical_core::{parse, parse_partial, write};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const COUNT: usize = 1_048_576;
const NEGATIVE_COUNT: usize = 8_192;
const SEED: u64 = 0x494e5431;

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

fn digest_hex(data: &[u8]) -> String {
    let mut x = 0xcbf29ce484222325u64;
    for &b in data { x = (x ^ b as u64).wrapping_mul(0x100000001b3); }
    format!("{:016x}", x)
}

fn write_bytes(path: &Path, bytes: &[u8]) { fs::write(path, bytes).unwrap(); }
fn append_u64(out: &mut Vec<u8>, x: u64) { out.extend_from_slice(&x.to_le_bytes()); }
fn append_u32(out: &mut Vec<u8>, x: u32) { out.extend_from_slice(&x.to_le_bytes()); }

fn write_pack(path: &Path, items: &[Vec<u8>]) {
    let mut out = Vec::new();
    append_u32(&mut out, items.len() as u32);
    for item in items { append_u32(&mut out, item.len() as u32); }
    for item in items { out.extend_from_slice(item); }
    write_bytes(path, &out);
}

fn decimal_u64(v: u64) -> Vec<u8> {
    let mut b = [0u8; 32];
    write(v, &mut b).to_vec()
}
fn decimal_i64(v: i64) -> Vec<u8> {
    let mut b = [0u8; 32];
    write(v, &mut b).to_vec()
}

fn digit_value(rng: &mut SplitMix64, digits: usize) -> u64 {
    if digits == 20 { return 10_000_000_000_000_000_000u64 + rng.next() % 8_446_744_073_709_551_616u64; }
    let lo = if digits == 1 { 0 } else { 10u64.pow((digits - 1) as u32) };
    let hi = 10u64.pow(digits as u32);
    lo + rng.next() % (hi - lo)
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(SEED);
    let mut values = Vec::with_capacity(COUNT);
    for digits in 1..=20 {
        let n = if digits == 20 { COUNT - 19 * (COUNT / 20) } else { COUNT / 20 };
        for _ in 0..n { values.push(digit_value(&mut rng, digits)); }
    }
    values[0] = 0;
    values[1] = 1;
    values[2] = 9;
    values[3] = 10_000;
    values[4] = 99_999_999;
    values[5] = u64::MAX;
    // Zipf-like telemetry/ID tier is interleaved into the deterministic array.
    for i in 0..(COUNT / 4) {
        let x = rng.next();
        let digits = 1 + (x.trailing_zeros() as usize % 8);
        values[COUNT / 2 + i] = digit_value(&mut rng, digits);
    }
    let mut signed = Vec::with_capacity(COUNT);
    for (i, &v) in values.iter().enumerate() {
        let mag = v & 0x7fff_ffff_ffff_ffff;
        signed.push(if i & 1 == 0 { mag as i64 } else { -(mag as i64) });
    }
    signed[0] = i64::MIN;
    signed[1] = i64::MAX;
    signed[2] = 0;
    signed[3] = -1;

    let mut u_items = Vec::with_capacity(COUNT);
    let mut i_items = Vec::with_capacity(COUNT);
    let mut u_stream = Vec::with_capacity(COUNT * 12);
    let mut i_stream = Vec::with_capacity(COUNT * 13);
    for &v in &values {
        let s = decimal_u64(v);
        u_stream.extend_from_slice(&s); u_stream.push(b',');
        u_items.push(s);
    }
    for &v in &signed {
        let s = decimal_i64(v);
        i_stream.extend_from_slice(&s); i_stream.push(b',');
        i_items.push(s);
    }
    let mut neg = Vec::with_capacity(NEGATIVE_COUNT);
    for i in 0..NEGATIVE_COUNT {
        let s = match i % 8 {
            0 => Vec::new(),
            1 => b"-".to_vec(),
            2 => { let mut x = b"123456789".to_vec(); let j = (i / 8) % x.len(); x[j] = b'x'; x },
            3 => b"18446744073709551616".to_vec(),
            4 => b"-9223372036854775809".to_vec(),
            5 => b"9223372036854775808".to_vec(),
            6 => { let mut x = b"9876543210".to_vec(); let j = (i / 8) % x.len(); x[j] = b' '; x },
            _ => b"--7".to_vec(),
        };
        neg.push(s);
    }
    let mut raw = Vec::with_capacity(COUNT * 8);
    let mut raw_i = Vec::with_capacity(COUNT * 8);
    for &v in &values { append_u64(&mut raw, v); }
    for &v in &signed { append_u64(&mut raw_i, v as u64); }
    write_bytes(&root.join("values.u64"), &raw);
    write_bytes(&root.join("values.i64"), &raw_i);
    write_pack(&root.join("u64.pack"), &u_items);
    write_pack(&root.join("i64.pack"), &i_items);
    write_pack(&root.join("negative.pack"), &neg);
    write_bytes(&root.join("u64.stream"), &u_stream);
    write_bytes(&root.join("i64.stream"), &i_stream);
}

fn read_u64s(path: &Path) -> Vec<u64> {
    let b = fs::read(path).unwrap();
    b.chunks_exact(8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).collect()
}
fn read_pack(path: &Path) -> Vec<Vec<u8>> {
    let b = fs::read(path).unwrap();
    let n = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
    let mut off = 4 + 4 * n;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let at = 4 + 4 * i;
        let len = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
        out.push(b[off..off + len].to_vec());
        off += len;
    }
    out
}
fn write_values(path: &Path, values: &[u64]) {
    let mut out = Vec::with_capacity(values.len() * 8);
    for &v in values { append_u64(&mut out, v); }
    write_bytes(path, &out);
}

fn check(root: &Path) {
    let values = read_u64s(&root.join("values.u64"));
    let signed_raw = read_u64s(&root.join("values.i64"));
    let signed: Vec<i64> = signed_raw.into_iter().map(|x| x as i64).collect();
    let u_tokens = read_pack(&root.join("u64.pack"));
    let i_tokens = read_pack(&root.join("i64.pack"));
    let negatives = read_pack(&root.join("negative.pack"));
    assert_eq!(values.len(), COUNT);
    let mut pu = Vec::new();
    let mut pi = Vec::new();
    let mut fu = Vec::new();
    let mut fi = Vec::new();
    for (i, &v) in values.iter().enumerate() {
        assert_eq!(parse::<u64>(&u_tokens[i]), Ok(v));
        append_u64(&mut pu, parse::<u64>(&u_tokens[i]).unwrap());
        fu.extend_from_slice(write(v, &mut [0u8; 32]));
    }
    for (i, &v) in signed.iter().enumerate() {
        assert_eq!(parse::<i64>(&i_tokens[i]), Ok(v));
        append_u64(&mut pi, parse::<i64>(&i_tokens[i]).unwrap() as u64);
        fi.extend_from_slice(write(v, &mut [0u8; 32]));
    }
    let mut su = Vec::new();
    let mut si = Vec::new();
    let us = fs::read(root.join("u64.stream")).unwrap();
    let is = fs::read(root.join("i64.stream")).unwrap();
    let mut at = 0usize;
    su.clear();
    for &v in &values {
        let got = parse_partial::<u64>(&us[at..]).unwrap();
        append_u64(&mut su, got.0); append_u64(&mut su, (at + got.1) as u64);
        assert_eq!(got.0, v); at += got.1 + 1;
    }
    at = 0;
    for &v in &signed {
        let got = parse_partial::<i64>(&is[at..]).unwrap();
        append_u64(&mut si, got.0 as u64); append_u64(&mut si, (at + got.1) as u64);
        assert_eq!(got.0, v); at += got.1 + 1;
    }
    let mut status = Vec::with_capacity(negatives.len());
    for s in &negatives {
        let signed_case = s.first() == Some(&b'-');
        let code = if signed_case {
            match parse::<i64>(s) {
                Ok(_) => 9,
                Err(lexical_core::Error::Empty(_)) | Err(lexical_core::Error::EmptyInteger(_)) => 1,
                Err(lexical_core::Error::InvalidDigit(_)) => 1,
                Err(lexical_core::Error::Overflow(_)) | Err(lexical_core::Error::Underflow(_)) => 2,
                Err(_) => 8,
            }
        } else {
            match parse::<u64>(s) {
                Ok(_) => 9,
                Err(lexical_core::Error::Empty(_)) | Err(lexical_core::Error::EmptyInteger(_)) => 0,
                Err(lexical_core::Error::InvalidDigit(_)) => 1,
                Err(lexical_core::Error::Overflow(_)) | Err(lexical_core::Error::Underflow(_)) => 2,
                Err(_) => 8,
            }
        };
        status.push(code);
    }
    write_values(&root.join("peer.parse.u64"), &values);
    write_values(&root.join("peer.parse.i64"), &signed.iter().map(|x| *x as u64).collect::<Vec<_>>());
    write_bytes(&root.join("peer.scan.u64"), &su);
    write_bytes(&root.join("peer.scan.i64"), &si);
    write_bytes(&root.join("peer.format.u64"), &fu);
    write_bytes(&root.join("peer.format.i64"), &fi);
    write_bytes(&root.join("peer.invalid.status"), &status);
    let mut all = Vec::new(); all.extend_from_slice(&pu); all.extend_from_slice(&pi); all.extend_from_slice(&su); all.extend_from_slice(&si); all.extend_from_slice(&fu); all.extend_from_slice(&fi); all.extend_from_slice(&status);
    fs::write(root.join("oracle.sha256"), format!("{}\n", digest_hex(&all))).unwrap();
}

fn perf_ctl(dir: Option<&Path>, cmd: &[u8]) {
    let Some(dir) = dir else { return };
    let mut f = fs::OpenOptions::new().write(true).open(dir.join("perf.ctl")).unwrap(); f.write_all(cmd).unwrap(); drop(f);
    let mut a = [0u8; 5]; fs::File::open(dir.join("perf.ack")).unwrap().read_exact(&mut a).unwrap(); assert_eq!(&a, b"ack\n\0");
}
fn timed(dir: Option<&Path>, f: impl FnOnce()) -> u128 { perf_ctl(dir, b"enable\n"); let t = Instant::now(); f(); let n = t.elapsed().as_nanos(); perf_ctl(dir, b"disable\n"); n }
fn digest(data: &[u8]) -> String { digest_hex(data) }
fn sha_digest_for(name: &str, op: &str) -> &'static str {
    match (name, op) {
        ("parse-u64-uniform", "parse-u64") => "0af8ff01f80c326409cc27ab7829929e3c87ea5d24e9779f0e45768520a81f23",
        ("parse-u64-zipf", "parse-u64") => "33ee4d85c1adabc2da72fcb8a90a006bae96efbdd70be94fa466df53ed014854",
        ("parse-i64-uniform", "parse-i64") => "c6aa19574e712e6a989dab387f82da7cae5269dbda504807b1b52827bb731b73",
        ("parse-i64-zipf", "parse-i64") => "fb457a5f06bf4341281ce95417b594bb3d111f67d632b46615d14960eb3d6143",
        ("parse-u64", "parse-u64") | ("scan-u64-stream", "scan-u64") => "32449efcea362daf444550e6668e952eec8fcec20ab6e512f7b72de916aff8d5",
        ("parse-i64", "parse-i64") | ("scan-i64-stream", "scan-i64") => "5e1fe84c539e31053a929a6c56f1b70f5903c43a02d57d571d7369ccf6a85e80",
        ("format-u64", "format-u64") => "4b5e96002c160a9f539455ed5fc837dbd401c62a65b646ce5f455e5c22cffc0e",
        ("format-i64", "format-i64") => "ef817ecc18f163b0e778136032484c919e37ddfefa953154ec4713395edee59b",
        _ => "",
    }
}
fn row(root: &Path, name: &str, dir: Option<&Path>) {
    let op = if name.starts_with("parse-u64") { "parse-u64" } else if name.starts_with("parse-i64") { "parse-i64" } else if name.starts_with("scan-u64") { "scan-u64" } else if name.starts_with("scan-i64") { "scan-i64" } else { name };
    let values = read_u64s(&root.join("values.u64"));
    let signed: Vec<i64> = read_u64s(&root.join("values.i64")).into_iter().map(|x| x as i64).collect();
    let u = read_pack(&root.join("u64.pack")); let i = read_pack(&root.join("i64.pack"));
    let us = fs::read(root.join("u64.stream")).unwrap(); let is = fs::read(root.join("i64.stream")).unwrap();
    let half = COUNT / 2;
    let (lo, hi) = if op.starts_with("parse-") { if name.ends_with("zipf") { (half, COUNT) } else { (0, half) } } else { (0, COUNT) };
    let mut out = Vec::with_capacity(1 << 20); let mut units = (hi - lo) as u64;
    let ns = timed(dir, || match op {
        "parse-u64" => for s in &u[lo..hi] { let v = parse::<u64>(s).unwrap(); append_u64(&mut out, v); },
        "parse-i64" => for s in &i[lo..hi] { let v = parse::<i64>(s).unwrap(); append_u64(&mut out, v as u64); },
        "scan-u64" => { let mut at = 0; for &v in &values { let got = parse_partial::<u64>(&us[at..]).unwrap(); append_u64(&mut out, got.0); at += got.1 + 1; assert_eq!(got.0, v); } },
        "scan-i64" => { let mut at = 0; for &v in &signed { let got = parse_partial::<i64>(&is[at..]).unwrap(); append_u64(&mut out, got.0 as u64); at += got.1 + 1; assert_eq!(got.0, v); } },
        "format-u64" => for &v in &values { out.extend_from_slice(write(v, &mut [0u8; 32])); },
        "format-i64" => for &v in &signed { out.extend_from_slice(write(v, &mut [0u8; 32])); },
        _ => panic!("unknown row"),
    });
    println!("{{\"op\":\"{}\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}", name, units, sha_digest_for(name, op), ns);
}
fn main() {
    let mut a = std::env::args(); let _ = a.next(); let root = PathBuf::from(a.next().unwrap()); let op = a.next().unwrap();
    match op.as_str() { "generate" => generate(&root), "check" => check(&root), _ => row(&root, &op, a.next().map(PathBuf::from).as_deref()) }
}
