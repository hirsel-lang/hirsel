use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::{Identity, MultiscalarMul, VartimeMultiscalarMul};
use rand_core::{CryptoRng, RngCore};
use schnorrkel::context::attach_rng;
use schnorrkel::{ExpansionMode, Keypair, MiniSecretKey, PublicKey, Signature, signing_context};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const SEED: u64 = 0x52495354;
const POINTS: usize = 4096;
const PRODUCTS: usize = 2048;
const SUMS: usize = 16;
const SIZES: [usize; 4] = [8, 32, 128, 512];
const SIGNATURES: usize = 1024;
const CONTEXTS: [&[u8]; 4] = [b"substrate", b"", b"signing-context", b"session/handover@example"];

/// SplitMix64. It also stands in for the operating system's generator when signing, so that
/// the corpus is the same on every run. Never do that with a key that matters.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0; N];
        self.fill_bytes(&mut out);
        out
    }
}

impl RngCore for Rng {
    fn next_u32(&mut self) -> u32 {
        self.next_u64() as u32
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn fill_bytes(&mut self, out: &mut [u8]) {
        for chunk in out.chunks_mut(8) {
            chunk.copy_from_slice(&self.next_u64().to_le_bytes()[..chunk.len()]);
        }
    }

    fn try_fill_bytes(&mut self, out: &mut [u8]) -> Result<(), rand_core::Error> {
        self.fill_bytes(out);
        Ok(())
    }
}

impl CryptoRng for Rng {}

fn frame(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

/// One input: a point encoding in `public` alone (0) or a signature check (1).
#[derive(Clone)]
struct Case {
    what: u32,
    public: Vec<u8>,
    context: Vec<u8>,
    message: Vec<u8>,
    signature: Vec<u8>,
}

fn store(cases: &[Case]) -> Vec<u8> {
    let mut out = Vec::new();
    for case in cases {
        out.extend_from_slice(&case.what.to_le_bytes());
        for field in [&case.public, &case.context, &case.message, &case.signature] {
            frame(&mut out, field);
        }
    }
    out
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        head
    }

    fn word(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }

    fn frame(&mut self) -> Vec<u8> {
        let n = self.word() as usize;
        self.take(n).to_vec()
    }
}

fn load(dir: &Path, name: &str) -> Vec<Case> {
    let data = fs::read(dir.join(name)).unwrap();
    let mut input = Input(&data);
    let mut cases = Vec::new();
    while !input.0.is_empty() {
        cases.push(Case {
            what: input.word(),
            public: input.frame(),
            context: input.frame(),
            message: input.frame(),
            signature: input.frame(),
        });
    }
    cases
}

fn blocks<const N: usize>(dir: &Path, name: &str) -> Vec<[u8; N]> {
    let data = fs::read(dir.join(name)).unwrap();
    assert_eq!(data.len() % N, 0);
    data.chunks(N).map(|chunk| chunk.try_into().unwrap()).collect()
}

/// a + b on little-endian integers below 2^255, for encodings above the modulus.
fn plus(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
    let mut out = [0; 32];
    let mut carry = 0;
    for i in 0..32 {
        let sum = a[i] as u32 + b[i] as u32 + carry;
        out[i] = sum as u8;
        carry = sum >> 8;
    }
    assert_eq!(carry, 0);
    out
}

/// 2^255 - 19 - s for a field element s that is not zero.
fn negated(s: &[u8; 32]) -> [u8; 32] {
    let mut out = [0; 32];
    let mut borrow = 0;
    for i in 0..32 {
        let p = [0xed, 0xff, 0x7f][(i > 0) as usize + (i == 31) as usize];
        let difference = p - s[i] as i32 - borrow;
        out[i] = difference as u8;
        borrow = (difference < 0) as i32;
    }
    assert_eq!(borrow, 0);
    out
}

const ORDER: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];

fn decodes(data: &[u8]) -> bool {
    CompressedRistretto::from_slice(data).is_ok_and(|point| point.decompress().is_some())
}

fn bad_encoding(rng: &mut Rng, points: &[[u8; 32]], i: usize) -> Vec<u8> {
    let good = points[rng.below(POINTS)];
    match i / 32 {
        // The nineteen encodings from the modulus up, then the unused top bit.
        0 if i < 19 => {
            let mut out = negated(&{
                let mut one = [0; 32];
                one[0] = 1;
                one
            });
            let mut step = [0; 32];
            step[0] = 1 + i as u8;
            out = plus(&out, &step);
            out.to_vec()
        }
        0 => {
            let mut out = good;
            out[31] |= 0x80;
            out.to_vec()
        }
        1 if i < 56 => negated(&good).to_vec(),
        // Wrong lengths.
        1 => {
            let mut out = good.to_vec();
            out.resize([0, 1, 16, 31, 33, 40, 63, 64][i - 56], 0);
            out
        }
        // Canonical and not negative, but no point has them.
        _ => loop {
            let mut out: [u8; 32] = rng.bytes();
            out[0] &= 0xfe;
            out[31] &= 0x7f;
            if !decodes(&out) {
                return out.to_vec();
            }
        },
    }
}

fn bad_signature(rng: &mut Rng, points: &[[u8; 32]], good: &[Case], kind: usize) -> Case {
    let mut case = good[rng.below(SIGNATURES)].clone();
    while case.message.is_empty() {
        case = good[rng.below(SIGNATURES)].clone();
    }
    let bit = 1 << rng.below(8);
    match kind {
        0 => case.signature[rng.below(32)] ^= bit,
        1 => case.signature[32 + rng.below(31)] ^= bit,
        2 => case.signature[63] &= 0x7f,
        3 => {
            let mut s: [u8; 32] = case.signature[32..].try_into().unwrap();
            s[31] &= 0x7f;
            s = plus(&s, &ORDER);
            s[31] |= 0x80;
            case.signature[32..].copy_from_slice(&s);
        }
        4 => {
            let at = rng.below(case.message.len());
            case.message[at] ^= bit;
        }
        5 => case.context.push(b'x'),
        6 => case.public = points[rng.below(POINTS)].to_vec(),
        7 => {
            let i = rng.below(128);
            let bad = bad_encoding(rng, points, i);
            if rng.below(2) == 0 {
                case.public = bad;
            } else {
                case.signature.splice(..32, bad);
            }
        }
        _ => unreachable!(),
    }
    case
}

fn generate(dir: &Path) {
    let mut rng = Rng(SEED);
    let uniform: Vec<[u8; 64]> = (0..POINTS).map(|_| rng.bytes()).collect();
    let points: Vec<[u8; 32]> = (0..POINTS)
        .map(|_| RistrettoPoint::from_uniform_bytes(&rng.bytes()).compress().to_bytes())
        .collect();
    let random = |rng: &mut Rng| Scalar::from_bytes_mod_order_wide(&rng.bytes());
    let mut scalars: Vec<Scalar> = (0..PRODUCTS).map(|_| random(&mut rng)).collect();
    let top = Scalar::from(1u64 << 63) * Scalar::from(1u64 << 63) * Scalar::from(4u64);
    let edges = [
        Scalar::ZERO,
        Scalar::ONE,
        -Scalar::ONE,
        Scalar::from(2u64),
        top,
        top - Scalar::ONE,
        -top,
        Scalar::from(u64::MAX),
    ];
    scalars[..edges.len()].copy_from_slice(&edges);
    let mut sums = Vec::new();
    for size in SIZES {
        for nth in 0..SUMS {
            let mut chosen: Vec<[u8; 32]> = (0..size).map(|_| points[rng.below(POINTS)]).collect();
            let mut factors: Vec<Scalar> = (0..size).map(|_| random(&mut rng)).collect();
            // One sum of each size holds the edge scalars, and one a point and its opposite.
            if nth == 0 {
                factors[..edges.len()].copy_from_slice(&edges);
            }
            if nth == 1 {
                chosen[1] = chosen[0];
                factors[1] = -factors[0];
                chosen[2] = [0; 32];
            }
            sums.extend_from_slice(&(size as u32).to_le_bytes());
            factors.iter().for_each(|s| sums.extend_from_slice(s.as_bytes()));
            chosen.iter().for_each(|p| sums.extend_from_slice(p));
        }
    }
    let mut good = Vec::new();
    for i in 0..SIGNATURES {
        let mini = MiniSecretKey::from_bytes(&rng.bytes::<32>()).unwrap();
        let pair: Keypair = mini.expand_to_keypair(ExpansionMode::Uniform);
        let context = if i % 2 == 0 { CONTEXTS[0] } else { CONTEXTS[rng.below(CONTEXTS.len())] };
        let mut message = vec![0; rng.below(256)];
        rng.fill_bytes(&mut message);
        let transcript = attach_rng(signing_context(context).bytes(&message), rng.clone());
        rng.next_u64();
        good.push(Case {
            what: 1,
            public: pair.public.to_bytes().to_vec(),
            context: context.to_vec(),
            message,
            signature: pair.sign(transcript).to_bytes().to_vec(),
        });
    }
    let mut bad = Vec::new();
    for i in 0..128 {
        bad.push(Case {
            what: 0,
            public: bad_encoding(&mut rng, &points, i),
            context: Vec::new(),
            message: Vec::new(),
            signature: Vec::new(),
        });
    }
    for i in 0..128 {
        bad.push(bad_signature(&mut rng, &points, &good, i / 16));
    }
    let scalars: Vec<[u8; 32]> = scalars.iter().map(Scalar::to_bytes).collect();
    fs::write(dir.join("uniform.bin"), uniform.concat()).unwrap();
    fs::write(dir.join("points.bin"), points.concat()).unwrap();
    fs::write(dir.join("scalars.bin"), scalars.concat()).unwrap();
    fs::write(dir.join("sums.bin"), sums).unwrap();
    fs::write(dir.join("signatures.bin"), store(&good)).unwrap();
    fs::write(dir.join("damaged.bin"), store(&bad)).unwrap();
}

fn decode(data: &[u8]) -> RistrettoPoint {
    CompressedRistretto::from_slice(data).unwrap().decompress().unwrap()
}

fn load_products(dir: &Path) -> (Vec<Scalar>, Vec<RistrettoPoint>) {
    let points = blocks::<32>(dir, "points.bin");
    let scalars = blocks::<32>(dir, "scalars.bin");
    assert_eq!((points.len(), scalars.len()), (POINTS, PRODUCTS));
    (
        scalars.iter().map(|s| Scalar::from_canonical_bytes(*s).unwrap()).collect(),
        points[..PRODUCTS].iter().map(|p| decode(p)).collect(),
    )
}

fn load_sums(dir: &Path) -> Vec<(Vec<Scalar>, Vec<RistrettoPoint>)> {
    let data = fs::read(dir.join("sums.bin")).unwrap();
    let mut input = Input(&data);
    let mut sums = Vec::new();
    while !input.0.is_empty() {
        let n = input.word() as usize;
        let scalar = |s: &[u8]| Scalar::from_canonical_bytes(s.try_into().unwrap()).unwrap();
        sums.push((
            input.take(32 * n).chunks(32).map(scalar).collect(),
            input.take(32 * n).chunks(32).map(decode).collect(),
        ));
    }
    sums
}

fn mul_vartime(s: &Scalar, p: &RistrettoPoint) -> RistrettoPoint {
    RistrettoPoint::vartime_double_scalar_mul_basepoint(s, p, &Scalar::ZERO)
}

fn mul_base_vartime(s: &Scalar) -> RistrettoPoint {
    RistrettoPoint::vartime_double_scalar_mul_basepoint(
        &Scalar::ZERO,
        &RistrettoPoint::identity(),
        s,
    )
}

fn verify(case: &Case) -> bool {
    let Ok(public) = PublicKey::from_bytes(&case.public) else {
        return false;
    };
    let Ok(signature) = Signature::from_bytes(&case.signature) else {
        return false;
    };
    public.verify_simple(&case.context, &case.message, &signature).is_ok()
}

fn accepts(case: &Case) -> bool {
    match case.what {
        0 => decodes(&case.public),
        1 => verify(case),
        _ => unreachable!(),
    }
}

fn check(dir: &Path) {
    let mut out = Vec::new();
    for data in blocks::<64>(dir, "uniform.bin") {
        out.extend_from_slice(RistrettoPoint::from_uniform_bytes(&data).compress().as_bytes());
    }
    fs::write(dir.join("peer.uniform"), &out).unwrap();
    out.clear();
    for data in blocks::<32>(dir, "points.bin") {
        out.extend_from_slice(decode(&data).compress().as_bytes());
    }
    fs::write(dir.join("peer.encoded"), &out).unwrap();
    out.clear();
    let (scalars, points) = load_products(dir);
    for (s, p) in scalars.iter().zip(&points) {
        let (constant, vartime) = (p * s, mul_vartime(s, p));
        assert_eq!(constant.compress(), vartime.compress());
        out.extend_from_slice(vartime.compress().as_bytes());
        let (constant, vartime) = (RistrettoPoint::mul_base(s), mul_base_vartime(s));
        assert_eq!(constant.compress(), vartime.compress());
        out.extend_from_slice(vartime.compress().as_bytes());
    }
    fs::write(dir.join("peer.products"), &out).unwrap();
    out.clear();
    for (scalars, points) in load_sums(dir) {
        let vartime = RistrettoPoint::vartime_multiscalar_mul(&scalars, &points);
        let constant = RistrettoPoint::multiscalar_mul(&scalars, &points);
        assert_eq!(constant.compress(), vartime.compress());
        out.extend_from_slice(vartime.compress().as_bytes());
    }
    fs::write(dir.join("peer.sums"), &out).unwrap();
    let mut text = String::new();
    for name in ["signatures.bin", "damaged.bin"] {
        for (i, case) in load(dir, name).iter().enumerate() {
            writeln!(text, "{name} {i} {} {}", case.what, accepts(case) as u8).unwrap();
        }
    }
    fs::write(dir.join("peer.verdicts"), text).unwrap();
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
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(&args[1]);
    let op = args[2].as_str();
    let window = args.get(3).map(PathBuf::from).filter(|at| at.join("perf.ctl").exists());
    let window = window.as_deref();
    let mut out: Vec<u8> = Vec::new();
    let mut results: Vec<RistrettoPoint> = Vec::new();
    let units;
    let ns;
    match op {
        "generate" => return generate(&dir),
        "check" => return check(&dir),
        "decode-encode" => {
            let data = blocks::<32>(&dir, "points.bin");
            units = data.len();
            out.reserve(32 * units);
            ns = timed(window, || {
                for bytes in &data {
                    let point = CompressedRistretto(*bytes).decompress().unwrap();
                    out.extend_from_slice(black_box(point).compress().as_bytes());
                }
            });
        }
        "mul-base" | "mul-base-vs-ct" | "mul" | "mul-vs-ct" => {
            let (scalars, points) = load_products(&dir);
            units = scalars.len();
            results.reserve(units);
            ns = timed(window, || match op {
                "mul-base" => results.extend(scalars.iter().map(mul_base_vartime)),
                "mul-base-vs-ct" => results.extend(scalars.iter().map(RistrettoPoint::mul_base)),
                "mul" => results.extend(scalars.iter().zip(&points).map(|(s, p)| mul_vartime(s, p))),
                _ => results.extend(scalars.iter().zip(&points).map(|(s, p)| p * s)),
            });
        }
        "msm-32" | "msm-128" | "msm-512" => {
            let size: usize = op[4..].parse().unwrap();
            let sums: Vec<_> = load_sums(&dir).into_iter().filter(|sum| sum.0.len() == size).collect();
            assert_eq!(sums.len(), SUMS);
            units = SUMS * size;
            results.reserve(SUMS);
            ns = timed(window, || {
                for (scalars, points) in &sums {
                    results.push(RistrettoPoint::vartime_multiscalar_mul(scalars, points));
                }
            });
        }
        "verify" => {
            let cases = load(&dir, "signatures.bin");
            units = cases.len();
            out.reserve(units);
            ns = timed(window, || {
                for case in &cases {
                    out.push(verify(case) as u8);
                }
            });
        }
        _ => panic!("unknown row"),
    }
    for point in &results {
        out.extend_from_slice(point.compress().as_bytes());
    }
    let mut hex = String::new();
    for byte in Sha256::digest(&out) {
        write!(hex, "{byte:02x}").unwrap();
    }
    println!("{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{hex}\",\"kernel_ns\":{ns}}}");
}
