use gif::{ColorOutput, DecodeOptions, DecodingError, DisposalMethod, MemoryLimit, Repeat};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write as _};
use std::ops::Range;
use std::time::Instant;

mod corpus;

struct Shown {
    delay: u16,
    rgba: Vec<u8>,
}

struct Animation {
    width: usize,
    height: usize,
    plays: u32,
    frames: Vec<Shown>,
}

#[derive(Clone, Copy)]
struct Limits {
    pixels: u64,
    frames: usize,
}

const LIMITS: Limits = Limits { pixels: corpus::MAX_PIXELS, frames: corpus::MAX_FRAMES };
const RAISED: Limits = Limits { pixels: 2 * corpus::MAX_PIXELS, frames: 2000 };

#[derive(Debug)]
struct Refusal(&'static str, #[allow(dead_code)] String);

impl From<DecodingError> for Refusal {
    fn from(e: DecodingError) -> Self {
        let kind = match &e {
            DecodingError::Format(_) | DecodingError::LzwError(_) | DecodingError::EndCodeNotFound => "format",
            DecodingError::UnexpectedEof => "truncated",
            DecodingError::OutOfMemory | DecodingError::MemoryLimit => "limit",
            _ => "other",
        };
        Refusal(kind, format!("{e:?}"))
    }
}

// image-gif returns each frame alone. Drawing it on the canvas and disposing of it is ours.
fn decode(input: &[u8], limits: Limits) -> Result<Animation, Refusal> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    options.check_frame_consistency(true);
    options.set_memory_limit(MemoryLimit::Bytes((4 * limits.pixels).try_into().unwrap()));
    let mut decoder = options.read_info(input)?;
    let (width, height) = (decoder.width() as usize, decoder.height() as usize);
    let stride = 4 * width;
    let background = decoder.bg_color().and_then(|i| {
        let c = decoder.global_palette()?.get(3 * i..3 * i + 3)?;
        Some([c[0], c[1], c[2], 255])
    });
    let plays = match decoder.repeat() {
        Repeat::Infinite => 0,
        Repeat::Finite(n) => n as u32 + 1,
    };
    let mut canvas = Vec::new();
    let mut frames: Vec<Shown> = Vec::new();
    while let Some(frame) = decoder.read_next_frame()? {
        let shown = frames.len() + 1;
        if shown > limits.frames || (width * height * shown) as u64 > limits.pixels {
            return Err(Refusal("limit", "canvas or frame count".into()));
        }
        let (x, y) = (4 * frame.left as usize, frame.top as usize);
        let (w, h) = (4 * frame.width as usize, frame.height as usize);
        let erased = if frame.transparent.is_some() { [0; 4] } else { background.unwrap_or([0; 4]) };
        if shown == 1 {
            canvas = vec![0; stride * height];
            if erased != [0; 4] && (w, h) != (stride, height) {
                canvas.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&erased));
            }
        }
        let before = (frame.dispose == DisposalMethod::Previous).then(|| canvas.clone());
        let rows = canvas[y * stride..].chunks_exact_mut(stride).map(|row| &mut row[x..x + w]);
        for (to, from) in rows.zip(frame.buffer.chunks_exact(w)) {
            if frame.transparent.is_none() {
                to.copy_from_slice(from);
                continue;
            }
            for (to, from) in to.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
                let new = u32::from_le_bytes(from.try_into().unwrap());
                let old = u32::from_le_bytes((&*to).try_into().unwrap());
                to.copy_from_slice(&if new >> 24 == 0 { old } else { new }.to_le_bytes());
            }
        }
        frames.push(Shown { delay: frame.delay, rgba: canvas.clone() });
        if let Some(before) = before {
            canvas = before;
        } else if frame.dispose == DisposalMethod::Background {
            for row in canvas[y * stride..].chunks_exact_mut(stride).take(h) {
                row[x..x + w].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&erased));
            }
        }
    }
    Ok(Animation { width, height, plays, frames })
}

fn crc_table() -> [u32; 256] {
    std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| c >> 1 ^ if c & 1 != 0 { 0xedb8_8320 } else { 0 }))
}

fn crc32(table: &[u32; 256], crc: u32, bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!crc, |c, b| table[(c as u8 ^ b) as usize] ^ c >> 8)
}

fn read(dir: &str, name: &str) -> Vec<u8> {
    fs::read(format!("{dir}/{name}")).unwrap_or_else(|e| panic!("{name}: {e}"))
}

// Checks everything against the generator's rasters and folds it into the checksum.
fn check(name: &str, a: &Animation, expected: Option<&[u8]>, mut crc: u32) -> u32 {
    let table = crc_table();
    let header = [a.width as u32, a.height as u32, a.plays, a.frames.len() as u32];
    let mut at = 0;
    let mut same = |bytes: &[u8]| {
        if let Some(all) = expected {
            assert!(all.get(at..at + bytes.len()) == Some(bytes), "{name} differs near byte {at}");
            at += bytes.len();
        }
        crc = crc32(&table, crc, bytes);
    };
    header.iter().for_each(|n| same(&n.to_le_bytes()));
    for frame in &a.frames {
        same(&frame.delay.to_le_bytes());
        same(&frame.rgba);
    }
    assert!(expected.is_none_or(|all| at == all.len()), "{name} has too few frames");
    crc
}

fn describe(a: &Animation, crc: u32) -> String {
    format!("{}x{} plays={} frames={} crc={crc}", a.width, a.height, a.plays, a.frames.len())
}

fn verify(dir: &str) {
    let mut out = String::new();
    let names = (0..corpus::VALID).map(|i| (format!("gif{i}"), format!("rgba{i}")));
    for (name, expected) in names.chain([("base".into(), "base.rgba".into())]) {
        let a = decode(&read(dir, &name), LIMITS).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let crc = check(&name, &a, Some(&read(dir, &expected)), 0);
        writeln!(out, "{name} {}", describe(&a, crc)).unwrap();
    }
    for i in 0..corpus::BAD {
        let input = read(dir, &format!("bad{i}"));
        let Err(why) = decode(&input, LIMITS) else { panic!("accepted bad{i}") };
        eprintln!("bad{i} {why:?}");
        write!(out, "bad{i} {}", why.0).unwrap();
        if let Ok(a) = decode(&input, RAISED) {
            write!(out, " raised {}", describe(&a, check("raised", &a, None, 0))).unwrap();
        }
        out.push('\n');
    }
    fs::write(format!("{dir}/peer.verdicts"), out).unwrap();
}

fn perf_ctl(dir: Option<&String>, command: &str) {
    let Some(dir) = dir.filter(|d| fs::metadata(format!("{d}/perf.ctl")).is_ok()) else { return };
    OpenOptions::new().write(true).open(format!("{dir}/perf.ctl")).unwrap().write_all(command.as_bytes()).unwrap();
    let mut ack = [0; 5];
    fs::File::open(format!("{dir}/perf.ack")).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

fn time(dir: &str, op: &str, files: Range<usize>, at: Option<&String>) {
    let inputs: Vec<_> = files.clone().map(|i| read(dir, &format!("gif{i}"))).collect();
    let passes = if at.is_some_and(|word| word == "profile") { 64 } else { 1 };
    let mut done = Vec::with_capacity(inputs.len());
    let mut ns = 0;
    for _ in 0..passes {
        done.clear();
        perf_ctl(at, "enable\n");
        let start = Instant::now();
        for input in &inputs {
            done.push(decode(black_box(input), LIMITS).unwrap());
        }
        black_box(&done);
        ns += start.elapsed().as_nanos();
        perf_ctl(at, "disable\n");
    }
    let (mut crc, mut pixels) = (0, 0);
    for (a, i) in done.iter().zip(files) {
        crc = check(op, a, Some(&read(dir, &format!("rgba{i}"))), crc);
        pixels += a.width * a.height * a.frames.len();
    }
    println!("{{\"op\":\"{op}\",\"pixels\":{},\"crc\":{crc},\"kernel_ns\":{ns}}}", pixels * passes);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, op) = (&args[0], &args[1]);
    match op.as_str() {
        "generate" => corpus::generate(dir),
        "verify" => verify(dir),
        "still" => time(dir, op, 0..4, args.get(2)),
        "interlaced" => time(dir, op, 8..14, args.get(2)),
        "animated" => time(dir, op, 14..24, args.get(2)),
        _ => panic!("unknown mode"),
    }
}
