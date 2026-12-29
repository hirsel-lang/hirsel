mod corpus;

use mail_parser::{
    decoders::quoted_printable::quoted_printable_decode, parsers::MessageStream, Header,
    HeaderName, Message, MessageParser, PartType,
};
use std::{
    borrow::Cow,
    fs::{self, File},
    hint::black_box,
    io::{Read, Write},
    path::Path,
    time::Instant,
};

type Flat<'a> = Vec<(Vec<Header<'a>>, Cow<'a, [u8]>)>;
enum Answer<'a> {
    Parts(Flat<'a>),
    Tree(Message<'a>),
    Text(Vec<u8>),
    Word(String),
}

fn records(mut buf: &[u8]) -> Vec<&[u8]> {
    let mut res = vec![];
    while !buf.is_empty() {
        let len = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        assert!(len > 0);
        res.push(&buf[4..4 + len]);
        buf = &buf[4 + len..];
    }
    res
}

fn split<'a>(input: &'a [u8], parser: &MessageParser) -> Flat<'a> {
    let mut stream = MessageStream::new(input);
    let mut root = vec![];
    assert!(stream.parse_headers(parser, &mut root));
    let ct = root[0].value.as_content_type().unwrap();
    let boundary = ct.attribute("boundary").unwrap().as_bytes();
    assert!(stream.seek_next_part(boundary));
    let mut parts = vec![];
    while !stream.is_multipart_end() {
        let mut fields = vec![];
        assert!(stream.parse_headers(parser, &mut fields));
        let (end, body) = stream.mime_part(boundary);
        assert_ne!(end, usize::MAX);
        parts.push((fields, body));
    }
    parts
}

fn read<'a>(mode: &str, data: &'a [u8], parser: &MessageParser) -> Answer<'a> {
    match mode {
        "tree" | "drop" | "whole" => Answer::Tree(parser.parse(data).unwrap()),
        "qp" => Answer::Text(quoted_printable_decode(data).unwrap()),
        "words" => {
            assert_eq!(data[0], b'=');
            let mut s = MessageStream::new(&data[1..]);
            let word = s.decode_rfc2047().unwrap();
            assert_eq!(s.offset(), data.len() - 1);
            Answer::Word(word)
        }
        "form" | "binary" | "lines" => Answer::Parts(split(data, parser)),
        _ => panic!("unsupported peer mode"),
    }
}

fn number(out: &mut Vec<u8>, n: usize) {
    out.extend((n as u32).to_le_bytes());
}
fn put(out: &mut Vec<u8>, b: &[u8]) {
    number(out, b.len());
    out.extend(b);
}
fn fields(out: &mut Vec<u8>, input: &[u8], headers: &[Header<'_>]) {
    number(out, headers.len());
    for h in headers {
        put(out, h.name().as_bytes());
        if h.name == HeaderName::Subject {
            put(out, h.value.as_text().unwrap().as_bytes());
        } else {
            let raw = &input[h.offset_start as usize..h.offset_end as usize];
            let value = std::str::from_utf8(raw)
                .unwrap()
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ");
            put(out, value.as_bytes());
        }
        if h.name == HeaderName::ContentDisposition {
            let d = h.value.as_content_type().unwrap();
            put(out, d.c_type.as_bytes());
            let attrs = d.attributes().unwrap_or_default();
            number(out, attrs.len());
            for a in attrs {
                put(out, a.name.as_bytes());
                put(out, a.value.as_bytes());
            }
        }
    }
}

fn project(out: &mut Vec<u8>, data: &[u8], a: &Answer<'_>) {
    match a {
        Answer::Parts(parts) => {
            number(out, parts.len());
            for (hdr, body) in parts {
                fields(out, data, hdr);
                put(out, body);
            }
        }
        Answer::Tree(msg) => {
            number(out, msg.parts.len());
            for p in &msg.parts {
                assert!(!p.is_encoding_problem);
                fields(out, data, &p.headers);
                if let PartType::Multipart(ids) = &p.body {
                    number(out, ids.len());
                } else {
                    number(out, 0);
                    put(out, p.contents());
                }
            }
        }
        Answer::Text(t) => put(out, t),
        Answer::Word(t) => put(out, t.as_bytes()),
    }
}

fn toggle(a: &[String], cmd: &[u8]) {
    if a.len() == 7 && Path::new(&a[5]).exists() {
        File::options()
            .write(true)
            .open(&a[5])
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0; 5];
        File::open(&a[6]).unwrap().read_exact(&mut ack).unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

// Deliberately simple line oracle for the single-part near-miss fixtures.
fn near_oracle() {
    let raw = fs::read("near.bin").unwrap();
    let mut out = vec![];
    for d in records(&raw) {
        let mut lines = d.split_inclusive(|&b| b == b'\n');
        assert_eq!(
            lines.next().unwrap(),
            b"Content-Type: multipart/mixed; boundary=run42\r\n"
        );
        assert_eq!(lines.next().unwrap(), b"\r\n");
        assert!(lines.any(|l| l == b"--run42\r\n"));
        assert_eq!(
            lines.next().unwrap(),
            b"Content-Type: application/octet-stream\r\n"
        );
        assert_eq!(lines.next().unwrap(), b"X-Trace: first\r\n");
        assert_eq!(lines.next().unwrap(), b" second\r\n");
        assert_eq!(lines.next().unwrap(), b"\r\n");
        let mut body = vec![];
        loop {
            let line = lines.next().expect("missing close");
            if line == b"--run42--\r\n" {
                break;
            }
            assert_ne!(line, b"--run42\r\n");
            body.extend_from_slice(line);
        }
        number(&mut out, 1);
        number(&mut out, 2);
        for field in [
            b"Content-Type".as_slice(),
            b"application/octet-stream",
            b"X-Trace",
            b"first second",
        ] {
            put(&mut out, field);
        }
        put(&mut out, body.strip_suffix(b"\r\n").unwrap());
    }
    fs::write("near.want", out).unwrap();
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "generate" {
        return corpus::generate();
    }
    if a[1] == "near-oracle" {
        return near_oracle();
    }
    let folder = Path::new(&a[1]);
    let mode = a[2].as_str();
    let rounds: usize = a[3].parse().unwrap();
    let name = if mode == "drop" { "tree" } else { mode };
    let raw = fs::read(folder.join(format!("{name}.bin"))).unwrap();
    let mut docs = records(&raw);
    if mode == "words" {
        docs = docs.into_iter().flat_map(records).collect();
    }
    let bytes = docs.iter().map(|d| d.len()).sum::<usize>() * rounds.max(1);
    let parser = MessageParser::default();
    let mut batch = Vec::with_capacity(docs.len() * rounds.max(1));
    let fill = |batch: &mut Vec<_>| {
        for _ in 0..rounds.max(1) {
            for d in &docs {
                batch.push(read(mode, black_box(d), &parser))
            }
        }
    };
    let mut output = vec![];
    let dump = |batch: &Vec<Answer>, out: &mut Vec<u8>| {
        for (i, v) in batch.iter().enumerate() {
            project(out, docs[i % docs.len()], v);
        }
    };
    if mode == "drop" {
        fill(&mut batch);
        dump(&batch, &mut output);
    }
    toggle(&a, b"enable\n");
    let start = Instant::now();
    if mode == "drop" {
        black_box(&mut batch).clear()
    } else {
        fill(&mut batch);
    }
    let ns = start.elapsed().as_nanos();
    toggle(&a, b"disable\n");
    if mode != "drop" {
        dump(&batch, &mut output);
    }
    let digest = output
        .iter()
        .fold(0u64, |h, &b| h.wrapping_mul(31).wrapping_add(b as u64));
    if rounds == 0 {
        fs::write(folder.join("peer.out"), output).unwrap();
    }
    let rate = bytes as u128 * 1_000_000_000 / ns.max(1);
    println!(
        r#"{{"units":{},"bytes":{},"digest":"{digest:016x}","bytes_per_s":{rate},"kernel_ns":{ns}}}"#,
        docs.len() * rounds.max(1),
        bytes
    );
}
