use std::fs;

pub const VALID: usize = 24;
pub const BAD: usize = 64;
pub const MAX_PIXELS: u64 = 4_194_304;
pub const MAX_FRAMES: usize = 120;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 32) * n as u64 >> 32) as usize
    }
}

type Rgb = [u8; 3];

#[derive(Clone, Copy)]
enum Clear {
    WhenFull,
    AfterFull(usize),
    Every(usize),
    Never,
}

#[derive(Clone)]
struct Frame {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    pixels: Vec<u8>,
    local: Option<Vec<Rgb>>,
    transparent: Option<u8>,
    disposal: u8,
    delay: u16,
    interlace: bool,
    clear: Clear,
    short_blocks: bool,
}

#[derive(Clone)]
struct Gif {
    v89: bool,
    w: usize,
    h: usize,
    global: Vec<Rgb>,
    background: u8,
    repeat: Option<u16>,
    comment: bool,
    frames: Vec<Frame>,
}

struct Code {
    value: u32,
    width: u32,
    // Largest value that a decoder may accept here.
    limit: u32,
}

fn still(w: usize, h: usize, pixels: Vec<u8>, clear: Clear) -> Frame {
    Frame {
        x: 0,
        y: 0,
        w,
        h,
        pixels,
        local: None,
        transparent: None,
        disposal: 0,
        delay: 0,
        interlace: false,
        clear,
        short_blocks: false,
    }
}

fn code_size(colors: usize) -> u32 {
    colors.trailing_zeros().max(2)
}

fn interlaced_rows(h: usize) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..h).step_by(8).collect();
    rows.extend((4..h).step_by(8));
    rows.extend((2..h).step_by(4));
    rows.extend((1..h).step_by(2));
    rows
}

fn lzw(stream: &[u8], size: u32, clear: Clear) -> Vec<Code> {
    let reset = 1u32 << size;
    let mut children = vec![0u32; 4096 * 256];
    let (mut epoch, mut width, mut assigned, mut since) = (1u32, size + 1, reset + 1, 0usize);
    let mut codes = vec![Code { value: reset, width, limit: reset }];
    let mut prefix = stream[0] as u32;
    for i in 1..=stream.len() {
        let slot = if i < stream.len() { prefix as usize * 256 + stream[i] as usize } else { usize::MAX };
        if i < stream.len() && children[slot] >> 12 == epoch {
            prefix = children[slot] & 4095;
            continue;
        }
        let limit = if since == 0 { reset - 1 } else { assigned.min(4095) };
        codes.push(Code { value: prefix, width, limit });
        since += 1;
        if assigned < 4095 {
            assigned += 1;
            if i < stream.len() {
                children[slot] = epoch << 12 | assigned;
            }
            if assigned == 1 << width {
                width += 1;
            }
        }
        if i == stream.len() {
            break;
        }
        prefix = stream[i] as u32;
        let full = 4095 - reset as usize - 1;
        let due = match clear {
            Clear::WhenFull => since == full,
            Clear::AfterFull(extra) => since == full + extra,
            Clear::Every(n) => since == n,
            Clear::Never => false,
        };
        if due {
            codes.push(Code { value: reset, width, limit: assigned });
            epoch += 1;
            width = size + 1;
            assigned = reset + 1;
            since = 0;
        }
    }
    codes.push(Code { value: reset + 1, width, limit: assigned });
    codes
}

fn pack(codes: &[Code]) -> Vec<u8> {
    let (mut out, mut word, mut held) = (Vec::new(), 0u64, 0);
    for code in codes {
        word |= (code.value as u64) << held;
        held += code.width;
        while held >= 8 {
            out.push(word as u8);
            word >>= 8;
            held -= 8;
        }
    }
    if held > 0 {
        out.push(word as u8);
    }
    out
}

fn table_bits(colors: usize) -> u8 {
    assert!(colors.is_power_of_two() && (2..=256).contains(&colors));
    colors.trailing_zeros() as u8 - 1
}

fn put16(out: &mut Vec<u8>, n: usize) {
    out.extend(u16::try_from(n).unwrap().to_le_bytes());
}

fn frame_codes(g: &Gif, f: &Frame) -> Vec<Code> {
    let rows = if f.interlace { interlaced_rows(f.h) } else { (0..f.h).collect() };
    let stream: Vec<u8> = rows.iter().flat_map(|y| &f.pixels[y * f.w..(y + 1) * f.w]).copied().collect();
    lzw(&stream, code_size(f.local.as_ref().unwrap_or(&g.global).len()), f.clear)
}

// Returns the file and the offset of each frame's minimum code size byte.
fn encode(g: &Gif, rng: &mut Rng, edit: impl Fn(Vec<Code>) -> Vec<Code>) -> (Vec<u8>, Vec<usize>) {
    let mut out = if g.v89 { b"GIF89a".to_vec() } else { b"GIF87a".to_vec() };
    let mut starts = Vec::new();
    put16(&mut out, g.w);
    put16(&mut out, g.h);
    out.push(if g.global.is_empty() { 0 } else { 0xf0 | table_bits(g.global.len()) });
    out.extend([g.background, 0]);
    out.extend(g.global.iter().flatten());
    if let Some(n) = g.repeat {
        out.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01");
        out.extend(n.to_le_bytes());
        out.push(0);
    }
    if g.comment {
        out.extend(b"\x21\xfe\x06corpus\x00");
    }
    for f in &g.frames {
        if g.v89 {
            out.extend([0x21, 0xf9, 4, f.disposal << 2 | f.transparent.is_some() as u8]);
            put16(&mut out, f.delay as usize);
            out.extend([f.transparent.unwrap_or(0), 0]);
        }
        out.push(0x2c);
        for n in [f.x, f.y, f.w, f.h] {
            put16(&mut out, n);
        }
        let local = f.local.as_ref().map_or(0, |p| 0x80 | table_bits(p.len()));
        out.push(local | (f.interlace as u8) << 6);
        out.extend(f.local.iter().flatten().flatten());
        starts.push(out.len());
        out.push(code_size(f.local.as_ref().unwrap_or(&g.global).len()) as u8);
        let data = pack(&edit(frame_codes(g, f)));
        let mut at = 0;
        while at < data.len() {
            let n = if f.short_blocks { 1 + rng.below(255) } else { 255 }.min(data.len() - at);
            out.push(n as u8);
            out.extend(&data[at..at + n]);
            at += n;
        }
        out.push(0);
    }
    out.push(0x3b);
    (out, starts)
}

// Draws the expected canvases from the source pixels, never from the encoded file.
fn raster(g: &Gif) -> Vec<u8> {
    let mut out = Vec::new();
    let plays = match g.repeat {
        None => 1,
        Some(0) => 0,
        Some(n) => n as u32 + 1,
    };
    for n in [g.w as u32, g.h as u32, plays, g.frames.len() as u32] {
        out.extend(n.to_le_bytes());
    }
    let opaque = |c: Rgb| [c[0], c[1], c[2], 255];
    let background = g.global.get(g.background as usize).map_or([0; 4], |c| opaque(*c));
    let mut canvas = vec![[0u8; 4]; g.w * g.h];
    for (i, f) in g.frames.iter().enumerate() {
        let erased = if f.transparent.is_some() { [0; 4] } else { background };
        if i == 0 && (f.w, f.h) != (g.w, g.h) {
            canvas.fill(erased);
        }
        let before = canvas.clone();
        let palette = f.local.as_ref().unwrap_or(&g.global);
        for y in 0..f.h {
            for x in 0..f.w {
                let p = f.pixels[y * f.w + x];
                if f.transparent != Some(p) {
                    canvas[(f.y + y) * g.w + f.x + x] = opaque(palette[p as usize]);
                }
            }
        }
        out.extend(f.delay.to_le_bytes());
        out.extend(canvas.iter().flatten());
        match f.disposal {
            2 => {
                for y in f.y..f.y + f.h {
                    canvas[y * g.w + f.x..][..f.w].fill(erased);
                }
            }
            3 => canvas = before,
            _ => (),
        }
    }
    out
}

// Bilinear value noise in 0..=255.
fn field(rng: &mut Rng, w: usize, h: usize, cell: usize) -> Vec<usize> {
    let columns = w / cell + 2;
    let lattice: Vec<usize> = (0..columns * (h / cell + 2)).map(|_| rng.below(256)).collect();
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (i, u, v) = (y / cell * columns + x / cell, x % cell, y % cell);
            let top = lattice[i] * (cell - u) + lattice[i + 1] * u;
            let low = lattice[i + columns] * (cell - u) + lattice[i + columns + 1] * u;
            out.push((top * (cell - v) + low * v) / (cell * cell));
        }
    }
    out
}

fn cube() -> Vec<Rgb> {
    let mut out = Vec::new();
    for r in 0..6 {
        for g in 0..7 {
            for b in 0..6 {
                out.push([(r * 51) as u8, (g * 255 / 6) as u8, (b * 51) as u8]);
            }
        }
    }
    out.extend([[24; 3], [92; 3], [160; 3], [228; 3]]);
    out
}

// A photograph in the 6x7x6 cube, dithered with sensor noise.
fn photo(rng: &mut Rng, w: usize, h: usize, noise: usize) -> Vec<u8> {
    let planes: Vec<_> = (0..3).map(|_| (field(rng, w, h, 96), field(rng, w, h, 12))).collect();
    let mut out = Vec::with_capacity(w * h);
    for i in 0..w * h {
        let mut index = 0;
        for (channel, levels) in [5, 6, 5].into_iter().enumerate() {
            let light = (planes[channel].0[i] * 3 + planes[channel].1[i]) / 4;
            let step = (light * levels * 256 / 255 + rng.below(noise)) / 256;
            index = index * (levels + 1) + step.min(levels);
        }
        out.push(index as u8);
    }
    out
}

fn gray(rng: &mut Rng, w: usize, h: usize, grain: usize) -> Vec<u8> {
    let light = field(rng, w, h, 128);
    light.iter().map(|v| (v * (256 - grain) / 256 + rng.below(grain)) as u8).collect()
}

fn random_palette(rng: &mut Rng, n: usize) -> Vec<Rgb> {
    (0..n).map(|_| { let z = rng.next(); [z as u8, (z >> 8) as u8, (z >> 16) as u8] }).collect()
}

// Flat panels with one-pixel borders and rows of small glyphs.
fn screen(rng: &mut Rng, w: usize, h: usize, colors: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    for _ in 0..24 {
        let (pw, ph) = (w / 8 + rng.below(w / 3), h / 10 + rng.below(h / 3));
        let (x, y) = (rng.below(w - pw), rng.below(h - ph));
        let (fill, edge, ink) = (rng.below(colors) as u8, rng.below(colors) as u8, rng.below(colors) as u8);
        for row in y..y + ph {
            for col in x..x + pw {
                let border = row == y || row == y + ph - 1 || col == x || col == x + pw - 1;
                out[row * w + col] = if border { edge } else { fill };
            }
        }
        for line in (y + 6..(y + ph).saturating_sub(12)).step_by(14) {
            let end = x + 8 + rng.below(pw - 16);
            for left in (x + 8..end).step_by(7) {
                let glyph = rng.next() & rng.next().rotate_left(9);
                for bit in 0..45 {
                    if glyph >> bit & 1 != 0 && left + bit % 5 < x + pw - 1 {
                        out[(line + bit / 5) * w + left + bit % 5] = ink;
                    }
                }
            }
        }
    }
    out
}

fn image(v89: bool, w: usize, h: usize, global: Vec<Rgb>, frame: Frame) -> Gif {
    Gif { v89, w, h, global, background: 0, repeat: None, comment: v89, frames: vec![frame] }
}

fn animation(rng: &mut Rng, id: usize, count: usize, w: usize, h: usize) -> Gif {
    let colors = [256, 128, 64, 16, 256, 32, 256, 4, 128, 256][id];
    let global = if id == 4 { Vec::new() } else { random_palette(rng, colors) };
    let mut frames: Vec<Frame> = Vec::new();
    for n in 0..count {
        let local = (id == 4 || rng.below(3) == 0).then(|| random_palette(rng, if n % 2 == 0 { colors } else { 64 }));
        let used = local.as_ref().unwrap_or(&global).len();
        // Files 2 and 7 open with a partial frame over the background color.
        let partial = n > 0 || id == 2 || id == 7;
        let (fw, fh) = if partial && n % 8 != 7 {
            (w / 3 + rng.below(w / 2), h / 3 + rng.below(h / 2))
        } else {
            (w, h)
        };
        let (x, y) = (rng.below(w - fw + 1), rng.below(h - fh + 1));
        let transparent = (n > 0 && rng.below(5) != 0).then(|| rng.below(used) as u8);
        let texture = field(rng, fw, fh, 8);
        let noise = if id % 3 == 0 { 64 } else { 8 };
        let mut pixels = Vec::with_capacity(fw * fh);
        for row in 0..fh {
            for col in 0..fw {
                let (dx, dy) = ((2 * col + 1).abs_diff(fw) * fh, (2 * row + 1).abs_diff(fh) * fw);
                let sprite = (dx * dx + dy * dy) as u64 <= (fw * fh) as u64 * (fw * fh) as u64;
                let sparse = (fw, fh) == (w, h) && n % 8 == 7 && rng.below(16) != 0;
                pixels.push(match transparent {
                    Some(t) if !sprite || sparse => t,
                    _ => ((texture[row * fw + col] + rng.below(noise)) * used / 320) as u8,
                });
            }
        }
        let disposal = match id {
            0 => 1,
            1 | 2 => 2,
            3 => 3,
            _ => rng.below(4) as u8,
        };
        frames.push(Frame {
            x,
            y,
            w: fw,
            h: fh,
            pixels,
            local,
            transparent,
            disposal,
            delay: [2, 3, 4, 10, 0, 65535][rng.below(6)],
            interlace: n % 11 == 5,
            clear: Clear::WhenFull,
            short_blocks: n % 13 == 3,
        });
    }
    let repeat = [Some(0), None, Some(1), Some(0), Some(65535), Some(7)][id % 6];
    // File 8 names a background color past the end of its table.
    let background = if id == 8 { 200 } else { rng.below(colors) as u8 };
    Gif { v89: true, w, h, global, background, repeat, comment: id % 2 == 1, frames }
}

fn valid(rng: &mut Rng, id: usize) -> Gif {
    let grays: Vec<Rgb> = (0..=255).map(|v| [v; 3]).collect();
    match id {
        0 | 1 => {
            let pixels = photo(rng, 1024, 768, 256);
            image(id == 0, 1024, 768, cube(), still(1024, 768, pixels, Clear::WhenFull))
        }
        2 => {
            let pixels = gray(rng, 1024, 768, 24);
            image(true, 1024, 768, grays, still(1024, 768, pixels, Clear::AfterFull(1000)))
        }
        3 => {
            let pixels = (0..1024 * 768).map(|_| rng.below(256) as u8).collect();
            let mut f = still(1024, 768, pixels, Clear::WhenFull);
            f.short_blocks = true;
            image(true, 1024, 768, random_palette(rng, 256), f)
        }
        4..=7 => {
            let (w, h, colors) = [(1280, 720, 32), (1024, 640, 256), (800, 600, 16), (640, 480, 2)][id - 4];
            let clear = [Clear::Never, Clear::WhenFull, Clear::AfterFull(300), Clear::Every(3500)][id - 4];
            let pixels = screen(rng, w, h, colors);
            image(id != 5, w, h, random_palette(rng, colors), still(w, h, pixels, clear))
        }
        8..=13 => {
            let (w, h) = [(800, 600), (640, 479), (1024, 577), (513, 389), (333, 218), (37, 5)][id - 8];
            let mut g = match id {
                10 | 11 => image(true, w, h, random_palette(rng, 64), still(w, h, screen(rng, w, h, 64), Clear::WhenFull)),
                12 => image(true, w, h, grays, still(w, h, gray(rng, w, h, 16), Clear::Every(777))),
                _ => image(id == 8, w, h, cube(), still(w, h, photo(rng, w, h, 256), Clear::WhenFull)),
            };
            g.frames[0].interlace = true;
            if id == 8 || id == 11 {
                g.frames[0].transparent = Some(g.frames[0].pixels[0]);
            }
            g
        }
        _ => {
            let (count, w, h) = [
                (32, 160, 120), (40, 128, 96), (48, 96, 96), (56, 120, 80), (64, 80, 60),
                (72, 100, 75), (84, 64, 64), (96, 72, 54), (108, 61, 47), (120, 64, 48),
            ][id - 14];
            animation(rng, id - 14, count, w, h)
        }
    }
}

fn base(rng: &mut Rng) -> Gif {
    let pixels = photo(rng, 96, 64, 256);
    image(true, 96, 64, cube(), still(96, 64, pixels, Clear::Never))
}

fn bad(rng: &mut Rng, g: &Gif, id: usize) -> Vec<u8> {
    let k = id % 8;
    let (whole, starts) = encode(g, rng, |c| c);
    let mut out = whole.clone();
    match id / 8 {
        0 => out[..6].copy_from_slice(
            [b"HIF89a", b"GEF89a", b"GIG89a", b"gif89a", b"GIF88a", b"GIF89b", b"GIF90a", b"GIF87b"][k],
        ),
        1 => out[starts[0]] = [0, 12, 13, 16, 32, 64, 128, 255][k],
        2 => {
            // The first code of the string table, then one or more past the end at every width.
            let sites = [1, 2, 100, 400, 1000, 1500, 2000, 2500];
            out = encode(g, rng, |mut c| {
                let code = &mut c[sites[k]];
                code.value = if k == 0 { 258 } else { code.limit + if k % 2 == 0 { 1 } else { 5 } };
                assert!(code.value < 1 << code.width);
                c
            })
            .0;
        }
        3 => {
            // Block k starts at start + 1 + 256 * k.
            let blocks = starts[0] + 1;
            let comment = whole.windows(6).position(|w| w == b"corpus").unwrap();
            out.truncate([
                comment + 3, blocks, blocks + 1, blocks + 100, blocks + 256, blocks + 257, whole.len() - 3, whole.len() - 1,
            ][k]);
        }
        4 => {
            let kept = [1, 2, 10, 300, 900, 1700, 2200, 2530][k];
            out = encode(g, rng, |mut c| {
                c.truncate(kept + 1);
                c[kept].value = 257;
                c
            })
            .0;
        }
        5 => {
            let at = starts[0] - 9;
            let (x, y, w, h) = [
                (1, 0, 96, 64), (0, 1, 96, 64), (0, 0, 97, 64), (0, 0, 96, 65),
                (96, 0, 1, 1), (0, 64, 1, 1), (65535, 65535, 2, 2), (95, 63, 2, 1),
            ][k];
            for (i, n) in [x, y, w, h].into_iter().enumerate() {
                out[at + 2 * i..at + 2 * i + 2].copy_from_slice(&(n as u16).to_le_bytes());
            }
        }
        6 => {
            let (w, h) = [
                (2049, 2048), (2048, 2049), (4097, 1024), (1024, 4097),
                (8193, 512), (512, 8193), (65535, 65), (65, 65535),
            ][k];
            let frame = still(w, h, vec![k as u8; w * h], Clear::WhenFull);
            out = encode(&image(true, w, h, cube(), frame), rng, |c| c).0;
        }
        _ => {
            let count = MAX_FRAMES + [1, 2, 3, 4, 8, 16, 64, 1000][k];
            let mut g = image(true, 4, 3, cube(), still(4, 3, vec![0; 12], Clear::WhenFull));
            g.frames = (0..count).map(|_| still(4, 3, (0..12).map(|_| rng.below(256) as u8).collect(), Clear::WhenFull)).collect();
            out = encode(&g, rng, |c| c).0;
        }
    }
    assert_ne!(out, whole);
    out
}

pub fn generate(dir: &str) {
    let mut rng = Rng(0x4749_4638);
    let (mut packed, mut decoded, mut pixels) = (0, 0, 0);
    let write = |name: String, bytes: &[u8]| fs::write(format!("{dir}/{name}"), bytes).unwrap();
    for id in 0..VALID {
        let g = valid(&mut rng, id);
        let clears: usize = g.frames.iter().map(|f| {
            let reset = 1 << code_size(f.local.as_ref().unwrap_or(&g.global).len());
            frame_codes(&g, f).iter().filter(|c| c.value == reset).count()
        }).sum();
        let widest = g.frames.iter().flat_map(|f| frame_codes(&g, f)).map(|c| c.width).max().unwrap();
        let (file, expected) = (encode(&g, &mut rng, |c| c).0, raster(&g));
        let count = g.frames.len();
        println!("{id:2} {}x{} frames={count} bytes={} clears={clears} widest={widest}", g.w, g.h, file.len());
        packed += file.len();
        pixels += g.w * g.h * count;
        decoded += g.w * g.h * count * 4;
        write(format!("gif{id}"), &file);
        write(format!("rgba{id}"), &expected);
    }
    let g = base(&mut rng);
    write("base".into(), &encode(&g, &mut rng, |c| c).0);
    write("base.rgba".into(), &raster(&g));
    for id in 0..BAD {
        write(format!("bad{id}"), &bad(&mut rng, &g, id));
    }
    println!("total bytes={packed} pixels={pixels} rgba={decoded}");
}
