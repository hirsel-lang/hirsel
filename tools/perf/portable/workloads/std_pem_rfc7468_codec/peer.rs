use base64ct::Encoding;
use pem_rfc7468::{decode_vec, encode_string, LineEnding};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

const SEED: u64 = 0x50454d37;
const BUNDLE_COUNT: usize = 40;
const SINGLE_COUNT: usize = 128;
const ENCODE_COUNT: usize = 128;
const NEGATIVE_COUNT: usize = 256;

#[derive(Clone)]
struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

fn der(rng: &mut SplitMix64, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    for chunk in out.chunks_mut(8) {
        chunk.copy_from_slice(&rng.next().to_le_bytes()[..chunk.len()]);
    }
    out
}

fn pem(label: &str, der: &[u8], crlf: bool) -> Vec<u8> {
    let eol = if crlf { "\r\n" } else { "\n" };
    let b64 = base64ct::Base64::encode_string(der);
    let mut out = String::new();
    out.push_str("-----BEGIN "); out.push_str(label); out.push_str("-----"); out.push_str(eol);
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap()); out.push_str(eol);
    }
    out.push_str("-----END "); out.push_str(label); out.push_str("-----"); out.push_str(eol);
    out.into_bytes()
}

fn write_pack(path: &Path, items: &[Vec<u8>]) {
    let mut out = Vec::new();
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items { out.extend_from_slice(&(item.len() as u32).to_le_bytes()); }
    for item in items { out.extend_from_slice(item); }
    fs::write(path, out).unwrap();
}

fn read_pack(path: &Path) -> Vec<Vec<u8>> {
    let raw = fs::read(path).unwrap();
    let count = u32::from_le_bytes(raw[..4].try_into().unwrap()) as usize;
    let mut off = 4 + 4 * count;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let n = u32::from_le_bytes(raw[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
        out.push(raw[off..off + n].to_vec());
        off += n;
    }
    assert_eq!(off, raw.len());
    out
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(SEED);
    let mut bundles = Vec::new();
    for b in 0..BUNDLE_COUNT {
        let count = [256usize, 512, 1024][b % 3];
        let mut body = Vec::new();
        for i in 0..count {
            let len = 700 + ((rng.next() % 1701) as usize);
            let d = der(&mut rng, len);
            body.extend_from_slice(&pem("CERTIFICATE", &d, (b + i) % 2 == 1));
        }
        bundles.push(body);
    }
    let labels = ["PRIVATE KEY", "PUBLIC KEY", "CERTIFICATE REQUEST", "CERTIFICATE"];
    let mut singles = Vec::new();
    for i in 0..SINGLE_COUNT {
        let label = labels[i % labels.len()];
        let len = [64usize, 1024, 8192, 65536][i % 4];
        singles.push(pem(label, &der(&mut rng, len), i % 2 == 1));
    }
    let mut encodes = Vec::new();
    for i in 0..ENCODE_COUNT {
        let code = [0u8, 1, 2][i % 3];
        let label = ["CERTIFICATE", "PUBLIC KEY", "CERTIFICATE REQUEST"][code as usize];
        let len = 64 + ((rng.next() % 65536) as usize);
        let mut item = vec![code];
        item.extend_from_slice(&der(&mut rng, len));
        encodes.push(item);
        assert_eq!(label, ["CERTIFICATE", "PUBLIC KEY", "CERTIFICATE REQUEST"][code as usize]);
    }
    let mut negatives = Vec::new();
    for i in 0..NEGATIVE_COUNT {
        let good = pem("CERTIFICATE", &der(&mut rng, 96 + i % 32), false);
        let mut bad = good.clone();
        let end = bad.windows(9).position(|w| w == b"-----END ").unwrap();
        let body_end = end.saturating_sub(1);
        match i % 8 {
            0 => { let label = bad.windows(17).position(|w| w == b"CERTIFICATE-----\n").unwrap(); bad.splice(label..label + 11, b"PUBLIC KEY-".iter().copied()); },
            1 => { let p = bad.iter().position(|&x| x == b'\n').unwrap() + 1; bad.insert(p, b'!'); },
            2 => {
                bad.insert(body_end, b'=');
            },
            3 => { bad.truncate(end); },
            4 => { bad = b"-----BEGIN A  B-----\nYQ==\n-----END A  B-----\n".to_vec(); },
            5 => { let p = end + 9; bad.splice(p..p + 11, b"PUBLIC KEY-".iter().copied()); },
            6 => { let p = bad.iter().position(|&x| x == b'\n').unwrap() + 1; bad.splice(p..p, vec![b'A'; 180000]); bad.insert(p + 180000, b'!'); },
            _ => { bad = b"-----BEGIN A  B-----\nYQ==\n-----END A  B-----\n".to_vec(); },
        }
        negatives.push(bad);
    }
    write_pack(&root.join("bundles.pack"), &bundles);
    write_pack(&root.join("singles.pack"), &singles);
    write_pack(&root.join("encodes.pack"), &encodes);
    write_pack(&root.join("negative.pack"), &negatives);
}

fn next_block<'a>(bundle: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    if *at >= bundle.len() { return None; }
    let start = bundle[*at..].windows(10).position(|w| w == b"-----BEGIN")? + *at;
    let end = bundle[start..].windows(9).position(|w| w == b"-----END ")? + start;
    let end2 = bundle[end..].iter().position(|&b| b == b'\n').map(|x| end + x + 1).unwrap_or(bundle.len());
    *at = end2;
    Some(&bundle[start..end2])
}

fn append_framed(out: &mut Vec<u8>, label: &str, der: &[u8]) {
    out.extend_from_slice(&(label.len() as u32).to_le_bytes()); out.extend_from_slice(label.as_bytes());
    out.extend_from_slice(&(der.len() as u32).to_le_bytes()); out.extend_from_slice(der);
}

fn check(root: &Path) {
    let bundles = read_pack(&root.join("bundles.pack"));
    let singles = read_pack(&root.join("singles.pack"));
    let encodes = read_pack(&root.join("encodes.pack"));
    let negatives = read_pack(&root.join("negative.pack"));
    let mut bundle_labels = Vec::new();
    let mut bundle_der = Vec::new();
    for bundle in &bundles {
        let mut at = 0;
        while let Some(block) = next_block(bundle, &mut at) {
            let (label, der) = decode_vec(block).unwrap();
            append_framed(&mut bundle_labels, label, &[]);
            bundle_der.extend_from_slice(&(der.len() as u32).to_le_bytes()); bundle_der.extend_from_slice(&der);
        }
    }
    let mut single_labels = Vec::new();
    let mut single_der = Vec::new();
    for block in &singles {
        let (label, der) = decode_vec(block).unwrap();
        append_framed(&mut single_labels, label, &[]);
        single_der.extend_from_slice(&(der.len() as u32).to_le_bytes()); single_der.extend_from_slice(&der);
    }
    let mut encode_pem = Vec::new();
    for item in &encodes {
        let label = ["CERTIFICATE", "PUBLIC KEY", "CERTIFICATE REQUEST"][item[0] as usize];
        encode_pem.extend_from_slice(encode_string(label, LineEnding::LF, &item[1..]).unwrap().as_bytes());
    }
    let negative_status: Vec<u8> = negatives.iter().map(|x| u8::from(decode_vec(x).is_ok())).collect();
    assert_eq!(bundles.len(), BUNDLE_COUNT); assert_eq!(singles.len(), SINGLE_COUNT);
    assert_eq!(encodes.len(), ENCODE_COUNT); assert_eq!(negative_status.len(), NEGATIVE_COUNT);
    fs::write(root.join("peer.bundle.labels"), bundle_labels).unwrap();
    fs::write(root.join("peer.bundle.der"), bundle_der).unwrap();
    fs::write(root.join("peer.single.labels"), single_labels).unwrap();
    fs::write(root.join("peer.single.der"), single_der).unwrap();
    fs::write(root.join("peer.encode.pem"), encode_pem).unwrap();
    fs::write(root.join("peer.negative.status"), negative_status).unwrap();
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    let Some(dir) = dir else { return };
    fs::write(dir.join("perf.ctl"), command).unwrap();
    let mut got = [0u8; 5];
    std::fs::File::open(dir.join("perf.ack")).unwrap().read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn run(root: &Path, row: &str, dir: Option<&Path>) {
    let bundles = read_pack(&root.join("bundles.pack"));
    let singles = read_pack(&root.join("singles.pack"));
    let encodes = read_pack(&root.join("encodes.pack"));
    let rounds = 2usize;
    let (units, checksum, ns) = match row {
        "decode-bundle" => {
            let mut checksum = 0u64; let mut units = 0u64; let start = Instant::now();
            perf_ctl(dir, b"enable\n");
            for _ in 0..rounds { for bundle in &bundles { let mut at = 0; while let Some(block) = next_block(bundle, &mut at) { let (_, d) = decode_vec(block).unwrap(); units += d.len() as u64; checksum = checksum.wrapping_add(d.len() as u64 + d[0] as u64); } } }
            let ns = start.elapsed().as_nanos() as u64; perf_ctl(dir, b"disable\n");
            (units, checksum, ns)
        },
        "decode-single" => {
            let mut checksum = 0u64; let mut units = 0u64; let start = Instant::now(); perf_ctl(dir, b"enable\n");
            for _ in 0..rounds { for block in &singles { let (_, d) = decode_vec(block).unwrap(); units += d.len() as u64; checksum = checksum.wrapping_add(d.len() as u64 + d[0] as u64); } }
            let ns = start.elapsed().as_nanos() as u64; perf_ctl(dir, b"disable\n");
            (units, checksum, ns)
        },
        "encode-pem" => {
            let mut checksum = 0u64; let start = Instant::now(); perf_ctl(dir, b"enable\n");
            for _ in 0..rounds { for item in &encodes { let label = ["CERTIFICATE", "PUBLIC KEY", "CERTIFICATE REQUEST"][item[0] as usize]; let out = encode_string(label, LineEnding::LF, &item[1..]).unwrap(); checksum = checksum.wrapping_add(out.len() as u64 + out.as_bytes()[0] as u64); } }
            let ns = start.elapsed().as_nanos() as u64; perf_ctl(dir, b"disable\n");
            (encodes.iter().map(|b| (b.len() - 1) as u64).sum::<u64>() * rounds as u64, checksum, ns)
        },
        _ => panic!("unknown row {row}"),
    };
    println!("{{\"op\":\"{row}\",\"units\":{units},\"checksum\":{checksum},\"kernel_ns\":{ns}}}");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().unwrap());
    match args.next().unwrap().as_str() {
        "generate" => generate(&root),
        "check" => check(&root),
        row => run(&root, row, args.next().map(PathBuf::from).as_deref()),
    }
}
