use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256, Sha512};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    fn message(&mut self, buf: &mut Vec<u8>, n: u32, key: u32, split: bool) {
        let mut chunks = Vec::new();
        let mut remaining = n;
        while split && remaining > 1500 {
            let width = (37 + (self.next() % 1464) as u32).min(remaining - 37);
            chunks.push(width);
            remaining -= width;
        }
        chunks.push(remaining);
        for x in [n, key, chunks.len() as u32].into_iter().chain(chunks) {
            buf.extend(x.to_le_bytes());
        }
        let start = buf.len();
        buf.resize(start + (key + n) as usize, 0);
        for chunk in buf[start..].chunks_mut(8) {
            chunk.copy_from_slice(&self.next().to_le_bytes()[..chunk.len()]);
        }
    }
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(0x53484132);
    let mut short = Vec::new();
    for i in 0..65536 {
        rng.message(&mut short, i % 257, i % 132, false);
    }
    fs::write(root.join("short.bin"), short).unwrap();
    let mut medium = Vec::new();
    for i in 0..256 {
        let n = match i {
            0 => 4096,
            1 => 65536,
            _ => 4096 + (rng.next() % 61441) as u32,
        };
        rng.message(&mut medium, n, i % 132, true);
    }
    fs::write(root.join("medium.bin"), medium).unwrap();
    let mut long = Vec::new();
    rng.message(&mut long, 64 << 20, 131, false);
    fs::write(root.join("long.bin"), long).unwrap();
}

struct Message<'a> {
    key: &'a [u8],
    input: &'a [u8],
    chunks: Vec<usize>,
}

fn word(bytes: &mut &[u8]) -> usize {
    u32::from_le_bytes(bytes.split_off(..4).unwrap().try_into().unwrap()) as usize
}

fn parse(mut raw: &[u8]) -> Vec<Message<'_>> {
    let mut messages = Vec::new();
    while !raw.is_empty() {
        let len = word(&mut raw);
        let key = word(&mut raw);
        let count = word(&mut raw);
        let chunks: Vec<_> = (0..count).map(|_| word(&mut raw)).collect();
        assert_eq!(chunks.iter().sum::<usize>(), len);
        messages.push(Message {
            key: raw.split_off(..key).unwrap(),
            input: raw.split_off(..len).unwrap(),
            chunks,
        });
    }
    messages
}

fn stream<D: Digest>(m: &Message<'_>, out: &mut Vec<u8>) {
    let mut state = D::new();
    let mut at = 0;
    for &width in &m.chunks {
        state.update(&m.input[at..at + width]);
        at += width;
    }
    out.extend_from_slice(&state.finalize());
}

fn run(op: &str, messages: &[Message<'_>], out: &mut Vec<u8>) {
    for m in messages {
        match op {
            "single" => out.extend_from_slice(&Sha256::digest(m.input)),
            "sha256" => stream::<Sha256>(m, out),
            "sha512" => stream::<Sha512>(m, out),
            "hmac" => {
                let mut mac = Hmac::<Sha256>::new_from_slice(m.key).unwrap();
                mac.update(m.input);
                out.extend_from_slice(&mac.finalize().into_bytes());
            }
            _ => panic!("unknown operation"),
        }
    }
}

fn check(root: &Path) {
    for set in ["short", "medium", "long"] {
        let raw = fs::read(root.join(format!("{set}.bin"))).unwrap();
        let messages = parse(&raw);
        let mut answers = Vec::new();
        for op in ["single", "sha256", "sha512", "hmac"] {
            run(op, &messages, &mut answers);
        }
        fs::write(root.join(format!("peer.{set}")), answers).unwrap();
    }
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let row = &args[2];
    let (set, op) = match row.as_str() {
        "generate" => return generate(root),
        "check" => return check(root),
        "single" | "hmac" => ("short", row.as_str()),
        "chunk256" => ("medium", "sha256"),
        "chunk512" => ("medium", "sha512"),
        "stream256" => ("long", "sha256"),
        "stream512" => ("long", "sha512"),
        _ => panic!("unknown row"),
    };
    let dir = args
        .get(3)
        .map(Path::new)
        .filter(|at| at.join("perf.ctl").exists());
    let raw = fs::read(root.join(format!("{set}.bin"))).unwrap();
    let messages = parse(&raw);
    let units = if set == "short" {
        messages.len()
    } else {
        messages.iter().map(|m| m.input.len()).sum()
    };
    let mut out = vec![1u8; messages.len() * 64];
    out.clear();
    let ns = timed(dir, || run(op, &messages, &mut out));
    let digest: String = Sha256::digest(out)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!(r#"{{"op":"{row}","units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
