use plist::{Date, Dictionary, Uid, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::time::Instant;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = self.0;
        let x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}

fn document(i: usize, rng: &mut SplitMix64) -> Value {
    let len = match i {
        0 => 2048,
        63 => 704 * 1024,
        _ => 16384 + rng.next() as usize % 158720,
    };
    let mut blob = vec![0; len];
    for chunk in blob.chunks_mut(8) {
        chunk.copy_from_slice(&rng.next().to_le_bytes()[..chunk.len()]);
    }
    let mut root = Dictionary::new();
    root.insert("data".into(), Value::Data(blob));
    let mut nested = Value::Real(1.25);
    for level in 0..(i % 24) {
        nested = if level % 2 == 0 {
            Value::Array(vec![nested, Value::Boolean(level & 2 == 0)])
        } else {
            let mut fields = Dictionary::new();
            fields.insert("next".into(), nested);
            Value::Dictionary(fields)
        };
    }
    root.insert("nested".into(), nested);
    let mut rows = vec![];
    for _ in 0..if i == 0 { 2 } else { 16 + rng.next() % 49 } {
        let n = rng.next();
        let mut row = Dictionary::new();
        row.insert("active".into(), Value::Boolean(n & 1 == 0));
        row.insert(
            "date".into(),
            Value::Date(
                Date::from_xml_format(&format!("{}-03-21T12:34:56Z", 1980 + n % 80)).unwrap(),
            ),
        );
        row.insert(
            "ids".into(),
            Value::Array(vec![
                Value::Integer((n as u8).into()),
                Value::Integer(500u32.into()),
                Value::Integer(100_000u32.into()),
                Value::Integer((-(n as i64 & 0x7fff_ffff) - 1).into()),
                Value::Integer((n | (1 << 63)).into()),
            ]),
        );
        row.insert(
            "label".into(),
            Value::String(format!("record<&> {}", n % 4)),
        );
        row.insert("score".into(), Value::Real(((n >> 11) as f64) / 8192.0));
        row.insert(
            "title".into(),
            Value::String(format!("図書館 🦀 {}", n % 3)),
        );
        rows.push(Value::Dictionary(row));
    }
    root.insert("records".into(), Value::Array(rows));
    Value::Dictionary(root)
}

fn encode(v: &Value, xml: bool) -> Vec<u8> {
    let mut bytes = vec![];
    if xml {
        v.to_writer_xml(&mut bytes).unwrap();
    } else {
        v.to_writer_binary(&mut bytes).unwrap();
    }
    bytes
}

fn decode(bytes: &[u8]) -> Value {
    Value::from_reader(Cursor::new(bytes)).unwrap()
}

fn use_short_real(bytes: &mut [u8]) {
    let trailer = bytes.len() - 32;
    let width = bytes[trailer + 6] as usize;
    let start = u64::from_be_bytes(bytes[trailer + 24..].try_into().unwrap()) as usize;
    for at in (start..trailer).step_by(width) {
        let p = bytes[at..at + width]
            .iter()
            .fold(0usize, |n, &b| (n << 8) | b as usize);
        if bytes[p] == 0x23 && bytes[p + 1..p + 9] == 1.25f64.to_be_bytes() {
            bytes[p] = 0x22;
            bytes[p + 1..p + 5].copy_from_slice(&1.25f32.to_be_bytes());
            bytes[p + 5..p + 9].fill(0x0f);
            return;
        }
    }
    panic!("missing real");
}

fn negatives() -> Vec<Vec<u8>> {
    let mut cycle = encode(&Value::Array(vec![Value::Boolean(true)]), false);
    assert_eq!(&cycle[8..10], &[0xa1, 1]);
    cycle[9] = 0;
    let valid = encode(&Value::Integer(42.into()), false);
    let mut oob = valid.clone();
    let end = oob.len();
    oob[end - 8..].copy_from_slice(&65536u64.to_be_bytes());
    let mut deep = Value::Boolean(true);
    for _ in 0..160 {
        deep = Value::Array(vec![deep]);
    }
    vec![
        cycle,
        oob,
        valid[..end - 10].to_vec(),
        encode(&deep, false),
        encode(&deep, true),
        b"<plist version=\"1.0\"><data>!@#$</data></plist>".to_vec(),
        b"<plist version=\"1.0\"><date>2001-02-29T00:00:00Z</date></plist>".to_vec(),
    ]
}

fn oracle(generate: bool) {
    let mut rng = SplitMix64(0x504c4953);
    for i in 0..64 {
        let mut value = document(i, &mut rng);
        for xml in [true, false] {
            let suffix = if xml { "xml" } else { "bin" };
            let name = format!("{i}.{suffix}");
            if !xml {
                value.as_dictionary_mut().unwrap().insert(
                    "uid".into(),
                    Value::Uid(Uid::new(0x1234567800000000 + i as u64)),
                );
                assert!(value.to_writer_xml(Vec::new()).is_err());
            }
            let canonical = encode(&value, xml);
            if generate {
                let mut input = canonical.clone();
                if !xml {
                    fs::write(format!("rust-{name}"), &canonical).unwrap();
                    use_short_real(&mut input);
                }
                assert!(
                    (2048..=1048576).contains(&input.len()),
                    "{name} {}",
                    input.len()
                );
                fs::write(&name, input).unwrap();
            }
            let path = if generate { name } else { format!("h-{name}") };
            let input = decode(&fs::read(&path).unwrap());
            assert!(value == input, "{path} structural mismatch");
            assert!(
                encode(&input, xml) == canonical,
                "{path} canonical mismatch"
            );
            assert!(decode(&canonical) == value);
        }
    }
    for (i, neg) in negatives().into_iter().enumerate() {
        let name = format!("bad-{i}");
        if generate {
            fs::write(&name, neg).unwrap();
        }
        assert!(
            Value::from_reader(Cursor::new(fs::read(&name).unwrap())).is_err(),
            "{name} accepted"
        );
    }
}

fn toggle(args: &[String], cmd: &[u8]) {
    if args.len() == 3 || (!Path::new(&args[4]).exists() && !Path::new(&args[5]).exists()) {
        return;
    }
    assert_eq!(args[3], "--perf-fifo");
    OpenOptions::new()
        .write(true)
        .open(&args[4])
        .unwrap()
        .write_all(cmd)
        .unwrap();
    let mut ack = [0; 5];
    File::open(&args[5]).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn mix(h: u64, x: u64) -> u64 {
    (h ^ x).wrapping_mul(0x100000001b3)
}

fn payload(h: u64, data: &[u8]) -> u64 {
    data.iter()
        .fold(mix(h, data.len() as u64), |s, &b| mix(s, b.into()))
}

fn fold(h: u64, v: &Value) -> u64 {
    match v {
        Value::String(s) => payload(mix(h, 1), s.as_bytes()),
        Value::Integer(n) => match n.as_signed() {
            Some(x) => mix(mix(h, 2), x as u64),
            None => mix(mix(h, 3), n.as_unsigned().unwrap()),
        },
        Value::Real(x) => mix(mix(h, 4), x.to_bits()),
        Value::Boolean(b) => mix(h, if *b { 5 } else { 6 }),
        Value::Date(t) => {
            let d = std::time::SystemTime::from(*t)
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap();
            mix(mix(mix(h, 7), d.as_secs()), d.subsec_nanos().into())
        }
        Value::Data(raw) => payload(mix(h, 8), raw),
        Value::Uid(n) => mix(mix(h, 9), n.get()),
        Value::Array(items) => items.iter().fold(mix(mix(h, 10), items.len() as u64), fold),
        Value::Dictionary(m) => {
            let mut names = m.keys().collect::<Vec<_>>();
            names.sort_unstable();
            names
                .iter()
                .fold(mix(mix(h, 11), m.len() as u64), |s, key| {
                    fold(payload(s, key.as_bytes()), &m[*key])
                })
        }
        _ => panic!("unhandled value"),
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = args[1].as_str();
    if matches!(mode, "generate" | "verify") {
        return oracle(mode == "generate");
    }
    let xml = mode.ends_with("_xml");
    let suffix = if xml { "xml" } else { "bin" };
    let dir = Path::new(&args[2]);
    let read = |prefix: &str| {
        (0..64)
            .map(|i| fs::read(dir.join(format!("{prefix}{i}.{suffix}"))).unwrap())
            .collect::<Vec<_>>()
    };
    let inputs = read("");
    let expected: Vec<_> = read("h-").iter().map(|b| decode(b)).collect();
    let mut values: Vec<_> = inputs.iter().map(|b| decode(b)).collect();
    assert!(values == expected);
    let mut decoded = Vec::with_capacity(64);
    let mut encoded = Vec::with_capacity(64);
    let mut digest = 0xcbf29ce484222325;
    if mode == "drop" {
        digest = values.iter().fold(digest, fold);
    }
    toggle(&args, b"enable\n");
    let start = Instant::now();
    match mode {
        "decode_binary" | "decode_xml" => {
            for b in &inputs {
                decoded.push(decode(b));
            }
        }
        "encode_binary" | "encode_xml" => {
            for v in &values {
                encoded.push(encode(v, xml));
            }
        }
        "drop" => values.clear(),
        _ => panic!("bad mode"),
    }
    let elapsed = start.elapsed().as_nanos();
    toggle(&args, b"disable\n");
    if mode.starts_with("decode") {
        assert!(decoded == expected);
        digest = decoded.iter().fold(digest, fold);
    }
    if mode.starts_with("encode") {
        assert_eq!(encoded.len(), expected.len());
        for (b, v) in encoded.iter().zip(&expected) {
            let back = decode(b);
            assert!(back == *v);
            digest = fold(digest, &back);
        }
    }
    if mode == "drop" {
        assert!(values.is_empty());
    }
    let bytes = inputs.iter().map(Vec::len).sum::<usize>();
    println!(r#"{{"documents":64,"bytes":{bytes},"digest":"{digest}","kernel_ns":{elapsed}}}"#);
}
