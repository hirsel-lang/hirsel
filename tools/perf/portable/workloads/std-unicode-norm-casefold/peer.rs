use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::time::Instant;
use unicode_normalization::UnicodeNormalization;

type Folds = Vec<Option<Box<str>>>;

fn scalars(field: &str) -> String {
    field
        .split_ascii_whitespace()
        .map(|code| char::from_u32(u32::from_str_radix(code, 16).unwrap()).unwrap())
        .collect()
}

fn mappings() -> Folds {
    let mut table = vec![None; 0x110000];
    for line in fs::read_to_string("CaseFolding.txt").unwrap().lines() {
        let fields: Vec<_> = line
            .split('#')
            .next()
            .unwrap()
            .split(';')
            .map(str::trim)
            .collect();
        if matches!(fields.get(1), Some(&"C") | Some(&"F")) {
            let code = usize::from_str_radix(fields[0], 16).unwrap();
            table[code] = Some(scalars(fields[2]).into_boxed_str());
        }
    }
    table
}

fn transform(out: &mut String, s: &str, op: &str, table: &Folds) {
    out.clear();
    match op {
        "nfc" => out.extend(s.nfc()),
        "nfd" => out.extend(s.nfd()),
        "nfkc" => out.extend(s.nfkc()),
        "nfkd" => out.extend(s.nfkd()),
        "casefold" => {
            for c in s.chars() {
                match &table[c as usize] {
                    Some(fold) => out.push_str(fold),
                    None => out.push(c),
                }
            }
        }
        _ => panic!("unknown operation"),
    }
}

fn validation(input: &[u8]) -> u64 {
    match std::str::from_utf8(input) {
        Ok(_) => 0,
        Err(e) => (((e.valid_up_to() + 1) << 8) | e.error_len().unwrap_or(0)) as u64,
    }
}

fn text() -> Vec<String> {
    let raw = fs::read("text.bin").unwrap();
    assert_eq!(raw.len(), 12 * 1024 * 1024);
    raw.chunks_exact(4096)
        .map(|row| std::str::from_utf8(row).unwrap().to_owned())
        .collect()
}

fn malformed() -> Vec<u8> {
    let raw = fs::read("bad.bin").unwrap();
    assert_eq!(raw.len(), 32768 * 64);
    raw
}

fn oracle() {
    let mut vectors = Vec::new();
    for line in fs::read_to_string("NormalizationTest.txt").unwrap().lines() {
        let data = line.split('#').next().unwrap().trim();
        if data.is_empty() || data.starts_with('@') {
            continue;
        }
        let cols: Vec<_> = data.split(';').take(5).map(scalars).collect();
        assert_eq!(cols.len(), 5);
        for col in &cols {
            assert!(!col.contains(['\n', '\r']));
        }
        vectors.extend(cols);
    }
    assert_eq!(vectors.len(), 20171 * 5);
    fs::write("vectors.txt", vectors.join("\n") + "\n").unwrap();
    let rows = text();
    let table = mappings();
    let mut out = String::with_capacity(16384);
    for op in ["nfc", "nfd", "nfkc", "nfkd", "casefold"] {
        let mut file = BufWriter::new(File::create(format!("{}.peer", op)).unwrap());
        for (i, input) in vectors.iter().chain(&rows).enumerate() {
            transform(&mut out, input, op, &table);
            if i < vectors.len() && op != "casefold" {
                let col = match op {
                    "nfc" if i % 5 < 3 => 1,
                    "nfd" if i % 5 < 3 => 2,
                    "nfc" | "nfkc" => 3,
                    _ => 4,
                };
                assert_eq!(out, vectors[i / 5 * 5 + col], "{} vector {}", op, i / 5);
            }
            writeln!(file, "{}", out).unwrap();
        }
        file.flush().unwrap();
    }
    let mut file = BufWriter::new(File::create("bad.peer").unwrap());
    for input in malformed().chunks_exact(64) {
        let code = validation(input);
        assert_ne!(code, 0);
        writeln!(file, "{}\n{}", code, String::from_utf8_lossy(input)).unwrap();
    }
    file.flush().unwrap();
}

fn perf_ctl(dir: Option<&String>, command: &[u8]) {
    if let Some(dir) = dir {
        let path = Path::new(dir).join("perf.ctl");
        if path.exists() {
            OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .write_all(command)
                .unwrap();
            let mut ack = [0; 5];
            File::open(Path::new(dir).join("perf.ack"))
                .unwrap()
                .read_exact(&mut ack)
                .unwrap();
            assert_eq!(&ack, b"ack\n\0");
        }
    }
}

fn observe(s: &str) -> u64 {
    let bytes = s.as_bytes();
    ((s.len() as u64) << 16) | ((bytes[0] as u64) << 8) | bytes[s.len() - 1] as u64
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let op = args[1].as_str();
    if op == "oracle" {
        return oracle();
    }
    // The sample runs below the setup folder containing the corpus and Unicode tables.
    std::env::set_current_dir(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    let passes: usize = args[2].parse().unwrap();
    assert!((1..=64).contains(&passes));
    let (rows, bad) = match op {
        "validate" | "lossy" => (Vec::new(), malformed()),
        _ => (text(), Vec::new()),
    };
    let table = if op == "casefold" {
        mappings()
    } else {
        Vec::new()
    };
    let units = (rows.len() * 4096 + bad.len()) * passes;
    let mut buffer = String::with_capacity(16384);
    let mut guard = 0u64;
    perf_ctl(args.get(3), b"enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        match op {
            "validate" => {
                for input in bad.chunks_exact(64) {
                    guard += validation(input);
                }
            }
            "lossy" => {
                for input in bad.chunks_exact(64) {
                    guard += observe(&String::from_utf8_lossy(input));
                }
            }
            _ => {
                for input in &rows {
                    transform(&mut buffer, input, op, &table);
                    guard += observe(&buffer);
                }
            }
        }
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(args.get(3), b"disable\n");
    println!(
        "{{\"op\":\"{}\",\"passes\":{},\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
        op, passes, units, guard, ns
    );
}
