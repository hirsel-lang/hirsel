extern crate unicode_bidi;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::time::Instant;
use std::convert::TryInto;
use std::path::Path;
use unicode_bidi::{BidiInfo, ParagraphBidiInfo};

const COUNT: usize = 65_536;
const EDGE: usize = 256;
const SEED: u64 = 0x4249_4449;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

fn put_u32(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(value as u32).to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_scalar(out: &mut String, cp: u32) {
    out.push(char::from_u32(cp).unwrap());
}

fn choose_ascii(rng: &mut SplitMix64) -> u32 {
    const ASCII: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 ,.;:!?()[]{}<>+-=*/_";
    ASCII[(rng.next() as usize) % ASCII.len()] as u32
}

fn choose_mixed(rng: &mut SplitMix64) -> u32 {
    const MIXED: &[u32] = &[
        0x0061, 0x0062, 0x0063, 0x0041, 0x0042, 0x0043, 0x03b1, 0x03b2,
        0x0416, 0x0436, 0x4e00, 0x4e8c, 0x4e09, 0x1f600, 0x1f642,
        0x05d0, 0x05d1, 0x05d2, 0x0627, 0x0628, 0x062a, 0x0644,
        0x0661, 0x0662, 0x0663, 0x0031, 0x0032, 0x0033, 0x0020,
        0x002e, 0x002c, 0x002d, 0x002b, 0x002f, 0x00a0, 0x2009,
    ];
    MIXED[(rng.next() as usize) % MIXED.len()]
}

fn make_paragraph(i: usize, rng: &mut SplitMix64) -> String {
    if i < EDGE {
        let edge = i % 8;
        if edge == 0 {
            return String::new();
        }
        if edge == 1 {
            let mut s = String::new();
            for _ in 0..(126 + i / 8) {
                push_scalar(&mut s, 0x202b);
            }
            s.push_str("abc");
            return s;
        }
        if edge == 2 {
            let mut s = String::new();
            for _ in 0..(126 + i / 8) {
                push_scalar(&mut s, 0x202c);
            }
            s.push_str("אבג");
            return s;
        }
        if edge == 3 {
            let mut s = String::from("left ");
            for _ in 0..(32 + i as u32) {
                s.push(' ');
            }
            return s;
        }
        if edge == 4 {
            return "\u{202a}abc\u{202c}\u{2066}אבג\u{2069}".to_string();
        }
        if edge == 5 {
            return "()[]{}\u{2069}\u{202c}\u{200e}\u{200f}".to_string();
        }
        if edge == 6 {
            return "123\u{0661}\u{0662}\u{0663} -- אבג".to_string();
        }
        return "\u{061c}\u{200f}\u{2067}abc".to_string();
    }

    let kind = if i < 24_000 { 0 } else if i < 45_000 { 1 } else { 2 };
    let target = match kind {
        0 => 64 + (rng.next() as usize % 705),
        1 => 80 + (rng.next() as usize % 721),
        _ => 120 + (rng.next() as usize % 781),
    };
    let mut s = String::with_capacity(target + 32);
    if kind == 2 {
        let depth = 1 + (rng.next() as usize % 64);
        for d in 0..depth {
            let controls = [0x202a, 0x202b, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068];
            push_scalar(&mut s, controls[(rng.next() as usize + d) % controls.len()]);
            let brackets = ['(', '[', '{'];
            s.push(brackets[(rng.next() as usize + d) % brackets.len()]);
        }
        while s.len() < target {
            let cp = if rng.next() & 3 == 0 { choose_mixed(rng) } else { choose_ascii(rng) };
            push_scalar(&mut s, cp);
        }
        for d in (0..depth).rev() {
            let closes = [0x202c, 0x2069];
            push_scalar(&mut s, closes[(rng.next() as usize + d) % closes.len()]);
            s.push([')', ']', '}'][(rng.next() as usize + d) % 3]);
        }
    } else {
        while s.len() < target {
            let cp = if kind == 0 { choose_ascii(rng) } else { choose_mixed(rng) };
            push_scalar(&mut s, cp);
        }
    }
    s
}

fn generate(dir: &Path) -> io::Result<()> {
    let mut rng = SplitMix64(SEED);
    let mut corpus = Vec::with_capacity(32 * 1024 * 1024);
    put_u32(&mut corpus, COUNT);
    for i in 0..COUNT {
        let text = make_paragraph(i, &mut rng);
        put_u32(&mut corpus, text.len());
        corpus.extend_from_slice(text.as_bytes());
    }
    fs::write(dir.join("corpus.bin"), &corpus)?;

    let mut bad = Vec::new();
    put_u32(&mut bad, EDGE);
    for i in 0..EDGE {
        let bytes: Vec<u8> = match i % 4 {
            0 => vec![0xf0, 0x28, 0x8c, 0xbc, i as u8],
            1 => vec![0xe2, 0x82, i as u8],
            2 => vec![0xc0, 0xaf, i as u8],
            _ => vec![0xed, 0xa0, 0x80, i as u8],
        };
        put_u32(&mut bad, bytes.len());
        bad.extend_from_slice(&bytes);
    }
    fs::write(dir.join("bad.bin"), &bad)
}

fn read_frames(path: &Path) -> io::Result<Vec<String>> {
    let mut raw = Vec::new();
    File::open(path)?.read_to_end(&mut raw)?;
    if raw.len() < 4 || u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize != COUNT {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad corpus count"));
    }
    let mut at = 4usize;
    let mut out = Vec::with_capacity(COUNT);
    for _ in 0..COUNT {
        if at + 4 > raw.len() { return Err(io::Error::new(io::ErrorKind::InvalidData, "short length")); }
        let n = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        if at + n > raw.len() { return Err(io::Error::new(io::ErrorKind::InvalidData, "short frame")); }
        let text = String::from_utf8(raw[at..at + n].to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid corpus"))?;
        out.push(text);
        at += n;
    }
    if at != raw.len() { return Err(io::Error::new(io::ErrorKind::InvalidData, "trailing corpus")); }
    Ok(out)
}

fn read_bad(path: &Path) -> io::Result<Vec<Vec<u8>>> {
    let mut raw = Vec::new();
    File::open(path)?.read_to_end(&mut raw)?;
    if raw.len() < 4 || u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize != EDGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad refusal count"));
    }
    let mut at = 4usize;
    let mut out = Vec::with_capacity(EDGE);
    for _ in 0..EDGE {
        let n = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        out.push(raw[at..at + n].to_vec());
        at += n;
    }
    Ok(out)
}

fn controls(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x202a..=0x202e | 0x2066..=0x2069))
}

fn write_oracle(dir: &Path) -> io::Result<()> {
    let paragraphs = read_frames(&dir.join("corpus.bin"))?;
    let mut oracle = String::new();
    let mut levels_digest = Vec::new();
    for (i, text) in paragraphs.iter().enumerate() {
        let info = ParagraphBidiInfo::new(text, None);
        let levels: Vec<u8> = text.char_indices().map(|(at, _)| info.levels[at].number()).collect();
        let level_values: Vec<_> = levels.iter().copied().map(Into::into).collect();
        let order = BidiInfo::reorder_visual(&level_values);
        let has_rtl = info.has_rtl();
        oracle.push_str(&format!("{}\t0\t{}\t{}\t", i, has_rtl as u8, controls(text) as u8));
        for (j, level) in levels.iter().enumerate() {
            if j != 0 { oracle.push(','); }
            oracle.push_str(&level.to_string());
            put_u32(&mut levels_digest, *level as usize);
        }
        oracle.push('\t');
        for (j, index) in order.iter().enumerate() {
            if j != 0 { oracle.push(','); }
            oracle.push_str(&index.to_string());
            put_u64(&mut levels_digest, *index as u64);
        }
        oracle.push('\n');
    }
    fs::write(dir.join("peer.oracle"), oracle.as_bytes())?;
    let mut refusal = String::new();
    for (i, bytes) in read_bad(&dir.join("bad.bin"))?.iter().enumerate() {
        refusal.push_str(&format!("{}\t{}\n", i, String::from_utf8(bytes.clone()).is_err() as u8));
    }
    fs::write(dir.join("peer.refusals"), refusal.as_bytes())?;
    fs::write(dir.join("levels.bin"), levels_digest)
}

fn perf_ctl(command: &[u8]) -> io::Result<()> {
    File::options().write(true).open("perf.ctl")?.write_all(command)?;
    let mut ack = [0; 5];
    File::open("perf.ack")?.read_exact(&mut ack)?;
    if &ack != b"ack\n\0" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "perf did not acknowledge"));
    }
    Ok(())
}

fn measure(dir: &Path, mode: &str, passes: usize) -> io::Result<()> {
    let paragraphs = read_frames(&dir.join("corpus.bin"))?;
    let counted = Path::new("perf.ctl").try_exists()?;
    if counted { perf_ctl(b"enable\n")?; }
    let start = Instant::now();
    let mut digest = 1469598103934665603u64;
    let mut units = 0u64;
    for _ in 0..passes {
        for text in &paragraphs {
            let info = if mode == "needed" { None } else { Some(ParagraphBidiInfo::new(text, None)) };
            match mode {
                "needed" => {
                    if !controls(text) {
                        digest = digest.wrapping_mul(1099511628211).wrapping_add(BidiInfo::new(text, None).has_rtl() as u64);
                        units += text.len() as u64;
                    }
                }
                "resolve" => {
                    for (at, _) in text.char_indices() {
                        digest = digest.wrapping_mul(1099511628211).wrapping_add(info.as_ref().unwrap().levels[at].number() as u64);
                        units += 1;
                    }
                }
                "visual" => {
                    let levels: Vec<_> = text.char_indices().map(|(at, _)| info.as_ref().unwrap().levels[at]).collect();
                    for index in BidiInfo::reorder_visual(&levels) {
                        digest = digest.wrapping_mul(1099511628211).wrapping_add(index as u64);
                        units += 1;
                    }
                }
                _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown mode")),
            }
        }
    }
    let elapsed = start.elapsed().as_nanos();
    if counted { perf_ctl(b"disable\n")?; }
    println!("{{\"op\":\"{}\",\"passes\":{},\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}", mode, passes, units, digest, elapsed);
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "oracle".to_string());
    let dir = std::env::current_dir()?;
    match mode.as_str() {
        "generate" => generate(&dir),
        "oracle" => write_oracle(&dir),
        "needed" | "resolve" | "visual" => {
            let passes = args.next().unwrap_or_else(|| "1".to_string()).parse().unwrap();
            if !(1..=64).contains(&passes) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected 1 to 64 passes"));
            }
            let setup = args.next().map(std::path::PathBuf::from).unwrap_or(dir);
            measure(&setup, &mode, passes)
        }
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "unknown mode")),
    }
}
