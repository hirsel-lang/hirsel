use encoding_rs::{DecoderResult, Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use std::borrow::Cow;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const WIDTH: usize = 65536;
const NAMES: [&str; 7] = [
    "utf8",
    "utf16le",
    "utf16be",
    "windows1252",
    "utf32le",
    "utf32be",
    "latin1",
];
const UNDEFINED: [u8; 5] = [0x81, 0x8d, 0x8f, 0x90, 0x9d];

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        (x ^ (x >> 31)) as usize
    }
}

fn encoding(name: &str) -> &'static Encoding {
    match name {
        "utf8" => UTF_8,
        "utf16le" => UTF_16LE,
        "utf16be" => UTF_16BE,
        "windows1252" => WINDOWS_1252,
        _ => panic!("untimed encoding"),
    }
}

fn ends(n: usize) -> Vec<usize> {
    let mut pos = 0;
    let mut ends = Vec::new();
    while pos < n {
        let step = if pos < 12 || n <= 64 {
            1
        } else {
            1 + (ends.len() - 12) % 73
        };
        pos = n.min(pos + step);
        ends.push(pos);
    }
    ends
}

fn once<'a>(enc: &'static Encoding, raw: &'a [u8]) -> Option<Cow<'a, str>> {
    let (actual, skip) = if enc == WINDOWS_1252 {
        (enc, 0)
    } else {
        Encoding::for_bom(raw).unwrap_or((UTF_8, 0))
    };
    actual.decode_without_bom_handling_and_without_replacement(&raw[skip..])
}

fn utf8_view(raw: &[u8]) -> Option<&str> {
    match once(UTF_8, raw)? {
        Cow::Borrowed(text) => Some(text),
        Cow::Owned(_) => None,
    }
}

fn stream(enc: &'static Encoding, raw: &[u8], cuts: &[usize], out: &mut String) -> bool {
    out.clear();
    let mut decoder = enc.new_decoder_with_bom_removal();
    let mut pos = 0;
    for &end in cuts {
        let (result, used) =
            decoder.decode_to_string_without_replacement(&raw[pos..end], out, false);
        match result {
            DecoderResult::InputEmpty => assert_eq!(used, end - pos),
            DecoderResult::Malformed(..) => return false,
            DecoderResult::OutputFull => panic!("short output buffer"),
        }
        pos = end;
    }
    assert_eq!(pos, raw.len());
    match decoder
        .decode_to_string_without_replacement(&[], out, true)
        .0
    {
        DecoderResult::InputEmpty => true,
        DecoderResult::Malformed(..) => false,
        DecoderResult::OutputFull => panic!("short output buffer"),
    }
}

fn encode(name: &str, ch: char, raw: &mut Vec<u8>) {
    match name {
        "utf8" => raw.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
        "utf16le" | "utf16be" => {
            for unit in ch.encode_utf16(&mut [0; 2]) {
                raw.extend(if name == "utf16le" {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
        }
        "utf32le" => raw.extend((ch as u32).to_le_bytes()),
        "utf32be" => raw.extend((ch as u32).to_be_bytes()),
        _ => unreachable!(),
    }
}

fn document(name: &str, ascii: bool, rng: &mut SplitMix64) -> (Vec<u8>, String, usize) {
    let mut raw = Vec::with_capacity(WIDTH);
    let mut plain = String::new();
    let single = name == "windows1252" || name == "latin1";
    if !single && !ascii {
        encode(name, '\u{feff}', &mut raw);
    }
    let bom = raw.len();
    if single || ascii {
        raw.push(b'A');
        plain.push('A');
        while raw.len() < WIDTH - 1 {
            let b = if ascii {
                32 + (rng.next() % 95) as u8
            } else {
                32 + (rng.next() % 224) as u8
            };
            if name == "windows1252" && UNDEFINED.contains(&b) {
                continue;
            }
            raw.push(b);
            if name == "windows1252" && (0x80..0xa0).contains(&b) {
                plain.push(
                    "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ"
                        .chars()
                        .nth((b - 128) as usize)
                        .unwrap(),
                );
            } else {
                plain.push(b as char);
            }
        }
        raw.push(b'\n');
    } else {
        let alphabet: Vec<_> = "Hello, Café déjà vu Привет мир 東京漢字你好 🎉🦀🚀 "
            .chars()
            .collect();
        let unit = if name == "utf8" { 1 } else { bom };
        encode(name, '🚀', &mut raw);
        plain.push('🚀');
        while raw.len() < WIDTH - unit {
            let c = alphabet[rng.next() % alphabet.len()];
            let start = raw.len();
            encode(name, c, &mut raw);
            if raw.len() > WIDTH - unit {
                raw.truncate(start);
                encode(name, ' ', &mut raw);
                plain.push(' ');
            } else {
                plain.push(c);
            }
        }
        encode(name, '\n', &mut raw);
    }
    plain.push('\n');
    assert_eq!(raw.len(), WIDTH);
    (raw, plain, bom)
}

fn negatives(rng: &mut SplitMix64) {
    let cuts = ends(64);
    let mut out = String::with_capacity(256);
    let mut all = Vec::new();
    for i in 0..256 {
        let mut raw: Vec<u8> = (0..64).map(|_| b'a' + (rng.next() % 26) as u8).collect();
        let enc = match i % 8 {
            0..=2 => UTF_8,
            3 | 4 => UTF_16LE,
            5 | 6 => UTF_16BE,
            _ => WINDOWS_1252,
        };
        match i % 8 {
            0 => raw[62..].copy_from_slice(&[0xc0, 0xaf]),
            1 => raw[61..].copy_from_slice(&[0xe0, 0x80, 0x80]),
            2 => raw[61..].copy_from_slice(&[0xf0, 0x9f, 0x98]),
            3..=6 => {
                let high = i % 2 == 1;
                let unit = if high { 0xd800u16 } else { 0xdc00u16 };
                let bytes = |u: u16| {
                    if enc == UTF_16LE {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    }
                };
                raw[..2].copy_from_slice(&bytes(0xfeff));
                raw[60..62].copy_from_slice(&bytes(unit));
                raw[62..].copy_from_slice(&bytes(65));
            }
            _ => raw[63] = UNDEFINED[i / 8 % 5],
        }
        let decoded = once(enc, &raw);
        let valid = stream(enc, &raw, &cuts, &mut out);
        if enc == WINDOWS_1252 {
            assert!(valid && out.ends_with(raw[63] as char));
            assert_eq!(decoded.unwrap(), out);
        } else {
            assert!(decoded.is_none() && !valid, "accepted negative {i}");
            if enc == UTF_8 {
                assert!(utf8_view(&raw).is_none());
            }
        }
        all.extend(raw);
    }
    fs::write("bad.bin", all).unwrap();
}

fn oracle() {
    let mut rng = SplitMix64(0x454e4331);
    let cuts = ends(WIDTH);
    let mut out = String::with_capacity(3 * WIDTH);
    for name in NAMES {
        let mut input = Vec::new();
        let mut expected = String::new();
        let docs = if name == "utf8" { 128 } else { 64 };
        for i in 0..docs {
            let (raw, plain, bom) = document(name, name == "utf8" && i < 64, &mut rng);
            if matches!(name, "utf8" | "utf16le" | "utf16be" | "windows1252") {
                let enc = encoding(name);
                assert_eq!(Encoding::for_bom(&raw), (bom > 0).then_some((enc, bom)));
                assert_eq!(once(enc, &raw).unwrap(), plain);
                if enc == UTF_8 {
                    assert_eq!(utf8_view(&raw).unwrap(), plain);
                    assert_eq!(once(enc, &raw).unwrap().into_owned(), plain);
                }
                assert!(stream(enc, &raw, &cuts, &mut out));
                assert_eq!(out, plain);
            }
            input.extend(raw);
            expected.push_str(&plain);
        }
        fs::write(format!("{name}.bin"), input).unwrap();
        fs::write(format!("{name}.utf8"), expected).unwrap();
    }
    negatives(&mut rng);
    println!("peer verified 320 shared documents and 224 rejections, 32 C1 mappings");
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    if let Some(dir) = dir {
        let path = dir.join("perf.ctl");
        if path.exists() {
            OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .write_all(command)
                .unwrap();
            let mut ack = [0; 5];
            File::open(dir.join("perf.ack"))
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
    let (name, mode) = op.split_once('-').unwrap();
    let enc = encoding(name);
    let passes: usize = args[2].parse().unwrap();
    assert!((1..=64).contains(&passes));
    let exe = std::env::current_exe().unwrap();
    let root = exe.parent().unwrap();
    let raw = fs::read(root.join(format!("{name}.bin"))).unwrap();
    assert_eq!(raw.len(), WIDTH * if name == "utf8" { 128 } else { 64 });
    let units = raw.len() * passes;
    let mut out = String::with_capacity(3 * WIDTH);
    let cuts = ends(WIDTH);
    let mut guard = 0u64;
    let streaming = match mode {
        "stream" => true,
        "once" => false,
        "view" | "owned" if enc == UTF_8 => false,
        _ => panic!("unknown operation"),
    };
    let borrowed = mode == "view";
    let owned = mode == "owned";
    let dir = args.get(3).map(|sample| root.join(sample));
    perf_ctl(dir.as_deref(), b"enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        for doc in raw.chunks_exact(WIDTH) {
            if streaming {
                assert!(stream(enc, doc, &cuts, &mut out));
                guard += observe(&out);
            } else if borrowed {
                guard += observe(utf8_view(doc).unwrap());
            } else if owned {
                let text = std::hint::black_box(once(enc, doc).unwrap().into_owned());
                guard += observe(&text);
            } else {
                guard += observe(&once(enc, doc).unwrap());
            }
        }
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(dir.as_deref(), b"disable\n");
    println!(
        r#"{{"op":"{op}","passes":{passes},"units":{units},"digest":"{guard}","kernel_ns":{ns}}}"#
    );
}
