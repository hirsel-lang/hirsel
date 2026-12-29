use imbl::OrdMap;
use std::fs::{read, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const KEYS: usize = 8192;
const STEP: usize = 1024;
const KEEP: usize = 8;
const EDITS: usize = 500_000;
const POINTS: usize = 65_536;
const RANGES: usize = 4096;

fn words(root: &Path, name: &str, n: usize) -> Vec<u64> {
    let buf = read(root.join(format!("{name}.bin"))).unwrap();
    assert_eq!(buf.len(), n * 8);
    buf.chunks_exact(8)
        .map(|w| u64::from_le_bytes(w.try_into().unwrap()))
        .collect()
}

fn mix(seed: u64, tag: u64) -> u64 {
    let mut z = (seed ^ tag).wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

trait Payload: Clone + Ord {
    fn emit(&self, out: &mut Vec<u8>);
    fn word(&self) -> u64;
}

impl Payload for u64 {
    fn emit(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
    fn word(&self) -> u64 {
        *self
    }
}

impl Payload for Vec<u8> {
    fn emit(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self);
    }
    fn word(&self) -> u64 {
        u64::from_le_bytes(self[..8].try_into().unwrap())
    }
}

fn digest(buf: &[u8]) -> u64 {
    buf.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

fn state<T: Payload>(map: &OrdMap<T, T>) -> u64 {
    let mut buf = Vec::new();
    (map.len() as u64).emit(&mut buf);
    for (k, v) in map {
        k.emit(&mut buf);
        v.emit(&mut buf);
    }
    digest(&buf)
}

fn outcome<T: Payload>(log: &mut Vec<u8>, value: Option<&T>) {
    log.push(value.is_some() as u8);
    if let Some(v) = value {
        v.emit(log);
    }
}

fn scan<T: Payload>(map: &OrdMap<T, T>, keys: &[T], q: u64, rows: &mut Vec<(T, T)>) {
    let lo = q as usize % KEYS;
    let hi = lo + 1 + ((q >> 16) % 64) as usize;
    for (k, v) in map.range(keys[lo].clone()..keys[hi].clone()) {
        rows.push((k.clone(), v.clone()));
    }
}

fn log_scan<T: Payload>(pairs: &[(T, T)], log: &mut Vec<u8>) {
    let mut buf = Vec::new();
    for (k, v) in pairs {
        k.emit(&mut buf);
        v.emit(&mut buf);
    }
    (pairs.len() as u64).emit(log);
    digest(&buf).emit(log);
}

fn control(args: &[String], command: &[u8]) {
    if args.len() == 5 {
        return;
    }
    assert_eq!(args.len(), 7);
    OpenOptions::new()
        .write(true)
        .open(&args[5])
        .unwrap()
        .write_all(command)
        .unwrap();
    let mut ack = [0; 5];
    File::open(&args[6]).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(ack, *b"ack\n\0");
}

fn run<T: Payload>(args: &[String], keys: Vec<T>, values: Vec<T>) {
    let root = Path::new(&args[4]);
    let edits = words(root, "edits", EDITS);
    let points = words(root, "points", POINTS);
    let ranges = words(root, "ranges", RANGES);
    let check = args[1] == "check";
    let mode = args[3].as_str();
    let fork = mode == "snapshot-cow";
    let edit = mode == "unique-owner" || fork;
    assert!((check && edit) || args[1] == "run");
    let mut log = Vec::new();
    let mut ns = 0;
    let mut ops = EDITS;
    if edit && !check {
        control(args, b"enable\n");
    }
    let before = Instant::now();
    let mut map = OrdMap::new();
    let mut past: Vec<OrdMap<T, T>> = Vec::with_capacity(KEEP);
    let mut saved = Vec::with_capacity(KEEP);
    for (epoch, chunk) in edits.chunks(STEP).enumerate() {
        for &op in chunk {
            let key = &keys[op as usize % KEYS];
            let old = if op >> 62 == 0 {
                map.remove(key)
            } else {
                map.insert(key.clone(), values[(op >> 16) as usize % 65536].clone())
            };
            if check {
                outcome(&mut log, old.as_ref());
            }
        }
        let start = epoch * STEP;
        let end = start + chunk.len();
        let slot = epoch % KEEP;
        if check {
            let current = state(&map);
            (map.len() as u64).emit(&mut log);
            current.emit(&mut log);
            for (i, snapshot) in past.iter().enumerate() {
                let got = state(snapshot);
                assert_eq!(got, saved[i], "snapshot {i} changed at {end}");
                (snapshot.len() as u64).emit(&mut log);
                got.emit(&mut log);
            }
            if fork && chunk.len() == STEP {
                if slot == saved.len() {
                    saved.push(current);
                } else {
                    saved[slot] = current;
                }
            }
            for &q in &points[start * POINTS / EDITS..end * POINTS / EDITS] {
                outcome(&mut log, map.get(&keys[q as usize % KEYS]));
            }
            for &q in &ranges[start * RANGES / EDITS..end * RANGES / EDITS] {
                let mut pairs = Vec::new();
                scan(&map, &keys, q, &mut pairs);
                log_scan(&pairs, &mut log);
            }
        }
        if fork && chunk.len() == STEP {
            if slot == past.len() {
                past.push(map.clone());
            } else {
                past[slot] = map.clone();
            }
        }
    }
    if edit && !check {
        ns = before.elapsed().as_nanos();
        control(args, b"disable\n");
        state(&map).emit(&mut log);
        for snapshot in &past {
            state(snapshot).emit(&mut log);
        }
    }
    if check {
        for &q in &points {
            outcome(&mut log, map.get(&keys[q as usize % KEYS]));
        }
        for &q in &ranges {
            let mut rows = Vec::new();
            scan(&map, &keys, q, &mut rows);
            log_scan(&rows, &mut log);
        }
        std::io::stdout().lock().write_all(&log).unwrap();
        return;
    }
    if mode == "point-lookup" {
        ops = POINTS;
        let mut sum = 0u64;
        let mut hits = 0u64;
        control(args, b"enable\n");
        let start = Instant::now();
        for &q in &points {
            if let Some(v) = map.get(&keys[q as usize % KEYS]) {
                hits += 1;
                sum = sum.wrapping_add(v.word());
            }
        }
        ns = start.elapsed().as_nanos();
        control(args, b"disable\n");
        hits.emit(&mut log);
        sum.emit(&mut log);
    } else if mode == "range-scan" {
        ops = RANGES;
        let mut rows = Vec::with_capacity(RANGES * 64);
        let mut ends = Vec::with_capacity(RANGES);
        control(args, b"enable\n");
        let start = Instant::now();
        for &q in &ranges {
            scan(&map, &keys, q, &mut rows);
            ends.push(rows.len() as u64);
        }
        ns = start.elapsed().as_nanos();
        control(args, b"disable\n");
        for end in ends {
            end.emit(&mut log);
        }
        log_scan(&rows, &mut log);
    } else {
        assert!(edit, "unknown mode");
    }
    println!(
        "{{\"ops\":{ops},\"len\":{},\"digest\":\"{}\",\"kernel_ns\":{ns}}}",
        map.len(),
        digest(&log)
    );
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let keys = 0..(KEYS + 64) as u64;
    let pool = words(Path::new(&args[4]), "pool", 65536);
    match args[2].as_str() {
        "u64" => run(&args, keys.collect(), pool),
        "bytes" => {
            let keys = keys
                .map(|w| {
                    let mut b = Vec::with_capacity(24);
                    b.extend_from_slice(&w.to_be_bytes());
                    mix(w, 0).emit(&mut b);
                    mix(w, 1).emit(&mut b);
                    b
                })
                .collect();
            let values = pool
                .iter()
                .map(|&w| {
                    let mut b = Vec::with_capacity(64);
                    w.emit(&mut b);
                    for i in 1..8 {
                        mix(w, i).emit(&mut b);
                    }
                    b
                })
                .collect();
            run(&args, keys, values);
        }
        _ => panic!("unknown shape"),
    }
}
