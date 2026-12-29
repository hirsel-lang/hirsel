//! Writes the units and, beside each, the fields it was written from. Nothing
//! here parses H.264, so `*.want` does not depend on either parser.
//! No row reads far into a slice or an RTP payload, so those are shorter than on a
//! wire: a file then fits a 2 MiB L2, as a packet just received would.
use std::fs;

pub const FIELDS: usize = 9;
type Want = [u64; FIELDS];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    /// Uniform over lo..=hi.
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }
    fn one_in(&mut self, n: u64) -> bool {
        self.next() % n == 0
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.next() as usize % from.len()]
    }
}

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    len: usize,
}
impl Bits {
    fn u(&mut self, width: u32, value: u64) {
        for i in (0..width).rev() {
            if self.len % 8 == 0 {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= ((value >> i & 1) as u8) << (7 - self.len % 8);
            self.len += 1;
        }
    }
    fn flag(&mut self, on: bool) -> bool {
        self.u(1, on as u64);
        on
    }
    /// H.264 9.1.
    fn ue(&mut self, value: u64) {
        let width = 64 - (value + 1).leading_zeros();
        self.u(width - 1, 0);
        self.u(width, value + 1);
    }
    /// H.264 9.1.1.
    fn se(&mut self, value: i64) {
        self.ue(if value > 0 { 2 * value - 1 } else { -2 * value } as u64);
    }
    fn stop(&mut self) {
        self.u(1, 1);
    }
}

/// H.264 7.3.1: a 3 goes before any byte up to 3 that follows two zero bytes.
fn nal(header: u8, rbsp: &[u8]) -> Vec<u8> {
    let mut out = vec![header];
    let mut zeros = 0;
    for &b in rbsp {
        if zeros == 2 && b <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
    out
}

#[derive(Default)]
struct File {
    raw: Vec<u8>,
    want: Vec<u8>,
}
impl File {
    fn push(&mut self, aux: usize, unit: &[u8], want: Want) {
        self.raw.extend((unit.len() as u16).to_le_bytes());
        self.raw.extend((aux as u16).to_le_bytes());
        self.raw.extend(unit);
        for v in want {
            self.want.extend(v.to_le_bytes());
        }
    }
    fn save(&self, name: &str) {
        fs::write(format!("{name}.bin"), &self.raw).unwrap();
        fs::write(format!("{name}.want"), &self.want).unwrap();
    }
}

/// Table A-1: level_idc, MaxFS and MaxDpbMbs.
const LEVELS: [(u64, u64, u64); 17] = [
    (10, 99, 396),
    (11, 396, 900),
    (12, 396, 2376),
    (20, 396, 2376),
    (21, 792, 4752),
    (22, 1620, 8100),
    (30, 1620, 8100),
    (31, 3600, 18000),
    (32, 5120, 20480),
    (40, 8192, 32768),
    (41, 8192, 32768),
    (42, 8704, 34816),
    (50, 22080, 110400),
    (51, 36864, 184320),
    (52, 36864, 184320),
    (60, 139264, 696320),
    (62, 139264, 696320),
];
/// Macroblocks across and down, with the luma rows a camera or encoder crops.
const SIZES: [(u64, u64, u64); 11] = [
    (11, 9, 0),
    (20, 12, 12),
    (20, 15, 0),
    (22, 18, 0),
    (40, 23, 8),
    (40, 30, 0),
    (60, 34, 4),
    (80, 45, 0),
    (120, 68, 8),
    (160, 90, 0),
    (240, 135, 0),
];

struct Sps {
    want: Want,
    id: u64,
    extended: bool,
    chroma: u64,
    depth: i64,
    across: u64,
    map_units: u64,
}

/// What to break. Every fault lands in a field that both parsers must read.
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    Id,
    FrameNum,
    Crop,
    Size,
}

fn scaling(r: &mut Rng, b: &mut Bits, lists: usize) {
    for i in 0..lists {
        if !b.flag(r.one_in(2)) {
            continue;
        }
        let mut last = 8i64;
        for _ in 0..if i < 6 { 16 } else { 64 } {
            // Zero ends the list: the rest repeats, or the default list applies.
            let next = if r.one_in(24) { 0 } else { (last + r.range(-6, 9)).clamp(1, 255) };
            let mut delta = next - last;
            if delta < -128 {
                delta += 256;
            }
            b.se(delta);
            if next == 0 {
                break;
            }
            last = next;
        }
    }
}

fn hrd(r: &mut Rng, b: &mut Bits) {
    let count = r.range(1, 3) as u64;
    b.ue(count - 1);
    b.u(4, r.range(0, 6) as u64);
    b.u(4, r.range(0, 6) as u64);
    for _ in 0..count {
        b.ue(r.range(100, 400_000) as u64);
        b.ue(r.range(100, 400_000) as u64);
        b.flag(r.one_in(2));
    }
    for _ in 0..4 {
        b.u(5, r.range(0, 31) as u64);
    }
}

/// H.264 7.3.2.1.1 and E.1.1. Returns the bits up to vui_parameters_present_flag.
fn sps(r: &mut Rng, fault: Fault, b: &mut Bits, timing: bool) -> (Sps, usize) {
    // Three in eight resemble WebRTC senders and three x264; the rest mix every field.
    let kind = r.range(0, 7);
    let (webrtc, wild) = (kind < 3, kind >= 6);
    let profile = if webrtc {
        66
    } else if wild {
        r.pick(&[66, 77, 88, 100, 110, 122, 244, 44])
    } else {
        r.pick(&[77, 100, 100, 100])
    };
    let extended = matches!(profile, 100 | 110 | 122 | 244 | 44);
    let constraints = match profile {
        66 => r.pick(&[0xc0, 0xe0, 0x80]),
        77 => 0x40,
        _ => 0,
    };
    let (across, mut down, mut hidden) = if wild {
        (r.range(4, 130) as u64, r.range(4, 90) as u64, 0)
    } else {
        r.pick(&SIZES)
    };
    let fields = wild && r.one_in(3);
    if fields {
        down += down % 2;
    }
    let fit: Vec<_> = LEVELS.iter().filter(|l| l.1 >= across * down).take(4).collect();
    let &(level, _, dpb) = r.pick(&fit);
    let id = if webrtc || r.one_in(2) { 0 } else { r.range(0, 31) as u64 };
    b.u(8, profile);
    b.u(8, constraints);
    b.u(8, level);
    b.ue(if fault == Fault::Id { r.range(32, 5000) as u64 } else { id });
    let (mut chroma, mut separate, mut depth) = (1, false, 0);
    if extended {
        if wild {
            chroma = r.range(0, 3) as u64;
            depth = r.range(0, 6);
        }
        b.ue(chroma);
        if chroma == 3 {
            separate = b.flag(r.one_in(4));
        }
        b.ue(depth as u64);
        let chroma_depth = if wild { r.range(0, 6) } else { 0 };
        b.ue(chroma_depth as u64);
        b.flag(false);
        if b.flag(wild && r.one_in(2)) {
            scaling(r, b, if chroma == 3 { 12 } else { 8 });
        }
        // The progressive 8-bit 4:2:0 answer needs both depths.
        depth |= chroma_depth << 8;
    }
    b.ue(if fault == Fault::FrameNum { 13 + r.range(0, 99) } else { r.range(0, 12) } as u64);
    let order = if webrtc { r.pick(&[0, 2]) } else if wild { r.range(0, 2) as u64 } else { 0 };
    b.ue(order);
    if order == 0 {
        b.ue(r.range(0, 12) as u64);
    } else if order == 1 {
        b.flag(r.one_in(2));
        b.se(r.range(-70000, 70000));
        b.se(r.range(-9, 9));
        let count = r.range(0, 8);
        b.ue(count as u64);
        for _ in 0..count {
            b.se(r.range(-300, 300));
        }
    }
    let frames = (dpb / (across * down)).clamp(1, 16);
    let refs = r.range(1, frames as i64) as u64;
    b.ue(refs);
    b.flag(r.one_in(8));
    let factor = 1 + fields as u64;
    b.ue(if fault == Fault::Size { 139_264 / down + r.range(0, 999) as u64 } else { across - 1 });
    b.ue(down / factor - 1);
    if !b.flag(!fields) {
        b.flag(r.one_in(2));
    }
    b.flag(true);
    let array = if separate { 0 } else { chroma };
    let unit_x = if array == 1 || array == 2 { 2 } else { 1 };
    let unit_y = if array == 1 { 2 } else { 1 } * factor;
    let (mut width, mut height) = (across * 16, down * 16);
    let mut crop = [0u64; 4];
    if wild && r.one_in(2) {
        crop = [0; 4].map(|_| r.range(0, 6) as u64);
    } else {
        hidden /= unit_y;
        crop[3] = hidden;
    }
    if fault == Fault::Crop {
        crop[r.range(0, 1) as usize] = width / unit_x + 1;
    }
    if b.flag(crop != [0; 4]) {
        for c in crop {
            b.ue(c);
        }
        width = width.saturating_sub((crop[0] + crop[1]) * unit_x);
        height -= (crop[2] + crop[3]) * unit_y;
    }
    let vui = b.flag(timing || !webrtc || r.one_in(2));
    let mandatory = b.len;
    if vui {
        if b.flag(!webrtc && r.one_in(2)) {
            let aspect = r.pick(&[1, 1, 1, 2, 4, 14, 255]);
            b.u(8, aspect);
            if aspect == 255 {
                b.u(16, r.range(1, 2000) as u64);
                b.u(16, r.range(1, 2000) as u64);
            }
        }
        if b.flag(wild && r.one_in(4)) {
            b.flag(r.one_in(2));
        }
        if b.flag(r.one_in(2)) {
            b.u(3, 5);
            b.flag(r.one_in(4));
            if b.flag(r.one_in(2)) {
                for _ in 0..3 {
                    b.u(8, r.pick(&[1, 5, 6, 9]));
                }
            }
        }
        if b.flag(!webrtc && r.one_in(4)) {
            b.ue(r.range(0, 5) as u64);
            b.ue(r.range(0, 5) as u64);
        }
        if b.flag(timing || !webrtc) {
            let (tick, scale) = r.pick(&[(1, 50), (1, 60), (1, 120), (1001, 60000), (1001, 48000)]);
            b.u(32, tick);
            b.u(32, scale);
            b.flag(r.one_in(2));
        }
        let nal = b.flag(!webrtc && r.one_in(4));
        if nal {
            hrd(r, b);
        }
        let vcl = b.flag(wild && r.one_in(4));
        if vcl {
            hrd(r, b);
        }
        if nal || vcl {
            b.flag(r.one_in(2));
        }
        b.flag(r.one_in(4));
        if b.flag(!r.one_in(4)) {
            b.flag(true);
            for hi in [2, 1, 16, 16] {
                b.ue(r.range(0, hi) as u64);
            }
            let buffering = r.range(refs as i64, frames as i64);
            b.ue(r.range(0, buffering) as u64);
            b.ue(buffering as u64);
        }
    }
    b.stop();
    let plain = !fields && chroma == 1 && depth == 0;
    let want =
        [0, id, profile, constraints, level, width, height, (across * 16) << 32 | down * 16, plain as u64];
    let map_units = across * down / factor;
    (Sps { want, id, extended, chroma, depth: depth & 255, across, map_units }, mandatory)
}

/// H.264 7.3.2.2. Returns the bits up to redundant_pic_cnt_present_flag.
fn pps(r: &mut Rng, s: &Sps, names: u64, bad_qp: bool, b: &mut Bits) -> (Want, usize) {
    let id = if r.one_in(4) { r.range(0, 255) } else { r.range(0, 3) } as u64;
    b.ue(id);
    b.ue(names);
    let entropy = b.flag(r.one_in(2));
    let order = b.flag(r.one_in(8));
    let last = s.map_units as i64 - 1;
    let map = if !r.one_in(16) {
        b.ue(0);
        7
    } else if s.map_units <= 400 && r.one_in(4) {
        6
    } else {
        r.range(0, 5)
    };
    if map < 7 {
        let groups = if (3..6).contains(&map) { 2 } else { r.range(2, 8) };
        b.ue(groups as u64 - 1);
        b.ue(map as u64);
        match map {
            0 => (0..groups).for_each(|_| b.ue(r.range(0, last) as u64)),
            2 => {
                for _ in 1..groups {
                    let w = s.across as i64;
                    let (x, y) = (r.range(0, w - 1), r.range(0, last / w));
                    b.ue((y * w + x) as u64);
                    b.ue((r.range(y, last / w) * w + r.range(x, w - 1)) as u64);
                }
            }
            3..=5 => {
                b.flag(r.one_in(2));
                b.ue(r.range(0, last) as u64);
            }
            6 => {
                b.ue(last as u64);
                let width = if groups <= 2 { 1 } else if groups <= 4 { 2 } else { 3 };
                (0..=last).for_each(|_| b.u(width, r.range(0, groups - 1) as u64));
            }
            _ => {}
        }
    }
    b.ue(r.range(0, 4) as u64);
    b.ue(r.range(0, 4) as u64);
    b.flag(r.one_in(2));
    b.u(2, r.range(0, 2) as u64);
    let qp = if r.one_in(4) { r.range(-26 - 6 * s.depth, 25) } else { r.range(-6, 6) };
    b.se(if bad_qp { r.pick(&[26, 40, -90, 700]) } else { qp });
    b.se(if r.one_in(4) { r.range(-26, 25) } else { 0 });
    b.se(r.pick(&[0, 0, -2, 2, -12, 12]));
    b.flag(true);
    b.flag(r.one_in(8));
    b.flag(r.one_in(16));
    let mandatory = b.len;
    let mut transform = false;
    if s.extended && !r.one_in(4) {
        transform = b.flag(!r.one_in(4));
        if b.flag(r.one_in(8)) {
            let wide = if s.chroma == 3 { 6 } else { 2 };
            scaling(r, b, 6 + if transform { wide } else { 0 });
        }
        b.se(r.range(-12, 12));
    }
    b.stop();
    ([0, id, s.id, entropy as u64, transform as u64, order as u64, 0, 0, 0], mandatory)
}

fn random(r: &mut Rng, len: i64) -> Vec<u8> {
    (0..len).map(|_| r.next() as u8).collect()
}

/// A prefix that ends before the last mandatory field.
fn cut(r: &mut Rng, header: u8, b: &Bits, mandatory: usize) -> Vec<u8> {
    let part = &b.bytes[..r.range(0, (mandatory as i64 - 1) / 8) as usize];
    let mut unit = nal(header, part);
    if part.ends_with(&[0, 0]) && r.one_in(2) {
        unit.push(3);
    }
    unit
}

fn refused(code: u64) -> Want {
    let mut want = [0; FIELDS];
    want[0] = code;
    want
}

const TRUNCATED: u64 = 1;
const INVALID_NAL: u64 = 2;
const INVALID_RBSP: u64 = 3;
const UNSUPPORTED: u64 = 4;
const WRONG_SET: u64 = 5;

fn rtp(r: &mut Rng, out: &mut File) {
    let nri = r.range(0, 3) as u8;
    let mut p;
    let mut want = [0; FIELDS];
    match r.range(0, 31) {
        // Single NAL unit packet.
        0..=7 => {
            let kind = r.pick(&[1, 1, 1, 5, 6, 7, 8]);
            let len = r.range(1, 400);
            p = random(r, len);
            p.insert(0, nri << 5 | kind);
            want[1..5].copy_from_slice(&[1, kind as u64, nri as u64, (kind == 5) as u64]);
        }
        // STAP-A: usually a parameter-set pair, with an IDR slice or an SEI after it.
        8..=11 => {
            let mut kinds = vec![7u8, 8];
            (0..r.range(0, 3)).for_each(|_| kinds.push(r.pick(&[5, 6, 1])));
            p = vec![nri << 5 | 24];
            for (i, &k) in kinds.iter().enumerate() {
                let len = r.range(0, if k == 5 || k == 1 { 120 } else { 24 });
                p.extend((len as u16 + 1).to_be_bytes());
                // The packet carries the highest NRI of its units.
                p.push(if i == 0 { nri } else { r.range(0, nri as i64) as u8 } << 5 | k);
                p.extend(random(r, len));
                want[5] += 1;
                want[6] += p.len() as u64;
            }
            want[1] = 2;
            want[4] = kinds.contains(&5) as u64;
        }
        // FU-A.
        12..=29 => {
            let kind = r.pick(&[1, 5]);
            let edge = r.pick(&[0, 0, 0, 0, 0x80, 0x40]);
            let len = r.range(60, 440);
            p = random(r, len);
            p.splice(0..0, [nri << 5 | 28, edge | kind]);
            want[1..8].copy_from_slice(&[
                3,
                kind as u64,
                nri as u64,
                (kind == 5) as u64,
                (edge == 0x80) as u64,
                (edge == 0x40) as u64,
                (nri << 5 | kind) as u64,
            ]);
        }
        _ => {
            let bad = |r: &mut Rng, head: &[u8], code| {
                let len = r.range(2, 60);
                let mut p = head.to_vec();
                p.extend(random(r, len));
                (p, code)
            };
            let (bytes, code) = match r.range(0, 7) {
                0 => bad(r, &[0x80 | nri << 5 | 1], INVALID_NAL),
                1 => bad(r, &[nri << 5], INVALID_NAL),
                2 => {
                    let kind = r.pick(&[25, 26, 27, 29, 30, 31]);
                    bad(r, &[nri << 5 | kind], UNSUPPORTED)
                }
                3 => bad(r, &[nri << 5 | 28, 0xc1], INVALID_NAL),
                4 => (vec![nri << 5 | 28], TRUNCATED),
                5 => bad(r, &[nri << 5 | 24, 0, 0], INVALID_NAL),
                6 => bad(r, &[nri << 5 | 24, 4, 0, nri << 5 | 5], TRUNCATED),
                // The unit's NRI is not the packet's.
                _ => (vec![nri << 5 | 24, 0, 2, (nri ^ 1) << 5 | 5, 9], INVALID_NAL),
            };
            p = bytes;
            want = refused(code);
        }
    }
    out.push(0, &p, want);
}

pub fn generate() {
    let r = &mut Rng(0x48323634);
    let (mut good, mut sets) = (File::default(), vec![]);
    for i in 0..8192 {
        let mut b = Bits::default();
        let (s, _) = sps(r, Fault::None, &mut b, false);
        let mut unit = nal(0x67, &b.bytes);
        if r.one_in(8) {
            // trailing_zero_8bits, as Chromium sends it.
            unit.push(0);
        }
        good.push(i, &unit, s.want);
        sets.push(s);
    }
    good.save("sps");

    let mut pictures = File::default();
    for i in 0..8192 {
        let mut b = Bits::default();
        let (want, _) = pps(r, &sets[i], sets[i].id, false, &mut b);
        pictures.push(i, &nal(0x68, &b.bytes), want);
    }
    pictures.save("pps");

    let mut slices = File::default();
    for _ in 0..4096 {
        let first = if r.one_in(2) { 0 } else { r.range(0, 8159) } as u64;
        let id = if r.one_in(8) { r.range(0, 255) } else { r.range(0, 3) } as u64;
        let mut b = Bits::default();
        b.ue(first);
        b.ue(r.range(0, 9) as u64);
        b.ue(id);
        let len = r.range(16, 480);
        for v in random(r, len) {
            b.u(8, v as u64);
        }
        b.stop();
        slices.push(0, &nal(r.pick(&[0x65, 0x61, 0x41, 0x01]), &b.bytes), [0, first, id, 0, 0, 0, 0, 0, 0]);
    }
    slices.save("slice");

    let mut packets = File::default();
    (0..4096).for_each(|_| rtp(r, &mut packets));
    packets.save("rtp");

    let mut bad = File::default();
    for n in 0..12 * 512 {
        let i = r.range(0, 8191) as usize;
        let s = &sets[i];
        let mut b = Bits::default();
        let (unit, code) = match n % 12 {
            0 => {
                let m = sps(r, Fault::None, &mut b, false).1;
                (cut(r, 0x67, &b, m), TRUNCATED)
            }
            1 => {
                let m = pps(r, s, s.id, false, &mut b).1;
                (cut(r, 0x68, &b, m), TRUNCATED)
            }
            2 | 3 => {
                // num_units_in_tick usually leaves an escape to break.
                let (mut unit, at) = loop {
                    b = Bits::default();
                    sps(r, Fault::None, &mut b, true);
                    let unit = nal(0x67, &b.bytes);
                    if let Some(at) = unit.windows(3).position(|w| w == [0, 0, 3]) {
                        break (unit, at);
                    }
                };
                if n % 12 == 2 {
                    unit[at + 2] = r.range(0, 2) as u8;
                } else {
                    unit[at + 3] = r.range(4, 255) as u8;
                }
                (unit, INVALID_RBSP)
            }
            f @ 4..=7 => {
                let fault = [Fault::Id, Fault::FrameNum, Fault::Crop, Fault::Size][f - 4];
                sps(r, fault, &mut b, false);
                (nal(0x67, &b.bytes), INVALID_RBSP)
            }
            8 => {
                pps(r, s, s.id, true, &mut b);
                (nal(0x68, &b.bytes), INVALID_RBSP)
            }
            9 => {
                let other = (s.id + r.range(1, 31) as u64) % 32;
                pps(r, s, other, false, &mut b);
                (nal(0x68, &b.bytes), WRONG_SET)
            }
            10 => {
                // Another byte after rbsp_trailing_bits.
                sps(r, Fault::None, &mut b, false);
                b.bytes.push(0x80);
                (nal(0x67, &b.bytes), INVALID_RBSP)
            }
            _ => {
                sps(r, Fault::None, &mut b, false);
                (nal(0xe7, &b.bytes), INVALID_NAL)
            }
        };
        // The refuse row reads the low 5 header bits to choose the parser.
        bad.push(i, &unit, refused(code));
    }
    bad.save("refuse");
}
