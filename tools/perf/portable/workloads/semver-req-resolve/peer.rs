use semver::{Version, VersionReq};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

const WIDTH: usize = 256;

fn lines(root: &Path, file: &str, count: usize) -> Vec<String> {
    let rows: Vec<_> = fs::read_to_string(root.join(file))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(rows.len(), count);
    rows
}

fn parsed(raw: &[String]) -> Vec<Version> {
    raw.iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let v = Version::parse(s);
            assert_eq!(v.is_err(), i % 16 == 15, "version {i}: {s}");
            v.ok()
        })
        .collect()
}

fn candidates(versions: &[Version], i: usize) -> &[Version] {
    let start = i % (versions.len() / WIDTH) * WIDTH;
    &versions[start..start + WIDTH]
}

fn choice(text: &mut String, v: Option<&Version>) {
    match v {
        Some(v) => writeln!(text, "{v}").unwrap(),
        None => text.push_str("NONE\n"),
    }
}

fn oracle(root: &Path, raw: &[String], reqs: &[String]) {
    let mut versions = parsed(raw);
    let mut fields = String::new();
    for s in raw {
        match Version::parse(s) {
            Ok(v) => writeln!(
                fields,
                "{}\t{}\t{}\t{}\t{}",
                v.major, v.minor, v.patch, v.pre, v.build
            )
            .unwrap(),
            Err(_) => fields.push_str("ERR\n"),
        }
    }
    fs::write(root.join("fields.peer"), fields).unwrap();
    let mut matrix = String::new();
    let mut choices = String::new();
    for (i, s) in reqs.iter().enumerate() {
        let req = VersionReq::parse(s).unwrap();
        let pool = candidates(&versions, i);
        for v in pool {
            matrix.push(if req.matches(v) { '1' } else { '0' });
        }
        matrix.push('\n');
        let best = pool.iter().filter(|v| req.matches(v)).reduce(|a, b| {
            if a.cmp_precedence(b).is_lt() {
                b
            } else {
                a
            }
        });
        choice(&mut choices, best);
    }
    for s in lines(root, "invalid-reqs.txt", 16) {
        assert!(VersionReq::parse(&s).is_err(), "accepted {s}");
        matrix.push_str("ERR\n");
    }
    fs::write(root.join("matches.peer"), matrix).unwrap();
    fs::write(root.join("choices.peer"), choices).unwrap();
    versions.sort_by(Version::cmp);
    let mut sorted = String::new();
    for v in versions {
        writeln!(sorted, "{v}").unwrap();
    }
    fs::write(root.join("sorted.peer"), sorted).unwrap();
}

fn parse_pass(raw: &[String]) -> u64 {
    raw.iter().fold(0u64, |guard, s| {
        let token = match Version::parse(s) {
            Ok(v) => v.major ^ (v.minor << 8) ^ (v.patch << 16),
            Err(_) => 0xffffffff,
        };
        (guard ^ token).wrapping_mul(1_000_003)
    })
}

fn resolve(req: &VersionReq, pool: &[Version]) -> Option<Version> {
    let mut best: Option<&Version> = None;
    for v in pool {
        if best.is_none_or(|b| v.cmp_precedence(b).is_gt()) && req.matches(v) {
            best = Some(v);
        }
    }
    best.cloned()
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

fn sha256(text: &str) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let op = args[2].as_str();
    let raw = lines(root, "versions.txt", 65536);
    let reqs = lines(root, "requirements.txt", 2048);
    if op == "oracle" {
        return oracle(root, &raw, &reqs);
    }
    let passes: usize = args[3].parse().unwrap();
    assert!((1..=64).contains(&passes));
    let dir = args
        .get(4)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let mut text = String::new();
    let (ns, units) = match op {
        "parse" => {
            let mut guards = Vec::with_capacity(passes);
            let ns = measure(dir, || {
                for _ in 0..passes {
                    guards.push(parse_pass(black_box(&raw)));
                }
            });
            for g in guards {
                writeln!(text, "{g}").unwrap();
            }
            (ns, raw.len() * passes)
        }
        "sort" => {
            let mut inputs: Vec<_> = (0..passes).map(|_| parsed(&raw)).collect();
            let ns = measure(dir, || {
                for batch in &mut inputs {
                    batch.sort_by(Version::cmp);
                }
            });
            let units = inputs[0].len() * passes;
            for batch in inputs {
                for v in batch {
                    writeln!(text, "{v}").unwrap();
                }
            }
            (ns, units)
        }
        "resolve" => {
            let versions = parsed(&raw);
            let units = reqs.len() * passes;
            let mut choices = Vec::with_capacity(units);
            let ns = measure(dir, || {
                for _ in 0..passes {
                    for (i, s) in reqs.iter().enumerate() {
                        let req = VersionReq::parse(s).unwrap();
                        choices.push(resolve(&req, candidates(&versions, i)));
                    }
                }
            });
            for v in &choices {
                choice(&mut text, v.as_ref());
            }
            (ns, units)
        }
        _ => panic!("unknown row"),
    };
    let digest = sha256(&text);
    println!(
        r#"{{"op":"{op}","passes":{passes},"units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#
    );
}
