use bitvec::{order::Lsb0, vec::BitVec};
use parity_scale_codec::{Compact, Decode, DecodeLimit, Encode, Error, Input, OptionBool, Output};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

const COUNT: usize = 256;
const ENTRIES: usize = 1536;
type Amount = (Compact<u64>, Compact<u128>);
type Entry = (Amount, u128, i128, bool, OptionBool);
type Batch = (Vec<Entry>, String, Vec<u8>, BitVec<u8, Lsb0>, Node);

#[derive(PartialEq, Debug)]
enum Node {
    Leaf(u64),
    Fork(Box<Node>, Box<Node>),
}

impl Encode for Node {
    fn encode_to<W: Output + ?Sized>(&self, dst: &mut W) {
        match self {
            Self::Leaf(x) => {
                dst.push_byte(0);
                x.encode_to(dst)
            }
            Self::Fork(a, b) => {
                dst.push_byte(1);
                a.encode_to(dst);
                b.encode_to(dst)
            }
        }
    }
}

impl Decode for Node {
    fn decode<I: Input>(src: &mut I) -> Result<Self, Error> {
        match src.read_byte()? {
            0 => Ok(Self::Leaf(u64::decode(src)?)),
            1 => Ok(Self::Fork(Box::decode(src)?, Box::decode(src)?)),
            _ => Err("invalid node".into()),
        }
    }
}

fn decode<T: Decode>(mut b: &[u8]) -> Result<T, Error> {
    T::decode_all_with_depth_limit(48, &mut b)
}

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let y = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        y ^ (y >> 31)
    }
    fn wide(&mut self) -> u128 {
        (u128::from(self.next()) << 64) | u128::from(self.next())
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
    fn tree(&mut self, depth: usize) -> Node {
        if depth == 0 {
            return Node::Leaf(self.next());
        }
        let a = Box::new(self.tree(depth - 1));
        let b = Box::new(Node::Leaf(self.next()));
        if self.next() & 1 == 0 {
            Node::Fork(a, b)
        } else {
            Node::Fork(b, a)
        }
    }
    fn magnitude(&mut self, i: usize, width: usize) -> u128 {
        let edges = [
            0,
            63,
            64,
            16383,
            16384,
            (1 << 30) - 1,
            1 << 30,
            u64::MAX as u128,
            u128::MAX,
        ];
        if i < edges.len() {
            return edges[i];
        }
        let x = self.wide();
        match i % 4 {
            0 => x & 63,
            1 => (x & 16383).max(64),
            2 => (x & ((1 << 30) - 1)).max(16384),
            _ => {
                let bits = 8 * (4 + (i / 4) % (width - 3));
                (x >> (128 - bits)) | (1 << (bits - 1))
            }
        }
    }
    fn batch(&mut self, i: usize) -> Batch {
        let entries = (0..ENTRIES)
            .map(|j| {
                let pair = (
                    Compact(self.magnitude(j, 8) as u64),
                    Compact(self.magnitude(j, 16)),
                );
                let flag = [None, Some(true), Some(false)][(i + j) % 3];
                (
                    pair,
                    self.wide(),
                    self.wide() as i128,
                    self.next() & 1 == 1,
                    OptionBool(flag),
                )
            })
            .collect();
        let mut bits = BitVec::from_vec(self.bytes(128));
        bits.truncate(1024 - i % 8);
        bits.set_uninitialized(false);
        (
            entries,
            format!("ledger {i} {}", "μ/台/🌱".repeat(180)),
            self.bytes(31400),
            bits,
            self.tree(i % 49),
        )
    }
    fn negative(&mut self, i: usize) -> Vec<u8> {
        let entry = (
            (Compact(0u64), Compact(0u128)),
            self.wide(),
            self.wide() as i128,
            true,
            OptionBool(None),
        );
        let depth = if i % 8 == 7 { 49 + i / 8 } else { 0 };
        let batch: Batch = (
            vec![entry],
            "ok".into(),
            self.bytes(32),
            BitVec::new(),
            self.tree(depth),
        );
        let mut wire = batch.encode();
        assert_eq!(Batch::decode(&mut &wire[..]).unwrap(), batch);
        match i % 8 {
            0 => {
                wire.splice(1..2, [1 + (i / 8) as u8 * 4, 0]);
            }
            1 => {
                wire.splice(2..3, [7, (i / 8) as u8, 0, 0, 0, 0]);
            }
            2 => wire.push(i as u8),
            3 => wire.truncate(41 + i / 8),
            4 => wire[38] = 0xff,
            5 => wire[35] = 2 + (i / 8) as u8,
            6 => wire[36] = 3 + (i / 8) as u8,
            _ => assert!(decode::<Batch>(&wire)
                .unwrap_err()
                .to_string()
                .contains("depth")),
        }
        wire
    }
}

fn count(dst: &mut Vec<u8>, n: usize) {
    dst.extend_from_slice(&u32::try_from(n).unwrap().to_le_bytes());
}
fn frame(dst: &mut Vec<u8>, b: &[u8]) {
    count(dst, b.len());
    dst.extend_from_slice(b);
}
fn fields_tree(dst: &mut Vec<u8>, x: &Node) {
    match x {
        Node::Leaf(v) => {
            dst.push(0);
            dst.extend_from_slice(&v.to_le_bytes());
        }
        Node::Fork(a, b) => {
            dst.push(1);
            fields_tree(dst, a);
            fields_tree(dst, b);
        }
    }
}
fn fields(dst: &mut Vec<u8>, batch: &Batch) {
    let (entries, label, blob, bits, tree) = batch;
    count(dst, entries.len());
    for ((Compact(a), Compact(b)), credit, debit, valid, flag) in entries {
        dst.extend_from_slice(&a.to_le_bytes());
        dst.extend_from_slice(&b.to_le_bytes());
        dst.extend_from_slice(&credit.to_le_bytes());
        dst.extend_from_slice(&debit.to_le_bytes());
        dst.push(*valid as u8);
        dst.push(match flag.0 {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        });
    }
    frame(dst, label.as_bytes());
    frame(dst, blob);
    count(dst, bits.len());
    dst.extend_from_slice(bits.as_raw_slice());
    fields_tree(dst, tree);
}

fn load(root: &Path, name: &str) -> Vec<Vec<u8>> {
    let raw = fs::read(root.join(name)).unwrap();
    let mut rest = &raw[..];
    let mut all = Vec::with_capacity(COUNT);
    for _ in 0..COUNT {
        let n = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        all.push(rest[4..4 + n].to_vec());
        rest = &rest[4 + n..];
    }
    assert!(rest.is_empty());
    all
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(0x5343414c);
    let (mut wire, mut values, mut compact, mut bad) = (vec![], vec![], vec![], vec![]);
    for i in 0..COUNT {
        let batch = rng.batch(i);
        fields(&mut values, &batch);
        frame(&mut wire, &batch.encode());
        let pairs: Vec<_> = batch.0.iter().map(|x| x.0).collect();
        frame(&mut compact, &pairs.encode());
    }
    for i in 0..COUNT {
        frame(&mut bad, &rng.negative(i));
    }
    for (name, data) in [
        ("canonical.bin", wire),
        ("values.bin", values),
        ("compact.bin", compact),
        ("malformed.bin", bad),
    ] {
        fs::write(root.join(name), data).unwrap();
    }
}

fn verify(root: &Path) {
    let mut rng = SplitMix64(0x5343414c);
    let batches = load(root, "hirsel.bin");
    let compact = load(root, "hirsel-compact.bin");
    for i in 0..COUNT {
        let batch = rng.batch(i);
        let got = decode::<Batch>(&batches[i]).unwrap();
        assert_eq!(batch, got);
        assert_eq!(got.encode(), batches[i]);
        let pairs: Vec<_> = batch.0.iter().map(|x| x.0).collect();
        assert_eq!(decode::<Vec<Amount>>(&compact[i]).unwrap(), pairs);
        assert_eq!(pairs.encode(), compact[i]);
    }
    let rejected: Vec<_> = load(root, "malformed.bin")
        .iter()
        .map(|b| decode::<Batch>(b).is_err() as u8)
        .collect();
    assert_eq!(rejected, [1; COUNT]);
    fs::write(root.join("rejected.bin"), rejected).unwrap();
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
            let inputs = load(root, "canonical.bin");
            let mut messages = Vec::with_capacity(COUNT);
            let ns = measure(dir, || {
                for b in &inputs {
                    messages.push(decode::<Batch>(b).unwrap());
                }
            });
            for batch in &messages {
                fields(&mut result, batch);
            }
            (ns, COUNT)
        }
        "encode" => {
            let inputs = load(root, "canonical.bin");
            let messages: Vec<_> = inputs.iter().map(|b| decode::<Batch>(b).unwrap()).collect();
            result.reserve(inputs.iter().map(|b| b.len() + 4).sum());
            let ns = measure(dir, || {
                for batch in &messages {
                    let n = batch.encoded_size();
                    let bytes = batch.encode();
                    assert_eq!(n, bytes.len());
                    frame(&mut result, &bytes);
                }
            });
            (ns, COUNT)
        }
        "compact" => {
            let inputs = load(root, "compact.bin");
            result.reserve(inputs.iter().map(|b| b.len() + 4).sum());
            let ns = measure(dir, || {
                for b in &inputs {
                    let pairs = decode::<Vec<Amount>>(b).unwrap();
                    frame(&mut result, &pairs.encode());
                }
            });
            (ns, COUNT * ENTRIES)
        }
        "reject" => {
            let bad = load(root, "malformed.bin");
            result.reserve(128 * COUNT);
            let ns = measure(dir, || {
                for _ in 0..128 {
                    for b in &bad {
                        result.push(decode::<Batch>(b).is_err() as u8);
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
