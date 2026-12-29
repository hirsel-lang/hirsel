mod corpus;

use httparse::{Header, Request, Response, Status, EMPTY_HEADER};
use std::convert::TryInto;
use std::fs::{self, File};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

fn word(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&(n as u32).to_le_bytes());
}

fn span(out: &mut Vec<u8>, data: &[u8], s: &[u8]) {
    let at = s.as_ptr() as usize - data.as_ptr() as usize;
    assert!(at + s.len() <= data.len());
    word(out, at);
    word(out, at + s.len());
}

fn dump(
    out: &mut Vec<u8>,
    data: &[u8],
    n: usize,
    minor: u8,
    code: u16,
    first: &str,
    second: &str,
    fields: &[Header],
) {
    word(out, n);
    word(out, minor as usize);
    word(out, code as usize);
    span(out, data, first.as_bytes());
    if code == 0 {
        span(out, data, second.as_bytes());
    }
    word(out, fields.len());
    for f in fields {
        span(out, data, f.name.as_bytes());
        span(out, data, f.value);
    }
}

fn one<'a>(
    data: &'a [u8],
    response: bool,
    width: usize,
    fields: &mut [Header<'a>],
    mut out: Option<&mut Vec<u8>>,
) -> (usize, usize) {
    let mut end = if width == 0 {
        data.len()
    } else {
        width.min(data.len())
    };
    loop {
        let prefix = &data[..end];
        let result = if response {
            let mut r = Response::new(fields);
            let result = r.parse(prefix);
            black_box(&r);
            if let Ok(Status::Complete(n)) = result {
                if let Some(buf) = out.as_deref_mut() {
                    dump(
                        buf,
                        data,
                        n,
                        r.version.unwrap(),
                        r.code.unwrap(),
                        r.reason.unwrap(),
                        "",
                        r.headers,
                    );
                }
                return (n, r.headers.len());
            }
            result
        } else {
            let mut r = Request::new(fields);
            let result = r.parse(prefix);
            black_box(&r);
            if let Ok(Status::Complete(n)) = result {
                if let Some(buf) = out.as_deref_mut() {
                    dump(
                        buf,
                        data,
                        n,
                        r.version.unwrap(),
                        0,
                        r.method.unwrap(),
                        r.path.unwrap(),
                        r.headers,
                    );
                }
                return (n, r.headers.len());
            }
            result
        };
        if let Err(e) = result {
            let tag = if e == httparse::Error::TooManyHeaders {
                2
            } else {
                1
            };
            if let Some(buf) = out {
                word(buf, 0);
                word(buf, tag);
            }
            return (0, tag);
        }
        assert!(end < data.len(), "unexpected Partial");
        end = (end + width).min(data.len());
    }
}

fn toggle(args: &[String], command: &[u8]) {
    if args.len() == 8 && Path::new(&args[6]).exists() {
        File::options()
            .write(true)
            .open(&args[6])
            .unwrap()
            .write_all(command)
            .unwrap();
        let mut ack = [0; 5];
        File::open(&args[7]).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "generate" {
        return corpus::generate();
    }
    let folder = Path::new(&a[1]);
    let row = &a[2];
    let rounds: u64 = a[3].parse().unwrap();
    let width: usize = a[4].parse().unwrap();
    let raw = fs::read(folder.join(format!("{}.bin", row))).unwrap();
    let mut rest = &raw[..];
    let mut records = vec![];
    while !rest.is_empty() {
        let n = u32::from_le_bytes(rest[1..5].try_into().unwrap()) as usize;
        records.push((rest[0] != 0, &rest[5..5 + n]));
        rest = &rest[5 + n..];
    }
    let mut fields = [EMPTY_HEADER; 64];
    let reject = row == "malformed";
    let mut answer = if rounds == 0 { Some(vec![]) } else { None };
    let mut guard = 0u64;
    let mut units = 0u64;
    let bytes = (raw.len() - records.len() * 5) as u64 * rounds.max(1);
    toggle(&a, b"enable\n");
    let start = Instant::now();
    for _ in 0..rounds.max(1) {
        for &(response, mut input) in &records {
            while !input.is_empty() {
                let (n, count) = one(input, response, width, &mut fields, answer.as_mut());
                assert_eq!(n == 0, reject);
                assert!(width == 0 || n == input.len());
                guard = guard
                    .wrapping_mul(31)
                    .wrapping_add((n * 256 + count) as u64);
                units += 1;
                if n == 0 {
                    break;
                }
                input = &input[n..];
            }
        }
    }
    let ns = start.elapsed().as_nanos();
    toggle(&a, b"disable\n");
    if let Some(out) = answer {
        fs::write(folder.join("peer.spans"), out).unwrap();
    }
    println!(
        r#"{{"units":{},"bytes":{},"guard":"{:016x}","kernel_ns":{}}}"#,
        units, bytes, guard, ns
    );
}
