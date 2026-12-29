use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

fn compile(patterns: &[&str]) -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        builder.add(GlobBuilder::new(pattern).build().unwrap());
    }
    builder.build().unwrap()
}

fn oracle(patterns: &[&str], paths: &[&str], invalid: &str) {
    for bad in invalid.lines() {
        assert!(GlobBuilder::new(bad).build().is_err(), "accepted {bad}");
        println!("reject {bad}");
    }
    assert_eq!(
        paths.iter().collect::<std::collections::HashSet<_>>().len(),
        paths.len()
    );
    let set = compile(patterns);
    let singles: Vec<_> = patterns
        .iter()
        .map(|p| GlobBuilder::new(p).build().unwrap().compile_matcher())
        .collect();
    let mut hits = Vec::with_capacity(patterns.len());
    let mut seen = vec![false; patterns.len()];
    for path in paths {
        let any = set.is_match(path);
        set.matches_into(path, &mut hits);
        assert_eq!(any, !hits.is_empty(), "{path}");
        let expected = singles
            .iter()
            .enumerate()
            .filter_map(|(i, m)| m.is_match(path).then_some(i));
        assert!(hits.iter().copied().eq(expected), "{path}: {hits:?}");
        print!("{}", u8::from(any));
        for &i in &hits {
            seen[i] = true;
            print!(" {i}");
        }
        println!();
    }
    assert!(seen.iter().all(|&b| b), "unexercised pattern");
}

fn count(dir: Option<&Path>, cmd: &[u8]) {
    let Some(dir) = dir else { return };
    OpenOptions::new()
        .write(true)
        .open(dir.join("perf.ctl"))
        .unwrap()
        .write_all(cmd)
        .unwrap();
    let mut got = [0; 5];
    File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut got)
        .unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let op = &args[1];
    let input = Path::new(&args[2]);
    let raw = fs::read_to_string(input.join("patterns")).unwrap();
    let patterns: Vec<_> = raw.lines().collect();
    let raw = fs::read_to_string(input.join("paths")).unwrap();
    let paths: Vec<_> = raw.lines().collect();
    assert_eq!((patterns.len(), paths.len()), (256, 16392));
    if op == "oracle" {
        return oracle(
            &patterns,
            &paths,
            &fs::read_to_string(input.join("invalid")).unwrap(),
        );
    }
    let iters: usize = args[3].parse().unwrap();
    assert!(iters > 0 && matches!(op.as_str(), "compile" | "matches-into" | "is-match"));
    let dir = args
        .get(4)
        .map(Path::new)
        .filter(|d| d.join("perf.ctl").exists());
    let build = op == "compile";
    let all = op == "matches-into";
    let set = compile(&patterns);
    let mut hits = Vec::with_capacity(patterns.len());
    let units = iters * if build { patterns.len() } else { paths.len() };
    let mut checksum = 0;
    count(dir, b"enable\n");
    let start = Instant::now();
    for _ in 0..iters {
        if build {
            checksum += compile(&patterns).len();
        } else if all {
            for path in &paths {
                set.matches_into(path, &mut hits);
                checksum += hits.len();
            }
        } else {
            for path in &paths {
                checksum += usize::from(set.is_match(path));
            }
        }
    }
    let kernel_ns = start.elapsed().as_nanos();
    count(dir, b"disable\n");
    println!(
        r#"{{"op":"{op}","iters":{iters},"units":{units},"checksum":{checksum},"kernel_ns":{kernel_ns}}}"#
    );
}
