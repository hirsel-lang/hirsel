use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

const COUNT: usize = 1_048_576;
const BLOCK: usize = COUNT / 4;
const NEGATIVE_COUNT: usize = 8_192;
const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

fn put_u32(out: &mut Vec<u8>, n: usize) { out.extend_from_slice(&(n as u32).to_le_bytes()); }
fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}
fn mixed_case(s: &str, mut state: u64) -> String {
    let mut out = Vec::with_capacity(s.len());
    for (i, b) in s.bytes().enumerate() {
        let bit = (state >> (i & 63)) & 1;
        let c = if bit != 0 && b'a' <= b && b <= b'z' { b - 32 } else { b };
        out.push(c);
        if (i & 63) == 63 { state = splitmix(&mut state); }
    }
    String::from_utf8(out).unwrap()
}
fn ids() -> Vec<Uuid> {
    let mut state = 0x5555_4944u64;
    let mut out = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        let mut b = [0u8; 16];
        let hi = splitmix(&mut state);
        let lo = splitmix(&mut state);
        b[..8].copy_from_slice(&hi.to_be_bytes());
        b[8..].copy_from_slice(&lo.to_be_bytes());
        if i & 1 == 0 {
            b[6] = (b[6] & 0x0f) | 0x40;
        } else {
            let ms = (i as u64 * 1_000_003) & 0xffff_ffff_ffff;
            b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
            b[6] = (b[6] & 0x0f) | 0x70;
        }
        b[8] = (b[8] & 0x3f) | 0x80;
        out.push(Uuid::from_bytes(b));
    }
    out
}
fn write_corpus(dir: &Path) -> io::Result<()> {
    let ids = ids();
    let mut out = Vec::with_capacity(50_000_000);
    out.extend_from_slice(b"URC1");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(COUNT as u32).to_le_bytes());
    for id in &ids { out.extend_from_slice(id.as_bytes()); }
    for block in 0..4 {
        put_u32(&mut out, BLOCK);
        for (j, id) in ids[block * BLOCK..(block + 1) * BLOCK].iter().enumerate() {
            let text = match block {
                0 => id.hyphenated().to_string(),
                1 => id.hyphenated().to_string().to_ascii_uppercase(),
                2 => mixed_case(&id.simple().to_string(), 0x5349_4d50_4c45u64 ^ j as u64),
                _ => mixed_case(&id.urn().to_string(), 0x5552_4e00_4d49_5845u64 ^ j as u64),
            };
            out.extend_from_slice(text.as_bytes());
        }
    }
    fs::write(dir.join("corpus.bin"), out)
}
fn base_text(id: &Uuid, form: usize) -> Vec<u8> {
    match form {
        0 => id.hyphenated().to_string().into_bytes(),
        1 => id.simple().to_string().into_bytes(),
        _ => id.urn().to_string().into_bytes(),
    }
}
fn write_negatives(dir: &Path) -> io::Result<()> {
    let ids = ids();
    let mut out = Vec::with_capacity(600_000);
    out.extend_from_slice(b"URN1");
    out.extend_from_slice(&(NEGATIVE_COUNT as u32).to_le_bytes());
    for k in 0..NEGATIVE_COUNT {
        let form = k % 3;
        let mut bytes = base_text(&ids[k % COUNT], form);
        match k % 8 {
            0 => { bytes.truncate(bytes.len().saturating_sub(1)); }
            1 => { bytes.push(b'x'); }
            2 => { let p = (k / 8) % bytes.len(); bytes[p] = b'-'; }
            3 => { let p = (k / 8) % bytes.len(); bytes[p] = b'g'; }
            4 => { let p = (k / 8) % bytes.len(); bytes[p] = 0xff; }
            5 => { let p = (k / 8) % bytes.len(); bytes[p] = 0xc3; }
            6 => { bytes[..9].copy_from_slice(b"urn:guid:"); }
            _ => { let p = (k / 8) % bytes.len(); bytes[p] = b'!'; }
        }
        put_u32(&mut out, bytes.len());
        out.extend_from_slice(&bytes);
    }
    fs::write(dir.join("negative.bin"), out)
}
fn load(path: &Path) -> io::Result<Vec<u8>> { let mut b = Vec::new(); File::open(path)?.read_to_end(&mut b)?; Ok(b) }
fn read_u32(b: &[u8], at: &mut usize) -> usize { let n = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap()) as usize; *at += 4; n }
fn load_corpus(dir: &Path) -> io::Result<(Vec<Uuid>, Vec<String>, Vec<String>, Vec<String>, Vec<String>)> {
    let b = load(&dir.join("corpus.bin"))?;
    assert_eq!(&b[..4], b"URC1");
    let mut at = 8;
    let count = read_u32(&b, &mut at); assert_eq!(count, COUNT);
    let mut ids = Vec::with_capacity(COUNT);
    for _ in 0..COUNT { ids.push(Uuid::from_bytes(b[at..at + 16].try_into().unwrap())); at += 16; }
    let mut blocks = Vec::new();
    for width in [36usize, 36, 32, 45] {
        let n = read_u32(&b, &mut at); assert_eq!(n, BLOCK);
        let mut rows = Vec::with_capacity(BLOCK);
        for _ in 0..BLOCK { rows.push(String::from_utf8(b[at..at + width].to_vec()).unwrap()); at += width; }
        blocks.push(rows);
    }
    assert_eq!(at, b.len());
    Ok((ids, blocks.remove(0), blocks.remove(0), blocks.remove(0), blocks.remove(0)))
}
fn load_negative(dir: &Path) -> io::Result<Vec<Vec<u8>>> {
    let b = load(&dir.join("negative.bin"))?; assert_eq!(&b[..4], b"URN1"); let mut at = 8; let n = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize; assert_eq!(n, NEGATIVE_COUNT);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n { let len = read_u32(&b, &mut at); out.push(b[at..at + len].to_vec()); at += len; }
    assert_eq!(at, b.len()); Ok(out)
}
fn fnv_bytes(mut h: u64, b: &[u8]) -> u64 { for x in b { h = (h ^ *x as u64).wrapping_mul(FNV_PRIME); } h }
fn verify(dir: &Path) -> io::Result<()> {
    let (ids, lower, upper, simple, urn) = load_corpus(dir)?;
    let mut out = Vec::with_capacity(190_000_000);
    for (block, rows) in [&lower, &upper, &simple, &urn].iter().enumerate() {
        for (j, s) in rows.iter().enumerate() {
            let id = Uuid::parse_str(s).unwrap();
            let expected = &ids[block * BLOCK + j];
            assert_eq!(&id, expected);
            out.extend_from_slice(id.as_bytes());
        }
    }
    for id in &ids { out.extend_from_slice(id.hyphenated().to_string().as_bytes()); out.extend_from_slice(id.simple().to_string().as_bytes()); out.extend_from_slice(id.urn().to_string().as_bytes()); }
    for raw in load_negative(dir)? { out.push(Uuid::try_parse_ascii(&raw).is_err() as u8); }
    fs::write(dir.join("peer.bin"), out)
}
fn fifo(path: &str, ack: &str, command: &[u8]) -> io::Result<()> {
    let mut f = File::create(path)?; f.write_all(command)?; drop(f);
    let mut a = File::open(ack)?; let mut got = [0u8; 5]; a.read_exact(&mut got)?; if &got != b"ack\n\0" { return Err(io::Error::other("bad perf acknowledgement")); } Ok(())
}
fn timed(dir: &Path, row: &str, ctl: Option<(&str, &str)>) -> io::Result<()> {
    let (ids, lower, upper, simple, urn) = load_corpus(dir)?;
    let mut start = || -> io::Result<Instant> { if let Some((c, a)) = ctl { fifo(c, a, b"enable\n")?; } Ok(Instant::now()) };
    let mut stop = |t: Instant, digest: u64, units: usize| -> io::Result<()> { let elapsed = t.elapsed().as_nanos(); if let Some((c, a)) = ctl { fifo(c, a, b"disable\n")?; } println!("{{\"op\":\"{}\",\"units\":{},\"digest\":\"{:016x}\",\"kernel_ns\":{}}}", row, units, digest, elapsed); Ok(()) };
    match row {
        "parse-hyphenated" => { let t = start()?; let mut got = Vec::with_capacity(COUNT); for s in lower.iter().chain(upper.iter()) { got.push(Uuid::parse_str(s).unwrap()); } let elapsed = t; let mut h = FNV_OFFSET; for id in &got { h = fnv_bytes(h, id.as_bytes()); } stop(elapsed, h, COUNT) }
        "parse-simple-urn" => { let t = start()?; let mut got = Vec::with_capacity(COUNT); for s in simple.iter().chain(urn.iter()) { got.push(Uuid::parse_str(s).unwrap()); } let elapsed = t; let mut h = FNV_OFFSET; for id in &got { h = fnv_bytes(h, id.as_bytes()); } stop(elapsed, h, COUNT) }
        "format-hyphenated" => { let t = start()?; let got: Vec<String> = ids.iter().map(|id| id.hyphenated().to_string()).collect(); let elapsed = t; let mut h = FNV_OFFSET; for s in &got { h = fnv_bytes(h, s.as_bytes()); } stop(elapsed, h, COUNT) }
        "format-simple-urn" => { let t = start()?; let mut got = Vec::with_capacity(COUNT * 2); for id in &ids { got.push(id.simple().to_string()); got.push(id.urn().to_string()); } let elapsed = t; let mut h = FNV_OFFSET; for s in &got { h = fnv_bytes(h, s.as_bytes()); } stop(elapsed, h, COUNT * 2) }
        _ => Err(io::Error::other("unknown row")),
    }
}
fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1); let dir = args.next().ok_or_else(|| io::Error::other("missing directory"))?; let dir = Path::new(&dir); let op = args.next().ok_or_else(|| io::Error::other("missing operation"))?;
    match op.as_str() { "generate" => { write_corpus(dir)?; write_negatives(dir) }, "verify" => verify(dir), row => { match (args.next(), args.next()) { (Some(c), Some(a)) => timed(dir, row, Some((c.as_str(), a.as_str()))), _ => timed(dir, row, None) } } }
}
