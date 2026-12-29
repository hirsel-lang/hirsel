mod corpus;

use matchit::Router;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];
type Table = [Router<u16>; 6];

fn slot(method: &str) -> Option<usize> {
    match method {
        "GET" => Some(0),
        "POST" => Some(1),
        "PUT" => Some(2),
        "PATCH" => Some(3),
        "DELETE" => Some(4),
        "HEAD" => Some(5),
        _ => None,
    }
}

fn build(routes: &[(&str, String)]) -> Table {
    let mut table = Table::default();
    for (i, (method, path)) in routes.iter().enumerate() {
        table[slot(method).unwrap()]
            .insert(path.as_str(), i as u16)
            .unwrap();
    }
    table
}

fn valid_method(method: &str) -> bool {
    !method.is_empty()
        && method
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
}

fn nibble(x: u8) -> Option<u8> {
    match x {
        b'0'..=b'9' => Some(x - b'0'),
        b'A'..=b'F' => Some(x - b'A' + 10),
        b'a'..=b'f' => Some(x - b'a' + 10),
        _ => None,
    }
}

// The corpus has no NUL. Keep a decoded slash distinct from a separator.
fn normalize<'a>(raw: &'a str, scratch: &'a mut Vec<u8>) -> Option<&'a str> {
    let b = raw.as_bytes();
    if b.first() != Some(&b'/') {
        return None;
    }
    let mut start = 1;
    for (i, &c) in b.iter().enumerate().skip(1) {
        if c == b'/' {
            if i == start || matches!(&b[start..i], b"." | b"..") {
                return None;
            }
            start = i + 1;
        } else if c == b'%' {
            scratch.clear();
            scratch.extend_from_slice(&b[..i]);
            let mut j = i;
            while j < b.len() {
                let mut ch = b[j];
                if ch == b'%' {
                    ch = (nibble(*b.get(j + 1)?)? << 4) | nibble(*b.get(j + 2)?)?;
                    if ch == b'/' {
                        ch = 0;
                    }
                    j += 2;
                } else if ch == b'/' {
                    if start == scratch.len() || matches!(&scratch[start..], b"." | b"..") {
                        return None;
                    }
                    start = scratch.len() + 1;
                }
                scratch.push(ch);
                j += 1;
            }
            if matches!(&scratch[start..], b"." | b"..") {
                return None;
            }
            return std::str::from_utf8(scratch).ok();
        }
    }
    if matches!(&b[start..], b"." | b"..") {
        None
    } else {
        Some(raw)
    }
}

fn length(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&(n as u16).to_le_bytes());
}

fn capture(out: &mut Vec<u8>, s: &str, escaped: bool) {
    length(out, s.len());
    if escaped {
        out.extend(s.bytes().map(|b| if b == 0 { b'/' } else { b }));
    } else {
        out.extend_from_slice(s.as_bytes());
    }
}

fn miss(table: &Table, path: &str, out: &mut Vec<u8>) {
    let mut methods = [(0u16, 0usize); 6];
    let mut n = 0;
    for (m, t) in table.iter().enumerate() {
        if let Ok(found) = t.at(path) {
            methods[n] = (*found.value, m);
            n += 1;
        }
    }
    if n == 0 {
        length(out, 404);
        return;
    }
    length(out, 405);
    methods[..n].sort_unstable();
    let pos = out.len();
    length(out, 0);
    let mut head = false;
    for &(_, m) in &methods[..n] {
        if m == 5 && head {
            continue;
        }
        if out.len() != pos + 2 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(METHODS[m].as_bytes());
        if m == 0 && !head {
            out.extend_from_slice(b", HEAD");
        }
        head |= m == 0 || m == 5;
    }
    let size = (out.len() - pos - 2) as u16;
    out[pos..pos + 2].copy_from_slice(&size.to_le_bytes());
}

fn dispatch(
    table: &Table,
    method: &str,
    raw: &str,
    mode: &str,
    scratch: &mut Vec<u8>,
    out: &mut Vec<u8>,
) {
    let key_only = mode == "match";
    let m = slot(method);
    let path = if key_only || mode == "raw" {
        raw
    } else {
        if m.is_none() && !valid_method(method) {
            length(out, 400);
            return;
        }
        let Some(path) = normalize(raw, scratch) else {
            length(out, 400);
            return;
        };
        path
    };
    let found = m.and_then(|m| {
        table[m]
            .at(path)
            .ok()
            .or_else(|| if m == 5 { table[0].at(path).ok() } else { None })
    });
    if let Some(found) = found {
        length(out, *found.value as usize);
        if key_only {
            return;
        }
        let escaped = path.as_ptr() != raw.as_ptr();
        for (name, value) in found.params.iter() {
            if name == "rest" {
                for part in value.split('/') {
                    capture(out, part, escaped);
                }
                length(out, 65535);
            } else {
                capture(out, value, escaped);
            }
        }
    } else if key_only {
        length(out, 404);
    } else {
        miss(table, path, out);
    }
}
fn toggle(args: &[String], command: &[u8]) {
    if args.len() == 7 && Path::new(&args[5]).exists() {
        File::options()
            .write(true)
            .open(&args[5])
            .unwrap()
            .write_all(command)
            .unwrap();
        let mut ack = [0; 5];
        File::open(&args[6]).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn pairs(s: &str) -> Vec<(&str, &str)> {
    s.lines()
        .map(|line| line.split_once('\t').unwrap())
        .collect()
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "generate" {
        return corpus::generate();
    }
    let folder = Path::new(&a[1]);
    let row = a[2].as_str();
    let rounds: usize = a[3].parse().unwrap();
    let building = matches!(row, "build" | "publish");
    let stream = if building {
        "probes"
    } else if matches!(row, "match" | "raw") {
        "mix"
    } else {
        row
    };
    let text = fs::read_to_string(folder.join("routes.tsv")).unwrap();
    let routes: Vec<_> = pairs(&text)
        .into_iter()
        .take(if row == "small" { 8 } else { 384 })
        .map(|(m, p)| (m, p.replace("{rest...}", "{*rest}")))
        .collect();
    let raw = fs::read_to_string(folder.join(format!("{stream}.tsv"))).unwrap();
    let queries = pairs(&raw);
    let table = build(&routes);
    let n = rounds.max(1);
    let mut tables = Vec::with_capacity(n);
    let mut out = Vec::with_capacity(queries.len() * n * 32);
    let mut scratch = Vec::with_capacity(128);
    let units = n * if building {
        routes.len()
    } else {
        queries.len()
    };
    toggle(&a, b"enable\n");
    let start = Instant::now();
    for _ in 0..n {
        if building {
            tables.push(build(&routes));
        } else {
            for &(m, p) in &queries {
                dispatch(&table, m, p, row, &mut scratch, &mut out);
            }
        }
    }
    let kernel_ns = start.elapsed().as_nanos();
    toggle(&a, b"disable\n");
    for built in &tables {
        for &(m, p) in &queries {
            dispatch(built, m, p, "match", &mut scratch, &mut out);
        }
    }
    if rounds == 0 {
        fs::write("peer.out", &out).unwrap();
    }
    let guard = out
        .iter()
        .fold(0u64, |acc, &x| acc.wrapping_mul(31).wrapping_add(x as u64));
    println!(
        r#"{{"units":{units},"bytes":{},"guard":"{guard:016x}","kernel_ns":{kernel_ns}}}"#,
        out.len()
    );
}
