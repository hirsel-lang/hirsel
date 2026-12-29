use blake2b_simd::{Hash, Params, State, benchmarks};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::time::Instant;

const SEED: u64 = 0x424c3242;
const SHORT: usize = 262144;
const STREAMS: usize = 32768;
const LARGE: [usize; 4] = [65536, 262144, 1048576, 16777216];
const KEYED: usize = 65536;
const BULK: usize = 16777216;
const MIB: usize = 1048576;

#[link(name = "crypto")]
unsafe extern "C" {
    fn SHA256(data: *const u8, len: usize, out: *mut u8) -> *mut u8;
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    unsafe { SHA256(data.as_ptr(), data.len(), out.as_mut_ptr()) };
    out
}

fn hex(data: &[u8]) -> String {
    let mut out = String::new();
    for byte in data {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

/// SplitMix64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The first `n` bytes of the message stream; `n` is a multiple of 8.
fn stream(n: usize) -> Vec<u8> {
    let mut rng = Rng(SEED + 1);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n / 8 {
        out.extend_from_slice(&rng.next().to_le_bytes());
    }
    out
}

fn slices(rng: &mut Rng, size: usize, out: &mut Vec<u32>) {
    let mut left = size;
    while left > 0 {
        let cut = left.min(37 + rng.below(215));
        out.push(cut as u32);
        left -= cut;
    }
}

struct Corpus {
    data: Vec<u8>,
    /// Every length in the order of the messages. A stream's length is followed by its slices.
    lengths: Vec<u32>,
}

fn corpus() -> Corpus {
    let mut rng = Rng(SEED);
    let mut lengths = Vec::new();
    let mut total = 0;
    for _ in 0..SHORT {
        let n = rng.below(129);
        lengths.push(n as u32);
        total += n;
    }
    for _ in 0..STREAMS {
        let base = 512 << rng.below(4);
        let n = base + rng.below(base + 1);
        lengths.push(n as u32);
        slices(&mut rng, n, &mut lengths);
        total += n;
    }
    for n in LARGE {
        lengths.push(n as u32);
        total += n;
    }
    for _ in 0..KEYED {
        let key = 16 << rng.below(3);
        let n = rng.below(129);
        lengths.extend([key as u32, n as u32]);
        total += key + n;
    }
    Corpus { data: stream(total.next_multiple_of(8)), lengths }
}

struct Reader<'a> {
    data: &'a [u8],
    lengths: std::slice::Iter<'a, u32>,
}

impl<'a> Reader<'a> {
    fn length(&mut self) -> usize {
        *self.lengths.next().unwrap() as usize
    }

    fn take(&mut self) -> &'a [u8] {
        let n = self.length();
        let (head, tail) = self.data.split_at(n);
        self.data = tail;
        head
    }
}

/// The crate picks AVX2 by itself: the build assumes it, so nothing is asked at run time.
fn params(portable: bool, width: usize) -> Params {
    let mut out = Params::new();
    if portable {
        benchmarks::force_portable(&mut out);
    }
    out.hash_length(width);
    out
}

fn put(out: &mut Vec<u8>, hash: Hash) {
    out.extend_from_slice(hash.as_bytes());
}

fn sliced(out: &mut Vec<u8>, mut state: State, mut message: &[u8], cuts: &[u32]) {
    for cut in cuts {
        let (head, tail) = message.split_at(*cut as usize);
        state.update(head);
        message = tail;
    }
    assert!(message.is_empty());
    put(out, state.finalize());
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// RFC 7693, appendix E: the generator of the self-test's messages and keys.
fn selftest_seq(n: usize, seed: u32) -> Vec<u8> {
    let mut a = 0xdead4badu32.wrapping_mul(seed);
    let mut b = 1u32;
    let mut out = Vec::new();
    for _ in 0..n {
        let t = a.wrapping_add(b);
        a = b;
        b = t;
        out.push((t >> 24) as u8);
    }
    out
}

fn published(portable: bool, path: &str) {
    let mut rows = 0;
    for line in fs::read_to_string(path).unwrap().lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let [kind, key, n, want] = fields[..] else { panic!("bad line") };
        let key: Vec<u8> = (0..key.parse::<u8>().unwrap()).collect();
        let want = unhex(want);
        let message: Vec<u8> = match kind {
            "count" => (0..n.parse::<usize>().unwrap()).map(|i| i as u8).collect(),
            "abc" => b"abc".to_vec(),
            "selftest" => {
                let mut all = Vec::new();
                for width in [20, 32, 48, 64] {
                    for n in [0, 3, 128, 129, 255, 1024] {
                        let input = selftest_seq(n, n as u32);
                        put(&mut all, params(portable, width).hash(&input));
                        let key = selftest_seq(width, width as u32);
                        put(&mut all, params(portable, width).key(&key).hash(&input));
                    }
                }
                all
            }
            _ => panic!("bad kind"),
        };
        assert_eq!(params(portable, want.len()).key(&key).hash(&message).as_bytes(), want, "{line}");
        rows += 1;
    }
    assert_eq!(rows, 14);
}

/// 0 for accepted, 1 for a refused width and 2 for a refused key.
fn verdict(width: usize, key: &[u8]) -> u8 {
    let Err(panic) = catch_unwind(|| params(false, width).key(key).to_state()) else {
        return 0;
    };
    let text = panic.downcast::<String>().unwrap();
    if text.starts_with("Bad hash length") {
        1
    } else if text.starts_with("Bad key length") {
        2
    } else {
        panic!("{text}")
    }
}

fn check(dir: &Path, portable: bool, vectors: &str) {
    published(portable, vectors);
    let corpus = corpus();
    let write = |name: &str, out: &mut Vec<u8>| {
        fs::write(dir.join(format!("peer.{name}")), &out).unwrap();
        out.clear();
    };
    let mut out: Vec<u8> = corpus.lengths.iter().flat_map(|n| n.to_le_bytes()).collect();
    out.extend_from_slice(&sha256(&corpus.data));
    write("corpus", &mut out);
    let mut at = Reader { data: &corpus.data, lengths: corpus.lengths.iter() };
    for _ in 0..SHORT {
        let message = at.take();
        for width in [32, 64] {
            put(&mut out, params(portable, width).hash(message));
        }
    }
    write("short", &mut out);
    for _ in 0..STREAMS {
        let message = at.take();
        let mut cuts = Vec::new();
        let mut left = message.len();
        while left > 0 {
            let cut = at.length();
            cuts.push(cut as u32);
            left -= cut;
        }
        for width in [32, 64] {
            let from = out.len();
            sliced(&mut out, params(portable, width).to_state(), message, &cuts);
            assert_eq!(params(portable, width).hash(message).as_bytes(), &out[from..]);
        }
    }
    write("streams", &mut out);
    for _ in LARGE {
        let message = at.take();
        for width in [32, 64] {
            put(&mut out, params(portable, width).hash(message));
        }
    }
    write("large", &mut out);
    for _ in 0..KEYED {
        let (size, n) = (at.length(), at.length());
        let (key, tail) = at.data.split_at(size);
        let (message, tail) = tail.split_at(n);
        at.data = tail;
        for width in [32, 64] {
            put(&mut out, params(portable, width).key(key).to_state().update(message).finalize());
        }
    }
    write("keyed", &mut out);
    assert!(at.lengths.next().is_none() && at.data.len() < 8);
    std::panic::set_hook(Box::new(|_| {}));
    for width in 0..=66 {
        for size in 0..=66 {
            let key = &corpus.data[..size];
            out.push(verdict(width, key));
            if out.last() == Some(&0) {
                put(&mut out, params(portable, width).key(key).hash(&corpus.data[..3 * size]));
            }
        }
    }
    write("widths", &mut out);
}

fn control(window: Option<&Path>, command: &str) {
    if let Some(dir) = window {
        let mut ctl = OpenOptions::new().write(true).open(dir.join("perf.ctl")).unwrap();
        ctl.write_all(command.as_bytes()).unwrap();
        let mut ack = [0; 5];
        File::open(dir.join("perf.ack")).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let portable = match args[1].as_str() {
        "avx2" => false,
        "portable" => true,
        _ => panic!("unknown engine"),
    };
    let dir = PathBuf::from(&args[2]);
    let op = args[3].as_str();
    if op == "check" {
        return check(&dir, portable, &args[4]);
    }
    let window = args.get(4).map(PathBuf::from).filter(|at| at.join("perf.ctl").exists());
    let window = window.as_deref();
    let data = stream(BULK);
    let mut out: Vec<u8> = Vec::with_capacity(BULK);
    let mut cuts = Vec::new();
    let mut spans = Vec::new();
    if op == "sliced-512" {
        let mut rng = Rng(SEED + 2);
        for _ in 0..BULK / 4096 {
            let first = cuts.len();
            slices(&mut rng, 4096, &mut cuts);
            spans.push(first..cuts.len());
        }
    }
    control(window, "enable\n");
    let begin = Instant::now();
    let units = match op {
        "short-256" | "short-512" => {
            let params = params(portable, if op == "short-256" { 32 } else { 64 });
            for message in data.chunks_exact(64) {
                put(&mut out, params.hash(message));
            }
            BULK / 64
        }
        "keyed-256" => {
            for record in data.chunks_exact(128) {
                let (key, message) = record.split_at(64);
                put(&mut out, params(portable, 32).key(&key[..32]).to_state().update(message).finalize());
            }
            BULK / 128
        }
        "sliced-512" => {
            let params = params(portable, 64);
            for (message, span) in data.chunks_exact(4096).zip(&spans) {
                sliced(&mut out, params.to_state(), message, &cuts[span.clone()]);
            }
            BULK
        }
        "long-512" => {
            let params = params(portable, 64);
            for message in data.chunks_exact(MIB) {
                put(&mut out, params.hash(message));
            }
            BULK
        }
        _ => panic!("unknown row"),
    };
    let ns = begin.elapsed().as_nanos();
    control(window, "disable\n");
    let digest = hex(&sha256(&out));
    println!("{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{digest}\",\"kernel_ns\":{ns}}}");
}
