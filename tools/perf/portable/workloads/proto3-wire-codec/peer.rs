use prost::{encoding, Message};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, PartialEq, Message)]
struct Entry {
    #[prost(string, tag = "1")]
    key: String,
    #[prost(uint64, tag = "2")]
    value: u64,
}

#[derive(Clone, PartialEq, Message)]
struct Batch {
    #[prost(uint64, tag = "1")]
    id: u64,
    #[prost(sint64, tag = "2")]
    delta: i64,
    #[prost(uint64, repeated, packed = "true", tag = "3")]
    samples: Vec<u64>,
    #[prost(sint64, repeated, packed = "true", tag = "4")]
    offsets: Vec<i64>,
    #[prost(fixed64, repeated, packed = "true", tag = "5")]
    ticks: Vec<u64>,
    #[prost(string, tag = "6")]
    label: String,
    #[prost(bytes = "vec", tag = "7")]
    payload: Vec<u8>,
    #[prost(message, repeated, tag = "8")]
    children: Vec<Batch>,
    #[prost(message, repeated, tag = "9")]
    entries: Vec<Entry>,
}

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = self.0;
        let x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    fn batch(&mut self, n: usize, depth: usize, bytes: usize) -> Batch {
        let mut m = Batch {
            id: self.next(),
            delta: self.next() as i64,
            ..Batch::default()
        };
        m.label = format!("測定/Δ/{:016x}/🌡", m.id);
        for i in 0..n {
            let bits = [7, 14, 21, 28, 35, 42, 56, 64][(i / 16) % 8];
            let mask = u64::MAX >> (64 - bits);
            m.samples.push(self.next() & mask);
            let z = self.next() & mask;
            m.offsets.push((z >> 1) as i64 ^ -((z & 1) as i64));
            m.ticks.push(self.next());
        }
        m.samples.extend([0, 127, 128, u64::MAX]);
        m.offsets.extend([0, -1, i64::MIN, i64::MAX]);
        for _ in 0..bytes / 8 {
            m.payload.extend(self.next().to_le_bytes());
        }
        for j in 0..4 {
            m.entries.push(Entry {
                key: format!("sensor/{}", j % 3),
                value: self.next(),
            });
        }
        if depth > 0 {
            m.children.push(self.batch(8, depth - 1, 32));
            if depth % 4 == 0 {
                m.children.push(self.batch(0, 0, 0));
            }
        }
        m
    }
}

fn frame(out: &mut Vec<u8>, data: &[u8]) {
    out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    out.extend(data);
}

// Independent of wire type, default elision, and packed field boundaries.
fn fields(out: &mut Vec<u8>, m: &Batch) {
    out.extend(m.id.to_le_bytes());
    out.extend(m.delta.to_le_bytes());
    for xs in [
        &m.samples,
        &m.offsets.iter().map(|&x| x as u64).collect(),
        &m.ticks,
    ] {
        out.extend((xs.len() as u32).to_le_bytes());
        for x in xs {
            out.extend(x.to_le_bytes());
        }
    }
    frame(out, m.label.as_bytes());
    frame(out, &m.payload);
    out.extend((m.children.len() as u32).to_le_bytes());
    for child in &m.children {
        fields(out, child);
    }
    out.extend((m.entries.len() as u32).to_le_bytes());
    for e in &m.entries {
        frame(out, e.key.as_bytes());
        out.extend(e.value.to_le_bytes());
    }
}

fn malformed(i: usize) -> Vec<u8> {
    let mut b = vec![8, i as u8 / 8 + 1];
    match i % 8 {
        0 => {
            b.push(16);
            b.extend([0x80; 10]);
            b.push(0);
        }
        1 => b.extend([58, 0x80]),
        2 => b.extend([50, 2, 0xc3, 0x28]),
        3 => b.extend([0, 1]),
        4 => b.extend([0x7b, 0x74]), // mismatched group
        5 => b.extend([0x7c]),       // unmatched end group
        6 => b.extend([42, 3, 1, 2, 3]),
        _ => {
            for _ in 0..101 + i / 8 {
                let mut parent = vec![66];
                encoding::encode_varint(b.len() as u64, &mut parent);
                parent.extend(b);
                b = parent;
            }
        }
    }
    b
}

const COUNT: usize = 256;
fn generate(root: &Path) {
    let mut rng = SplitMix64(0x50524f33);
    let mut wire = vec![];
    let mut canonical = vec![];
    let mut values = vec![];
    let mut bad = vec![];
    for i in 0..COUNT {
        let mut m = rng.batch(4096, i % 33, 20 * 1024);
        fields(&mut values, &m);
        let encoded = m.encode_to_vec();
        assert_eq!(encoded.len(), m.encoded_len());
        assert_eq!(Batch::decode(encoded.as_slice()).unwrap(), m);
        frame(&mut canonical, &encoded);
        let mut raw = vec![];
        encoding::uint64::encode(100, &rng.next(), &mut raw);
        encoding::fixed32::encode(101, &(rng.next() as u32), &mut raw);
        let x = m.samples.pop().unwrap();
        let y = m.offsets.pop().unwrap();
        let t = m.ticks.pop().unwrap();
        m.encode(&mut raw).unwrap();
        encoding::bytes::encode(102, &rng.next().to_le_bytes().to_vec(), &mut raw);
        encoding::fixed64::encode(103, &rng.next(), &mut raw);
        encoding::uint64::encode(3, &x, &mut raw);
        encoding::sint64::encode(4, &y, &mut raw);
        encoding::fixed64::encode(5, &t, &mut raw);
        assert_eq!(
            Batch::decode(raw.as_slice()).unwrap().encode_to_vec(),
            encoded
        );
        frame(&mut wire, &raw);
        frame(&mut bad, &malformed(i));
    }
    for (name, data) in [
        ("wire.bin", wire),
        ("canonical.bin", canonical),
        ("values.bin", values),
        ("malformed.bin", bad),
    ] {
        fs::write(root.join(name), data).unwrap();
    }
}

fn load(root: &Path, name: &str) -> Vec<Vec<u8>> {
    let data = fs::read(root.join(name)).unwrap();
    let mut src = data.as_slice();
    let mut rows = Vec::with_capacity(COUNT);
    while !src.is_empty() {
        let len = u32::from_le_bytes(src[..4].try_into().unwrap()) as usize;
        rows.push(src[4..4 + len].to_vec());
        src = &src[4 + len..];
    }
    assert_eq!(rows.len(), COUNT);
    rows
}

fn verify(root: &Path) {
    let original = load(root, "wire.bin");
    let canonical = load(root, "canonical.bin");
    let hirsel = load(root, "hirsel.bin");
    for i in 0..COUNT {
        let expected = Batch::decode(canonical[i].as_slice()).unwrap();
        for input in [&original[i], &hirsel[i]] {
            let m = Batch::decode(input.as_slice()).unwrap();
            assert_eq!(m, expected);
            assert_eq!(m.encoded_len(), canonical[i].len());
            assert_eq!(m.encode_to_vec(), canonical[i]);
        }
    }
    let bad = load(root, "malformed.bin");
    for row in &bad {
        assert!(Batch::decode(row.as_slice()).is_err());
    }
    fs::write(root.join("rejected.bin"), vec![1u8; bad.len()]).unwrap();
}

fn control(dir: Option<&Path>, cmd: &[u8]) {
    let Some(dir) = dir else { return };
    OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap()
        .write_all(cmd)
        .unwrap();
    let mut ack = [0; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut ack)
        .unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn measure(dir: Option<&Path>, f: impl FnOnce()) -> u128 {
    control(dir, b"enable\n");
    let start = Instant::now();
    f();
    let elapsed = start.elapsed().as_nanos();
    control(dir, b"disable\n");
    elapsed
}

fn sha256(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let op = args[2].as_str();
    let dir = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let mut result = vec![];
    let (ns, units) = match op {
        "generate" => return generate(root),
        "verify" => return verify(root),
        "decode" => {
            let inputs = load(root, "wire.bin");
            let mut messages = Vec::with_capacity(COUNT);
            let ns = measure(dir, || {
                for b in &inputs {
                    messages.push(Batch::decode(b.as_slice()).unwrap());
                }
            });
            for m in &messages {
                fields(&mut result, m);
            }
            (ns, messages.len())
        }
        "encode" => {
            let inputs = load(root, "canonical.bin");
            let messages: Vec<_> = inputs
                .iter()
                .map(|b| Batch::decode(b.as_slice()).unwrap())
                .collect();
            let mut outputs: Vec<_> = inputs.iter().map(|b| vec![0u8; b.len() + 8]).collect();
            let mut sizes = Vec::with_capacity(COUNT);
            let ns = measure(dir, || {
                for (m, buf) in messages.iter().zip(&mut outputs) {
                    let mut dst = buf.as_mut_slice();
                    m.encode(&mut dst).unwrap();
                    let left = dst.len();
                    sizes.push(buf.len() - left);
                }
            });
            for (buf, len) in outputs.iter().zip(sizes) {
                frame(&mut result, &buf[..len]);
            }
            (ns, messages.len())
        }
        "reject" => {
            let bad = load(root, "malformed.bin");
            result.reserve(128 * COUNT);
            let ns = measure(dir, || {
                for _ in 0..128 {
                    for b in &bad {
                        result.push(Batch::decode(b.as_slice()).is_err() as u8);
                    }
                }
            });
            assert!(result.iter().all(|&x| x == 1));
            (ns, result.len())
        }
        _ => panic!("unknown row"),
    };
    let digest = sha256(&result);
    println!(r#"{{"op":"{op}","units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
