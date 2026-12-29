use std::convert::TryInto;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::time::Instant;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

const SIZE: usize = 8 * 1024 * 1024;
const BLOCK: usize = 256;
const QUERIES: usize = 65_536;
const NONE: usize = u32::MAX as usize;

fn generate() {
    let mut state = 0x5541_5839u64;
    let mut draw = || {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        (z ^ (z >> 31)) as usize
    };
    let fragments = [
        "fn main() { let result = 42; println!(\"ok {}\", result); }\n",
        "Café déjà vu. Привет мир. Ελληνικά κείμενα. ",
        "e\u{301}\u{323}\u{30a} И\u{306}\u{316}\u{327} ω\u{308}\u{323} ",
        "간다 한글 람 ",
        "क्\u{200d}ष त्रि क्ष ज्ञ \u{94d}\u{308}क ",
        "🇩🇪🇯🇵🇺🇸🇧🇷🇿🇦 ",
        "👩\u{200d}💻 🧑\u{200d}🚀 👨\u{200d}👩\u{200d}👧\u{200d}👦 ",
        "# * 0\u{fe0f}\u{20e3} 1\u{fe0e} ❤️ ☕️ ",
        "line one\r\nline two\n\r\n",
        "\tcontrol\x07\x1b[31mred\x1b[0m\n",
        "Добрый день — κόσμε — 世界 — مرحبا. ",
        "日本語・中文，서울 · Ω ",
        "कर्मण्येवाधिकारस्ते मा फलेषु कदाचन। ",
        "👩🏽\u{200d}🤝🏽 🏳️\u{200d}🌈 🧑🏿\u{200d}⚕️ ",
    ];
    let mut text = String::with_capacity(SIZE);
    for end in (BLOCK..=SIZE).step_by(BLOCK) {
        while text.len() < end {
            let fragment = fragments[draw() % fragments.len()];
            if text.len() + fragment.len() > end {
                text.extend(std::iter::repeat_n(' ', end - text.len()));
                break;
            }
            text.push_str(fragment);
        }
    }
    fs::write("text.bin", &text).unwrap();
    let mut offsets = Vec::with_capacity(QUERIES * 4);
    let mut interior = 0;
    for _ in 0..QUERIES {
        let offset = draw() % SIZE;
        interior += usize::from(!text.is_char_boundary(offset));
        offsets.extend_from_slice(&(offset as u32).to_le_bytes());
    }
    assert!(interior > 0);
    eprintln!("{interior} queries inside UTF-8 scalars");
    fs::write("offsets.bin", offsets).unwrap();
}

fn boundary(text: &str, mut at: usize) -> Option<usize> {
    if at >= text.len() {
        return None;
    }
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    GraphemeCursor::new(at, text.len(), true)
        .next_boundary(text, 0)
        .unwrap()
}

// unicode-segmentation has no terminal width API. Build independent scalar
// properties directly from the UCD before measuring the same terminal policy.
const ZERO: u8 = 1;
const WIDE: u8 = 2;
const AMBIGUOUS: u8 = 4;
const CONTROL: u8 = 8;
const RI: u8 = 16;
const PICT: u8 = 32;

fn properties() -> Vec<u8> {
    let mut table = vec![0u8; 0x110000];
    for file in [
        "DerivedGeneralCategory",
        "HangulSyllableType",
        "DerivedCoreProperties",
        "EastAsianWidth",
        "GraphemeBreakProperty",
        "emoji-data",
    ] {
        for line in fs::read_to_string(format!("{file}.txt")).unwrap().lines() {
            let mut fields = line.split('#').next().unwrap().split(';').map(str::trim);
            let range = fields.next().unwrap();
            let flags = match (file, fields.next().unwrap_or("")) {
                ("DerivedGeneralCategory", "Mn" | "Me" | "Cf")
                | ("HangulSyllableType", "V" | "T")
                | ("DerivedCoreProperties", "Default_Ignorable_Code_Point") => ZERO,
                ("EastAsianWidth", "W" | "F") => WIDE,
                ("EastAsianWidth", "A") => AMBIGUOUS,
                ("GraphemeBreakProperty", "CR" | "LF" | "Control") => CONTROL,
                ("GraphemeBreakProperty", "Regional_Indicator") => RI,
                ("emoji-data", "Extended_Pictographic") => PICT,
                _ => continue,
            };
            let (lo, hi) = range.split_once("..").unwrap_or((range, range));
            let hex = |s| usize::from_str_radix(s, 16).unwrap();
            for entry in &mut table[hex(lo)..=hex(hi)] {
                *entry |= flags;
            }
        }
    }
    table
}

fn cluster(g: &str, props: &[u8], wide: bool) -> usize {
    if g.len() == 1 {
        return usize::from((32..127).contains(&g.as_bytes()[0]));
    }
    let width = |p: u8| {
        if p & ZERO != 0 {
            0
        } else if p & WIDE != 0 || (wide && p & AMBIGUOUS != 0) {
            2
        } else {
            1
        }
    };
    let mut chars = g.chars();
    let base = chars.next().unwrap();
    let first = props[base as usize];
    if first & CONTROL != 0 {
        return 0;
    }
    let mut sum = width(first);
    let mut text_style = false;
    for (i, c) in chars.enumerate() {
        if i == 0 && (first & PICT != 0 || matches!(base, '#' | '*' | '0'..='9')) {
            if c == '\u{fe0f}' {
                return 2;
            }
            text_style = c == '\u{fe0e}';
        }
        let p = props[c as usize];
        if first & p & RI != 0 || (first & PICT != 0 && c == '\u{200d}') {
            return 2;
        }
        sum += width(p);
    }
    if text_style {
        1
    } else {
        sum.min(2)
    }
}

fn advance(col: usize, g: &str, props: &[u8], wide: bool) -> usize {
    if g == "\t" {
        col + 4 - col % 4
    } else {
        col + cluster(g, props, wide)
    }
}

fn cells(text: &str, props: &[u8], wide: bool) -> usize {
    text.graphemes(true)
        .fold(0, |col, g| advance(col, g, props, wide))
}

fn span(text: &str, offset: usize, index: usize, props: &[u8]) -> (usize, usize) {
    let lo = offset % BLOCK;
    let hi = (lo + index % 32).min(BLOCK);
    let base = offset - lo;
    let mut start = None;
    let mut col = 0;
    for (at, g) in text[base..base + BLOCK].grapheme_indices(true) {
        if at + g.len() > lo && start.is_none() {
            start = Some(col);
            if lo == hi {
                return (col, col);
            }
        }
        col = advance(col, g, props, false);
        if at + g.len() >= hi {
            break;
        }
    }
    (start.unwrap_or(col), col)
}

fn emit(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(value as u32).to_le_bytes());
}

// Keep the actual forward cuts for a separate check of random cursor recovery.
fn ranges(out: &mut Vec<u8>, text: &str, props: &[u8]) -> Vec<usize> {
    let mut cuts = vec![0];
    for (lo, g) in text.grapheme_indices(true) {
        let hi = lo + g.len();
        emit(out, lo);
        emit(out, hi);
        emit(out, cluster(g, props, false));
        cuts.push(hi);
    }
    emit(out, NONE);
    emit(out, cells(text, props, false));
    emit(out, cells(text, props, true));
    cuts
}

fn query(out: &mut Vec<u8>, text: &str, offset: usize, cuts: &[usize]) {
    let actual = boundary(text, offset);
    assert_eq!(
        actual,
        cuts.get(cuts.partition_point(|&b| b <= offset)).copied(),
        "cursor at {offset} of {} bytes",
        text.len()
    );
    emit(out, actual.unwrap_or(NONE));
}

fn oracle(text: &str, offsets: &[usize], props: &[u8]) {
    let mut vectors = BufWriter::new(File::create("vectors.txt").unwrap());
    let mut out = Vec::new();
    let mut count = 0;
    for line in fs::read_to_string("GraphemeBreakTest.txt").unwrap().lines() {
        let data = line.split('#').next().unwrap().trim();
        if data.is_empty() {
            continue;
        }
        let mut s = String::new();
        let mut expected = Vec::new();
        for token in data.split_whitespace() {
            match token {
                "÷" => expected.push(s.len()),
                "×" => (),
                _ => s.push(char::from_u32(u32::from_str_radix(token, 16).unwrap()).unwrap()),
            }
        }
        assert_eq!(ranges(&mut out, &s, props), expected, "{data}");
        for offset in 0..=s.len() {
            query(&mut out, &s, offset, &expected);
        }
        for b in s.bytes() {
            write!(vectors, "{b:02x}").unwrap();
        }
        writeln!(vectors).unwrap();
        count += 1;
    }
    assert_eq!(count, 853);
    vectors.flush().unwrap();
    for (s, n) in [("ascii", 5), ("日本", 4), ("a\t👩\u{200d}💻", 6)] {
        assert_eq!(cells(s, props, false), n);
    }
    let cuts = ranges(&mut out, text, props);
    for (i, &offset) in offsets.iter().enumerate() {
        query(&mut out, text, offset, &cuts);
        let (a, b) = span(text, offset, i, props);
        emit(&mut out, a);
        emit(&mut out, b);
    }
    eprintln!(
        "{count} vectors, {} clusters, {} queries and spans",
        cuts.len() - 1,
        offsets.len()
    );
    fs::write("oracle.peer", out).unwrap();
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

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let op = args[1].as_str();
    std::env::set_current_dir(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    if op == "generate" {
        return generate();
    }
    let text = fs::read_to_string("text.bin").unwrap();
    assert_eq!(text.len(), SIZE);
    let raw = fs::read("offsets.bin").unwrap();
    assert_eq!(raw.len(), QUERIES * 4);
    let offsets: Vec<_> = raw
        .chunks_exact(4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()) as usize)
        .collect();
    assert!(offsets.iter().all(|&x| x < SIZE));
    let props = properties();
    if op == "oracle" {
        return oracle(&text, &offsets, &props);
    }
    let passes: usize = args[2].parse().unwrap();
    assert!((1..=64).contains(&passes));
    let units = passes
        * match op {
            "next-boundary" | "span-cells" => QUERIES,
            "cells" => SIZE * 2,
            "graphemes" | "cluster-cells" => SIZE,
            _ => panic!("unknown operation"),
        };
    perf_ctl(args.get(3), b"enable\n");
    let start = Instant::now();
    let mut guard = 0usize;
    for _ in 0..passes {
        let s = std::hint::black_box(text.as_str());
        guard += match op {
            "graphemes" => s
                .grapheme_indices(true)
                .map(|(lo, g)| lo + lo + g.len())
                .sum::<usize>(),
            "next-boundary" => offsets.iter().map(|&at| boundary(s, at).unwrap()).sum(),
            "cluster-cells" => s.graphemes(true).map(|g| cluster(g, &props, false)).sum(),
            "cells" => cells(s, &props, false) + cells(s, &props, true),
            "span-cells" => offsets
                .iter()
                .enumerate()
                .map(|(i, &at)| {
                    let (a, b) = span(s, at, i, &props);
                    a + b
                })
                .sum(),
            _ => unreachable!(),
        };
    }
    let ns = start.elapsed().as_nanos();
    perf_ctl(args.get(3), b"disable\n");
    println!("{{\"op\":\"{op}\",\"passes\":{passes},\"units\":{units},\"digest\":\"{guard}\",\"kernel_ns\":{ns}}}");
}
