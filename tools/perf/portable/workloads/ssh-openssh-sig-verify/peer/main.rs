use ssh_key::private::{Ed25519Keypair, KeypairData};
use ssh_key::{Error, HashAlg, LineEnding, PrivateKey, PublicKey, SshSig};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const SEED: u64 = 0x53534853;
const KEYS: usize = 8192;
const SHORT: usize = 2048;
const MIDDLE: usize = 1024;
const LONG: usize = 1024;
const POOL: usize = 1 << 20;
const LONG_BYTES: usize = 1 << 16;
const DAMAGED: usize = 256;
const NAMESPACES: [&str; 6] = [
    "git",
    "file",
    "email",
    "backup-manifest",
    "release@example.com",
    "package-index@mirror.example",
];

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

fn frame(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

/// One input: a key line (0), a key blob (1) or an armored signature (2), with the expected key,
/// the message as a slice of the pool and the namespace the caller asks for.
#[derive(Clone)]
struct Case {
    what: u32,
    key: u32,
    at: u32,
    len: u32,
    namespace: String,
    data: Vec<u8>,
}

fn store(cases: &[Case]) -> Vec<u8> {
    let mut out = Vec::new();
    for case in cases {
        for word in [case.what, case.key, case.at, case.len] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        frame(&mut out, case.namespace.as_bytes());
        frame(&mut out, &case.data);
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

    fn frame(&mut self) -> &'a [u8] {
        let n = self.word() as usize;
        self.take(n)
    }
}

fn load(dir: &Path, name: &str) -> Vec<Case> {
    let data = fs::read(dir.join(name)).unwrap();
    let mut input = Input(&data);
    let mut cases = Vec::new();
    while !input.0.is_empty() {
        cases.push(Case {
            what: input.word(),
            key: input.word(),
            at: input.word(),
            len: input.word(),
            namespace: String::from_utf8(input.frame().to_vec()).unwrap(),
            data: input.frame().to_vec(),
        });
    }
    cases
}

fn message<'a>(pool: &'a [u8], case: &Case) -> &'a [u8] {
    &pool[case.at as usize..][..case.len as usize]
}

fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut word = [0u8; 3];
        word[..chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes([0, word[0], word[1], word[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(DIGITS[(bits >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn armor(digits: &str) -> Vec<u8> {
    let mut out = String::from("-----BEGIN SSH SIGNATURE-----\n");
    for line in digits.as_bytes().chunks(70) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push('\n');
    }
    out.push_str("-----END SSH SIGNATURE-----\n");
    out.into_bytes()
}

fn digits_of(armored: &[u8]) -> String {
    let text = std::str::from_utf8(armored).unwrap();
    text.lines().filter(|line| !line.starts_with('-')).collect()
}

fn blob_of(case: &Case) -> Vec<u8> {
    let sig = SshSig::from_pem(&case.data).unwrap();
    let mut blob = Vec::new();
    ssh_key::encoding::Encode::encode(&sig, &mut blob).unwrap();
    assert_eq!(armor(&base64(&blob)), case.data);
    blob
}

fn damage(rng: &mut Rng, keys: &[PublicKey], good: &[Case], pool: &mut Vec<u8>) -> Vec<Case> {
    let mut out = Vec::new();
    for i in 0..DAMAGED {
        let (kind, nth) = (i / 32, i % 32);
        let mut case = good[rng.below(SHORT)].clone();
        match kind {
            0 | 1 => {
                let n = case.data.len();
                let start = if kind == 0 { 0 } else { n - 28 };
                let at = start + rng.below(27);
                case.data[at] = if case.data[at] == b'-' { b'_' } else { b'-' };
            }
            2 if nth < 8 => {
                case.what = 0;
                let key = base64(&keys[case.key as usize].to_bytes().unwrap());
                case.data = format!("ssh-ed25519 {key}{}", "=".repeat(1 + nth % 4)).into_bytes();
            }
            2 => {
                while !digits_of(&case.data).ends_with('=') {
                    case = good[rng.below(SHORT)].clone();
                }
                let mut digits = digits_of(&case.data).into_bytes();
                if nth < 20 {
                    let at = digits.iter().position(|&c| c == b'=').unwrap() - 1;
                    assert!(matches!(digits[at], b'A'..=b'Y' | b'a'..=b'y' | b'0'..=b'8'));
                    digits[at] += 1;
                } else {
                    digits.pop();
                }
                case.data = armor(std::str::from_utf8(&digits).unwrap());
            }
            3 if nth < 16 => {
                let blob = keys[case.key as usize].to_bytes().unwrap();
                let cut = &blob[..1 + rng.below(blob.len() - 1)];
                case.what = (nth / 8) as u32;
                case.data = if case.what == 0 {
                    format!("ssh-ed25519 {}", base64(cut)).into_bytes()
                } else {
                    cut.to_vec()
                };
            }
            3 => {
                let blob = blob_of(&case);
                case.data = armor(&base64(&blob[..1 + rng.below(blob.len() - 1)]));
            }
            4 => {
                let other = NAMESPACES[rng.below(NAMESPACES.len())];
                case.namespace = if other == case.namespace {
                    format!("{other}x")
                } else {
                    other.to_string()
                };
            }
            5 => {
                let mut blob = blob_of(&case);
                let at = blob.len() - 64 + rng.below(64);
                blob[at] ^= 1 << rng.below(8);
                case.data = armor(&base64(&blob));
            }
            6 => {
                let mut changed = message(pool, &case).to_vec();
                let at = rng.below(changed.len());
                changed[at] ^= 1 << rng.below(8);
                case.at = pool.len() as u32;
                pool.extend_from_slice(&changed);
            }
            7 => {
                let mut blob = blob_of(&case);
                let version = if nth < 16 {
                    2 + nth as u32
                } else {
                    rng.next() as u32 | 2
                };
                blob[6..10].copy_from_slice(&version.to_be_bytes());
                case.data = armor(&base64(&blob));
            }
            _ => unreachable!(),
        }
        out.push(case);
    }
    out
}

fn generate(dir: &Path) {
    let mut rng = Rng(SEED);
    let mut pool = Vec::with_capacity(POOL + (1 << 16));
    while pool.len() < POOL {
        pool.extend_from_slice(&rng.next().to_le_bytes());
    }
    let mut private = Vec::new();
    let mut lines = String::new();
    let mut blobs = Vec::new();
    for i in 0..KEYS {
        let mut seed = [0u8; 32];
        for word in seed.chunks_mut(8) {
            word.copy_from_slice(&rng.next().to_le_bytes());
        }
        let pair = KeypairData::from(Ed25519Keypair::from_seed(&seed));
        let mut key = PrivateKey::new(pair, "").unwrap();
        match rng.below(4) {
            0 => {}
            1 => key.set_comment(format!("user{i}@host{}.example", rng.below(1000))),
            2 => key.set_comment(format!("deploy key {i}")),
            3 => key.set_comment(format!("{:016x}{:016x}", rng.next(), rng.next())),
            _ => unreachable!(),
        }
        lines.push_str(&key.public_key().to_openssh().unwrap());
        lines.push('\n');
        frame(&mut blobs, &key.public_key().to_bytes().unwrap());
        private.push(key);
    }
    let mut good = Vec::new();
    for i in 0..SHORT + MIDDLE + LONG {
        let len = if i < SHORT {
            64 + rng.below(192)
        } else if i < SHORT + MIDDLE {
            256 + rng.below(LONG_BYTES - 256)
        } else {
            LONG_BYTES
        };
        let at = rng.below(POOL - len + 1);
        let key = rng.below(KEYS);
        let namespace = NAMESPACES[rng.below(NAMESPACES.len())];
        let hash = if i % 2 == 0 {
            HashAlg::Sha256
        } else {
            HashAlg::Sha512
        };
        let sig = private[key]
            .sign(namespace, hash, &pool[at..at + len])
            .unwrap();
        good.push(Case {
            what: 2,
            key: key as u32,
            at: at as u32,
            len: len as u32,
            namespace: namespace.to_string(),
            data: sig.to_pem(LineEnding::LF).unwrap().into_bytes(),
        });
    }
    let keys: Vec<PublicKey> = private.iter().map(|key| key.public_key().clone()).collect();
    let bad = damage(&mut rng, &keys, &good, &mut pool);
    fs::write(dir.join("authorized_keys"), lines).unwrap();
    fs::write(dir.join("blobs.bin"), blobs).unwrap();
    fs::write(dir.join("payload.bin"), pool).unwrap();
    fs::write(dir.join("signatures.bin"), store(&good)).unwrap();
    fs::write(dir.join("damaged.bin"), store(&bad)).unwrap();
}

fn load_lines(dir: &Path) -> Vec<String> {
    let text = fs::read_to_string(dir.join("authorized_keys")).unwrap();
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    assert_eq!(lines.len(), KEYS);
    lines
}

fn load_blobs(dir: &Path) -> Vec<Vec<u8>> {
    let data = fs::read(dir.join("blobs.bin")).unwrap();
    let mut input = Input(&data);
    let blobs: Vec<Vec<u8>> = (0..KEYS).map(|_| input.frame().to_vec()).collect();
    assert!(input.0.is_empty());
    blobs
}

fn reason(error: &Error) -> &'static str {
    match error {
        Error::Version { .. } => "version",
        Error::Namespace => "namespace",
        Error::PublicKey => "key",
        Error::Signature | Error::Crypto => "signature",
        _ => "malformed",
    }
}

fn verdict(pool: &[u8], keys: &[PublicKey], case: &Case) -> Result<(), Error> {
    match case.what {
        0 => PublicKey::from_openssh(std::str::from_utf8(&case.data).unwrap()).map(drop),
        1 => PublicKey::from_bytes(&case.data).map(drop),
        2 => {
            let sig = SshSig::from_pem(&case.data)?;
            keys[case.key as usize].verify(&case.namespace, message(pool, case), &sig)
        }
        _ => unreachable!(),
    }
}

fn check(dir: &Path) {
    let pool = fs::read(dir.join("payload.bin")).unwrap();
    let mut keys = Vec::new();
    let mut out = Vec::new();
    for (line, blob) in load_lines(dir).iter().zip(load_blobs(dir)) {
        let from_line = PublicKey::from_openssh(line).unwrap();
        let from_blob = PublicKey::from_bytes(&blob).unwrap();
        for key in [&from_line, &from_blob] {
            frame(
                &mut out,
                key.fingerprint(HashAlg::Sha256).to_string().as_bytes(),
            );
            frame(&mut out, &key.to_bytes().unwrap());
        }
        keys.push(from_line);
    }
    fs::write(dir.join("peer.keys"), &out).unwrap();
    out.clear();
    let good = load(dir, "signatures.bin");
    for case in &good {
        let sig = SshSig::from_pem(&case.data).unwrap();
        frame(
            &mut out,
            &PublicKey::from(sig.public_key().clone())
                .to_bytes()
                .unwrap(),
        );
        frame(&mut out, sig.namespace().as_bytes());
        frame(&mut out, sig.hash_alg().as_str().as_bytes());
        frame(&mut out, sig.signature_bytes());
        let data = SshSig::signed_data(sig.namespace(), sig.hash_alg(), message(&pool, case));
        frame(&mut out, &data.unwrap());
        out.push(verdict(&pool, &keys, case).is_ok() as u8);
    }
    fs::write(dir.join("peer.signatures"), &out).unwrap();
    let mut text = String::new();
    for (i, case) in load(dir, "damaged.bin").iter().enumerate() {
        let answer = match verdict(&pool, &keys, case) {
            Ok(()) => "accepted",
            Err(error) => reason(&error),
        };
        writeln!(text, "{i} {} {answer}", case.what).unwrap();
    }
    fs::write(dir.join("peer.damaged"), text).unwrap();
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
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(&args[1]);
    let op = args[2].as_str();
    let window = args
        .get(3)
        .map(PathBuf::from)
        .filter(|at| at.join("perf.ctl").exists());
    let window = window.as_deref();
    let mut text = String::new();
    let mut sum = 0u64;
    let units;
    let ns;
    match op {
        "generate" => return generate(&dir),
        "check" => return check(&dir),
        "key-line" => {
            let lines = load_lines(&dir);
            units = lines.len();
            text.reserve(units * 51);
            ns = timed(window, || {
                for line in &lines {
                    let key = PublicKey::from_openssh(line).unwrap();
                    writeln!(text, "{}", key.fingerprint(HashAlg::Sha256)).unwrap();
                }
            });
        }
        "key-blob" => {
            let blobs = load_blobs(&dir);
            units = blobs.len();
            text.reserve(units * 51);
            ns = timed(window, || {
                for blob in &blobs {
                    let key = PublicKey::from_bytes(blob).unwrap();
                    writeln!(text, "{}", key.fingerprint(HashAlg::Sha256)).unwrap();
                }
            });
        }
        "sig-parse" => {
            let cases = load(&dir, "signatures.bin");
            units = cases.len();
            ns = timed(window, || {
                for case in &cases {
                    let sig = black_box(SshSig::from_pem(&case.data).unwrap());
                    let raw = sig.signature_bytes();
                    sum = (sum * 31
                        + u64::from(u16::from_le_bytes([raw[0], raw[1]]))
                        + sig.namespace().len() as u64
                        + sig.hash_alg().digest_size() as u64)
                        & 0xffff_ffff;
                }
            });
        }
        "verify-short" | "verify-long-sha256" | "verify-long-sha512" => {
            let pool = fs::read(dir.join("payload.bin")).unwrap();
            let lines = load_lines(&dir);
            let hash = match op {
                "verify-long-sha256" => Some(HashAlg::Sha256),
                "verify-long-sha512" => Some(HashAlg::Sha512),
                _ => None,
            };
            let mut jobs = Vec::new();
            for (i, case) in load(&dir, "signatures.bin").into_iter().enumerate() {
                let sig = SshSig::from_pem(&case.data).unwrap();
                let wanted = match hash {
                    Some(hash) => i >= SHORT + MIDDLE && sig.hash_alg() == hash,
                    None => i < SHORT,
                };
                if wanted {
                    let key = PublicKey::from_openssh(&lines[case.key as usize]).unwrap();
                    jobs.push((key, sig, case));
                }
            }
            units = match hash {
                Some(_) => jobs.len() * LONG_BYTES,
                None => jobs.len(),
            };
            ns = timed(window, || {
                for (key, sig, case) in &jobs {
                    sum += key
                        .verify(&case.namespace, message(&pool, case), sig)
                        .is_ok() as u64;
                }
            });
        }
        _ => panic!("unknown row"),
    }
    write!(text, "{sum}").unwrap();
    let digest = HashAlg::Sha256.digest(text.as_bytes());
    let mut hex = String::new();
    for byte in digest {
        write!(hex, "{byte:02x}").unwrap();
    }
    println!("{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{hex}\",\"kernel_ns\":{ns}}}");
}
