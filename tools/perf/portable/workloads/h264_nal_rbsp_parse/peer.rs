mod corpus;

use corpus::FIELDS;
use h264_reader::{
    nal::{pps::PicParameterSet, sps::ChromaFormat, sps::FrameMbsFlags, sps::SeqParameterSet, Nal, RefNal, UnitType},
    rbsp::{BitRead, BitReader, ByteReader},
    Context,
};
use std::{
    fs::{self, File},
    hint::black_box,
    io::{Read, Write},
    path::Path,
    time::Instant,
};

type Fields = [u64; FIELDS];

fn read_sps(unit: &[u8]) -> Option<SeqParameterSet> {
    let nal = RefNal::new(unit, &[], true);
    if nal.header().ok()?.nal_unit_type() != UnitType::SeqParameterSet {
        return None;
    }
    SeqParameterSet::from_bits(nal.rbsp_bits()).ok()
}

/// The fields `h264.sequence` and `h264.coded_format` return.
fn sps(unit: &[u8]) -> Option<Fields> {
    let s = black_box(read_sps(unit))?;
    let (width, height) = s.pixel_dimensions().ok()?;
    let progressive = s.frame_mbs_flags == FrameMbsFlags::Frames;
    let across = s.pic_width_in_mbs() as u64 * 16;
    let down = s.pic_height_in_map_units() as u64 * if progressive { 16 } else { 32 };
    let c = &s.chroma_info;
    let plain = progressive
        && c.chroma_format == ChromaFormat::YUV420
        && c.bit_depth_luma_minus8 == 0
        && c.bit_depth_chroma_minus8 == 0;
    Some([
        0,
        s.id().id() as u64,
        u8::from(s.profile_idc) as u64,
        u8::from(s.constraint_flags) as u64,
        s.level_idc as u64,
        width as u64,
        height as u64,
        across << 32 | down,
        plain as u64,
    ])
}

fn pps(ctx: &Context, unit: &[u8]) -> Option<Fields> {
    let nal = RefNal::new(unit, &[], true);
    if nal.header().ok()?.nal_unit_type() != UnitType::PicParameterSet {
        return None;
    }
    let p = black_box(PicParameterSet::from_bits(ctx, nal.rbsp_bits()).ok()?);
    Some([
        0,
        p.pic_parameter_set_id.id() as u64,
        p.seq_parameter_set_id.id() as u64,
        p.entropy_coding_mode_flag as u64,
        p.extension.as_ref().is_some_and(|e| e.transform_8x8_mode_flag) as u64,
        p.bottom_field_pic_order_in_frame_present_flag as u64,
        0,
        0,
        0,
    ])
}

/// The three codes `h264.slice_start` reads. `SliceHeader::from_bits` reads the
/// whole header, which is more work than the row measures.
fn slice(unit: &[u8]) -> Option<Fields> {
    let mut r = BitReader::new(ByteReader::skipping_h264_header(unit));
    let first = r.read_ue("first_mb_in_slice").ok()?;
    if r.read_ue("slice_type").ok()? > 9 {
        return None;
    }
    let id = r.read_ue("pic_parameter_set_id").ok()?;
    (id <= 255).then_some([0, first as u64, id as u64, 0, 0, 0, 0, 0, 0])
}

/// RFC 6184 payload headers. h264-reader has no RTP parser, so this row's
/// reference is this function.
fn rtp(p: &[u8]) -> Result<Fields, u64> {
    let unit = |header: u8| -> Result<(u64, u64, u64), u64> {
        let kind = header & 31;
        if header & 0x80 != 0 || kind == 0 || kind >= 24 {
            return Err(2);
        }
        Ok((kind as u64, (header >> 5) as u64, (kind == 5) as u64))
    };
    let &header = p.first().ok_or(1u64)?;
    if header & 0x80 != 0 {
        return Err(2);
    }
    match header & 31 {
        28 => {
            let &fu = p.get(1).ok_or(1u64)?;
            if fu & 0xc0 == 0xc0 {
                return Err(2);
            }
            let whole = header & 0x60 | fu & 31;
            let (kind, reference, idr) = unit(whole)?;
            Ok([0, 3, kind, reference, idr, (fu >> 7) as u64, (fu >> 6 & 1) as u64, whole as u64, 0])
        }
        24 => {
            let mut at = 1;
            let (mut idr, mut highest, mut count, mut ends) = (0, 0, 0, 0);
            if p.len() == 1 {
                return Err(1);
            }
            while at < p.len() {
                let size = p.get(at..at + 2).ok_or(1u64)?;
                let size = u16::from_be_bytes([size[0], size[1]]) as usize;
                if size == 0 {
                    return Err(2);
                }
                let body = p.get(at + 2..at + 2 + size).ok_or(1u64)?;
                let u = unit(body[0])?;
                idr |= u.2;
                highest = highest.max(u.1);
                at += 2 + size;
                count += 1;
                ends += at as u64;
            }
            if highest != (header >> 5) as u64 {
                return Err(2);
            }
            Ok([0, 2, 0, 0, idr, count, ends, 0, 0])
        }
        25..=31 => Err(4),
        _ => {
            let (kind, reference, idr) = unit(header)?;
            Ok([0, 1, kind, reference, idr, 0, 0, 0, 0])
        }
    }
}

fn records(raw: &[u8]) -> Vec<(usize, &[u8])> {
    let mut out = vec![];
    let mut at = 0;
    while at < raw.len() {
        let half = |i| u16::from_le_bytes([raw[i], raw[i + 1]]) as usize;
        out.push((half(at + 2), &raw[at + 4..at + 4 + half(at)]));
        at += 4 + half(at);
    }
    out
}

fn contexts(dir: &Path) -> Vec<Context> {
    let raw = fs::read(dir.join("sps.bin")).unwrap();
    let one = |&(_, unit): &(usize, &[u8])| {
        let mut ctx = Context::new();
        ctx.put_seq_param_set(read_sps(unit).unwrap());
        ctx
    };
    records(&raw).iter().map(one).collect()
}

fn parse(row: &str, ctx: &[Context], aux: usize, unit: &[u8]) -> Fields {
    let refused = |code| {
        let mut out = [0; FIELDS];
        out[0] = code;
        out
    };
    match row {
        "sps" => sps(unit).unwrap(),
        "pps" => pps(&ctx[aux], unit).unwrap(),
        "slice" => slice(unit).unwrap(),
        "rtp" => rtp(unit).unwrap_or_else(refused),
        _ => {
            let accepted = if unit[0] & 31 == 8 { pps(&ctx[aux], unit) } else { sps(unit) };
            assert!(accepted.is_none());
            refused(1)
        }
    }
}

fn check() {
    let ctx = contexts(Path::new("."));
    for row in ["sps", "pps", "slice", "rtp", "refuse"] {
        let raw = fs::read(format!("{row}.bin")).unwrap();
        let want = fs::read(format!("{row}.want")).unwrap();
        let units = records(&raw);
        assert_eq!(want.len(), units.len() * FIELDS * 8);
        for (i, &(aux, unit)) in units.iter().enumerate() {
            let got = parse(row, &ctx, aux, unit);
            let want: Vec<u64> = want[i * FIELDS * 8..][..FIELDS * 8]
                .chunks(8)
                .map(|b| u64::from_le_bytes(b.try_into().unwrap()))
                .collect();
            if row == "refuse" {
                // h264-reader names its errors differently; both must refuse.
                assert!(want[0] != 0);
            } else {
                assert_eq!(got[..], want, "{row} {i} {unit:02x?}");
            }
        }
        println!("{row} units={} bytes={}", units.len(), raw.len() - 4 * units.len());
    }
}

fn toggle(dir: &str, command: &[u8]) {
    let ctl = Path::new(dir).join("perf.ctl");
    if !ctl.exists() {
        return;
    }
    File::options().write(true).open(ctl).unwrap().write_all(command).unwrap();
    let mut ack = [0; 5];
    File::open(Path::new(dir).join("perf.ack")).unwrap().read_exact(&mut ack).unwrap();
    assert_eq!(&ack, b"ack\n\0");
}

/// Sums what the row returned, so that no field goes unused.
fn digest(v: &Fields) -> u64 {
    v.iter().zip(1u64..).fold(0, |sum, (f, k)| sum.wrapping_add(f.wrapping_mul(k)))
}

fn main() {
    let a: Vec<_> = std::env::args().collect();
    match a[1].as_str() {
        "generate" => return corpus::generate(),
        "check" => return check(),
        _ => (),
    }
    let (dir, row, passes) = (Path::new(&a[1]), a[2].as_str(), a[3].parse::<usize>().unwrap());
    let raw = fs::read(dir.join(format!("{row}.bin"))).unwrap();
    let units = records(&raw);
    let ctx = if row == "pps" || row == "refuse" { contexts(dir) } else { vec![] };
    let fifos = a.get(4).map_or("", |s| s.as_str());
    let mut sum = 0u64;
    macro_rules! run {
        ($f:expr) => {
            for _ in 0..passes {
                for &(aux, unit) in &units {
                    sum = sum.wrapping_add($f(aux, black_box(unit)));
                }
            }
        };
    }
    toggle(fifos, b"enable\n");
    let start = Instant::now();
    match row {
        "sps" => run!(|_, u| digest(&sps(u).unwrap())),
        "pps" => run!(|i: usize, u| digest(&pps(&ctx[i], u).unwrap())),
        "slice" => run!(|_, u| digest(&slice(u).unwrap())),
        "rtp" => run!(|_, u| rtp(u).map_or_else(|code| code, |v| digest(&v))),
        "refuse" => run!(|i: usize, u: &[u8]| {
            let v = if u[0] & 31 == 8 { pps(&ctx[i], u) } else { sps(u) };
            v.is_none() as u64
        }),
        _ => panic!("unknown row"),
    }
    let ns = start.elapsed().as_nanos();
    toggle(fifos, b"disable\n");
    let bytes = (raw.len() - 4 * units.len()) * passes;
    println!(
        r#"{{"op":"{row}","units":{},"bytes":{bytes},"digest":{sum},"kernel_ns":{ns}}}"#,
        units.len() * passes
    );
}
