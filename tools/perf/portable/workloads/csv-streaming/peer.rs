use csv_core::{ReadRecordResult, Reader, Terminator, WriteResult, Writer, WriterBuilder};
use std::fs::{self, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const PROFILE_BYTES: usize = 4194304;
const CHUNK: usize = 4096;
const PROFILES: [&str; 4] = ["telemetry", "quoted", "wide", "stream"];

struct Columns {
    text: Vec<u8>,
    ends: Vec<usize>,
    counts: Vec<usize>,
    text_len: usize,
    fields: usize,
    records: usize,
}

fn columns() -> Columns {
    Columns {
        text: vec![0; PROFILE_BYTES + 8192],
        ends: vec![0; PROFILE_BYTES / 2],
        counts: vec![0; PROFILE_BYTES / 8],
        text_len: 0,
        fields: 0,
        records: 0,
    }
}

#[inline(never)]
fn read(text: &[u8], step: usize, into: &mut Columns) {
    let mut reader = Reader::new();
    let (mut out, mut fields, mut first, mut records) = (0, 0, 0, 0);
    let mut feed = |mut input: &[u8]| loop {
        let (result, nin, nout, nend) =
            reader.read_record(input, &mut into.text[out..], &mut into.ends[fields..]);
        input = &input[nin..];
        out += nout;
        fields += nend;
        match result {
            ReadRecordResult::Record => {
                into.counts[records] = fields - first;
                records += 1;
                first = fields;
            }
            ReadRecordResult::InputEmpty | ReadRecordResult::End => break,
            ReadRecordResult::OutputFull | ReadRecordResult::OutputEndsFull => {
                panic!("output too small")
            }
        }
    };
    for chunk in text.chunks(step) {
        feed(chunk);
    }
    feed(&[]);
    into.text_len = out;
    into.fields = fields;
    into.records = records;
}

fn put(result: (WriteResult, usize), at: &mut usize) {
    assert!(matches!(result.0, WriteResult::InputEmpty));
    *at += result.1;
}

fn writer(crlf: bool) -> Writer {
    let end = if crlf { Terminator::CRLF } else { Terminator::Any(b'\n') };
    WriterBuilder::new().terminator(end).build()
}

#[inline(never)]
fn write(c: &Columns, crlf: bool, out: &mut [u8]) -> usize {
    let mut w = writer(crlf);
    let (mut at, mut base, mut field) = (0, 0, 0);
    for &count in &c.counts[..c.records] {
        let mut start = 0;
        for i in 0..count {
            if i > 0 {
                put(w.delimiter(&mut out[at..]), &mut at);
            }
            let end = c.ends[field + i];
            let (result, _, nout) = w.field(&c.text[base + start..base + end], &mut out[at..]);
            put((result, nout), &mut at);
            start = end;
        }
        put(w.terminator(&mut out[at..]), &mut at);
        field += count;
        base += start;
    }
    at
}

fn words(values: &[usize]) -> Vec<u8> {
    values.iter().flat_map(|&x| (x as u64).to_le_bytes()).collect()
}

fn fold(seed: u64, data: &[u8]) -> u64 {
    data.iter().fold(seed, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn perf_ctl(dir: Option<&String>, command: &str) {
    let Some(dir) = dir.filter(|d| Path::new(&format!("{d}/perf.ctl")).exists()) else {
        return;
    };
    let mut ctl = OpenOptions::new().write(true).open(format!("{dir}/perf.ctl")).unwrap();
    ctl.write_all(command.as_bytes()).unwrap();
    let mut ack = fs::File::open(format!("{dir}/perf.ack")).unwrap();
    let mut got = [0; 5];
    ack.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = &args[2];
    let load = |i: usize| {
        let text = fs::read(format!("{root}/{}.csv", PROFILES[i])).unwrap();
        assert_eq!(text.len(), PROFILE_BYTES);
        let mut c = columns();
        read(&text, step(i), &mut c);
        (text, c)
    };
    if args[1] == "dump" {
        for (i, name) in PROFILES.iter().enumerate() {
            let (_, c) = load(i);
            let mut out = vec![0; PROFILE_BYTES + 64];
            let size = write(&c, i % 2 == 1, &mut out);
            let save = |kind: &str, data: &[u8]| {
                fs::write(format!("{root}/{name}.peer.{kind}"), data).unwrap()
            };
            save("text", &c.text[..c.text_len]);
            save("ends", &words(&c.ends[..c.fields]));
            save("counts", &words(&c.counts[..c.records]));
            save("csv", &out[..size]);
        }
        return;
    }
    let i = PROFILES.iter().position(|name| *name == args[3]).unwrap();
    let rounds: usize = args[4].parse().unwrap();
    let dir = args.get(5);
    let (text, mut c) = load(i);
    let seed = 0xcbf29ce484222325;
    let (size, digest, ns);
    if args[1] == "read" {
        perf_ctl(dir, "enable\n");
        let start = Instant::now();
        for _ in 0..rounds {
            read(black_box(&text), step(i), black_box(&mut c));
        }
        ns = start.elapsed().as_nanos();
        perf_ctl(dir, "disable\n");
        size = c.text_len;
        let h = fold(fold(seed, &c.text[..size]), &words(&c.ends[..c.fields]));
        digest = fold(h, &words(&c.counts[..c.records]));
    } else {
        assert_eq!(args[1], "write");
        let mut out = vec![0; PROFILE_BYTES + 64];
        let mut len = write(&c, i % 2 == 1, &mut out);
        perf_ctl(dir, "enable\n");
        let start = Instant::now();
        for _ in 0..rounds {
            len = write(black_box(&c), i % 2 == 1, black_box(&mut out));
        }
        ns = start.elapsed().as_nanos();
        perf_ctl(dir, "disable\n");
        size = len;
        digest = fold(seed, &out[..size]);
    }
    println!(
        "{{\"rounds\":{rounds},\"bytes\":{},\"out_bytes\":{size},\"fields\":{},\"records\":{},\"digest\":\"{digest:016x}\",\"kernel_ns\":{ns}}}",
        rounds * PROFILE_BYTES,
        c.fields,
        c.records
    );
}

fn step(profile: usize) -> usize {
    if profile == 3 {
        CHUNK
    } else {
        PROFILE_BYTES
    }
}
