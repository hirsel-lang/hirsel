use httpdate::{fmt_http_date, parse_http_date};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

const COUNT: usize = 524_288;
const MIXED_COUNT: usize = 524_288;
const INVALID_COUNT: usize = 8_192;
const SEED: u64 = 0x4844_4154;

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let k: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h = [
        0x6a09e667u32,
        0xbb67ae85,
        0x3c6ef372,
        0xa54ff53a,
        0x510e527f,
        0x9b05688c,
        0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut buf = Vec::from(data);
    buf.push(0x80);
    while buf.len() % 64 != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());
    for block in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let a = w[i - 15];
            let b = w[i - 2];
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (dst, src) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *dst = dst.wrapping_add(src);
        }
    }
    let mut out = String::with_capacity(64);
    for x in h {
        out.push_str(&format!("{x:08x}"));
    }
    out
}

fn days_from_civil(mut y: i64, m: i64, d: i64) -> i64 {
    y -= (m <= 2) as i64;
    let era = if y >= 0 { y / 400 } else { (y - 399) / 400 };
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn stamp(y: i64, m: i64, d: i64, h: i64, min: i64, sec: i64) -> u64 {
    (days_from_civil(y, m, d) * 86400 + h * 3600 + min * 60 + sec) as u64
}

fn write_pack(path: &Path, items: &[Vec<u8>]) {
    let payload: usize = items.iter().map(Vec::len).sum();
    let mut raw = Vec::with_capacity(4 + 4 * items.len() + payload);
    raw.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        raw.extend_from_slice(&(item.len() as u32).to_le_bytes());
    }
    for item in items {
        raw.extend_from_slice(item);
    }
    fs::write(path, raw).unwrap();
}

fn imf(t: u64) -> Vec<u8> {
    fmt_http_date(UNIX_EPOCH + Duration::from_secs(t)).into_bytes()
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(SEED);
    let mut stamps = Vec::with_capacity(COUNT);
    let span = stamp(2100, 1, 1, 0, 0, 0);
    for i in 0..COUNT {
        let t = if i < 130 * 12 {
            let y = 1970 + (i / 12) as i64;
            let m = 1 + (i % 12) as i64;
            let d = if m == 2 && leap(y) { 29 } else { 1 };
            stamp(
                y,
                m,
                d,
                (i * 7 % 24) as i64,
                (i * 11 % 60) as i64,
                (i * 13 % 60) as i64,
            )
        } else {
            rng.next() % span
        };
        stamps.push(t);
    }
    let mut ts = Vec::with_capacity(COUNT * 8);
    for &t in &stamps {
        ts.extend_from_slice(&t.to_le_bytes());
    }
    fs::write(root.join("timestamps.bin"), &ts).unwrap();

    let mut imf_raw = Vec::with_capacity(COUNT * 29);
    for &t in &stamps {
        imf_raw.extend_from_slice(&imf(t));
    }
    fs::write(root.join("imf.bin"), &imf_raw).unwrap();

    let mut mixed = Vec::with_capacity(MIXED_COUNT);
    let mut mixed_ts = Vec::with_capacity(MIXED_COUNT);
    for i in 0..MIXED_COUNT {
        let t = stamps[i];
        let text = match i % 3 {
            0 => imf(t),
            1 => {
                let safe = stamp(
                    1971 + (i as i64 % 98),
                    1 + (i as i64 / 100 % 12),
                    1 + (i as i64 % 27),
                    8,
                    49,
                    37,
                );
                mixed_ts.push(safe);
                let date = fmt_http_date(UNIX_EPOCH + Duration::from_secs(safe));
                let day = &date[5..7];
                let mon = &date[8..11];
                let yy = &date[14..16];
                let full = match &date[0..3] {
                    "Mon" => "Monday",
                    "Tue" => "Tuesday",
                    "Wed" => "Wednesday",
                    "Thu" => "Thursday",
                    "Fri" => "Friday",
                    "Sat" => "Saturday",
                    _ => "Sunday",
                };
                format!("{full}, {}-{}-{} {} GMT", day, mon, yy, &date[17..25]).into_bytes()
            }
            _ => {
                let date = fmt_http_date(UNIX_EPOCH + Duration::from_secs(t));
                let day = &date[5..7];
                let day = if &day[0..1] == "0" {
                    format!(" {}", &day[1..2])
                } else {
                    day.to_string()
                };
                let full = &date[0..3];
                format!(
                    "{full} {} {} {} {}",
                    &date[8..11],
                    day,
                    &date[17..25],
                    &date[12..16]
                )
                .into_bytes()
            }
        };
        if i % 3 != 1 {
            mixed_ts.push(t);
        }
        mixed.push(text);
    }
    write_pack(&root.join("mixed.pack"), &mixed);
    let mut mixed_raw = Vec::with_capacity(MIXED_COUNT * 8);
    for t in mixed_ts {
        mixed_raw.extend_from_slice(&t.to_le_bytes());
    }
    fs::write(root.join("mixed.timestamps.bin"), mixed_raw).unwrap();

    let mut rfc = Vec::with_capacity(8192);
    let mut asc = Vec::with_capacity(8192);
    let mut rfc_ts = Vec::with_capacity(8192);
    let mut asc_ts = Vec::with_capacity(8192);
    for i in 0..8192 {
        let t = stamp(
            1971 + (i % 98) as i64,
            1 + (i / 100 % 12) as i64,
            1 + (i % 27) as i64,
            (i * 3 % 24) as i64,
            (i * 7 % 60) as i64,
            (i * 11 % 60) as i64,
        );
        let date = fmt_http_date(UNIX_EPOCH + Duration::from_secs(t));
        let full = match &date[0..3] {
            "Mon" => "Monday",
            "Tue" => "Tuesday",
            "Wed" => "Wednesday",
            "Thu" => "Thursday",
            "Fri" => "Friday",
            "Sat" => "Saturday",
            _ => "Sunday",
        };
        rfc_ts.push(t);
        rfc.push(
            format!(
                "{full}, {}-{}-{} {} GMT",
                &date[5..7],
                &date[8..11],
                &date[14..16],
                &date[17..25]
            )
            .into_bytes(),
        );
        let day = if &date[5..6] == "0" {
            format!(" {}", &date[6..7])
        } else {
            date[5..7].to_string()
        };
        asc_ts.push(t);
        asc.push(
            format!(
                "{} {} {} {} {}",
                &date[0..3],
                &date[8..11],
                day,
                &date[17..25],
                &date[12..16]
            )
            .into_bytes(),
        );
    }
    write_pack(&root.join("rfc850.pack"), &rfc);
    write_pack(&root.join("asctime.pack"), &asc);
    let mut rfc_raw = Vec::with_capacity(8192 * 8);
    for t in rfc_ts {
        rfc_raw.extend_from_slice(&t.to_le_bytes());
    }
    let mut asc_raw = Vec::with_capacity(8192 * 8);
    for t in asc_ts {
        asc_raw.extend_from_slice(&t.to_le_bytes());
    }
    fs::write(root.join("rfc850.timestamps.bin"), rfc_raw).unwrap();
    fs::write(root.join("asctime.timestamps.bin"), asc_raw).unwrap();

    let mut bad = Vec::with_capacity(INVALID_COUNT);
    for i in 0..INVALID_COUNT {
        let mut x = imf(stamps[i % COUNT]);
        match i % 6 {
            0 => {
                let day = match &x[0..3] {
                    b"Mon" => b"Tue",
                    b"Tue" => b"Wed",
                    b"Wed" => b"Thu",
                    b"Thu" => b"Fri",
                    b"Fri" => b"Sat",
                    b"Sat" => b"Sun",
                    _ => b"Mon",
                };
                x[0..3].copy_from_slice(day);
            }
            1 => x.copy_from_slice(b"Mon, 29 Feb 1999 00:00:00 GMT"),
            2 => x[8..11].copy_from_slice(b"Foo"),
            3 => x[0..3].copy_from_slice(b"Xun"),
            4 => x[26..29].copy_from_slice(b"UTC"),
            _ => x.truncate(20 + (i % 8)),
        }
        bad.push(x);
    }
    write_pack(&root.join("invalid.pack"), &bad);
}

struct Pack {
    raw: Vec<u8>,
    spans: Vec<(usize, usize)>,
}
impl Pack {
    fn load(path: &Path) -> Self {
        let raw = fs::read(path).unwrap();
        let n = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
        let mut spans = Vec::with_capacity(n);
        let mut off = 4 + 4 * n;
        for i in 0..n {
            let len = u32::from_le_bytes(raw[4 + i * 4..8 + i * 4].try_into().unwrap()) as usize;
            spans.push((off, off + len));
            off += len;
        }
        assert_eq!(off, raw.len());
        Self { raw, spans }
    }
    fn get(&self, i: usize) -> &[u8] {
        let (a, b) = self.spans[i];
        &self.raw[a..b]
    }
}
fn read_u64s(path: &Path) -> Vec<u64> {
    fs::read(path)
        .unwrap()
        .chunks_exact(8)
        .map(|x| u64::from_le_bytes(x.try_into().unwrap()))
        .collect()
}
fn append_u64(out: &mut Vec<u8>, x: u64) {
    out.extend_from_slice(&x.to_le_bytes());
}
fn timed(dir: Option<&Path>, f: impl FnOnce()) -> u128 {
    if let Some(d) = dir {
        let mut x = fs::OpenOptions::new()
            .write(true)
            .open(d.join("perf.ctl"))
            .unwrap();
        x.write_all(b"enable\n").unwrap();
        let mut a = [0u8; 5];
        fs::File::open(d.join("perf.ack"))
            .unwrap()
            .read_exact(&mut a)
            .unwrap();
    }
    let t = std::time::Instant::now();
    f();
    let n = t.elapsed().as_nanos();
    if let Some(d) = dir {
        let mut x = fs::OpenOptions::new()
            .write(true)
            .open(d.join("perf.ctl"))
            .unwrap();
        x.write_all(b"disable\n").unwrap();
        let mut a = [0u8; 5];
        fs::File::open(d.join("perf.ack"))
            .unwrap()
            .read_exact(&mut a)
            .unwrap();
    }
    n
}
fn parse_one(s: &[u8]) -> Option<u64> {
    std::str::from_utf8(s)
        .ok()
        .and_then(|x| parse_http_date(x).ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}
fn write_answer(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
}

fn check(root: &Path) {
    let stamps = read_u64s(&root.join("timestamps.bin"));
    assert_eq!(stamps.len(), COUNT);
    let imf_raw = fs::read(root.join("imf.bin")).unwrap();
    assert_eq!(imf_raw.len(), COUNT * 29);
    let mixed = Pack::load(&root.join("mixed.pack"));
    let rfc = Pack::load(&root.join("rfc850.pack"));
    let asc = Pack::load(&root.join("asctime.pack"));
    let bad = Pack::load(&root.join("invalid.pack"));
    assert_eq!(mixed.spans.len(), MIXED_COUNT);
    assert_eq!(rfc.spans.len(), 8192);
    assert_eq!(asc.spans.len(), 8192);
    assert_eq!(bad.spans.len(), INVALID_COUNT);
    let mut pimf = Vec::with_capacity(COUNT * 8);
    for i in 0..COUNT {
        append_u64(&mut pimf, parse_one(&imf_raw[i * 29..i * 29 + 29]).unwrap());
    }
    let mut pmix = Vec::with_capacity(MIXED_COUNT * 8);
    for i in 0..MIXED_COUNT {
        append_u64(&mut pmix, parse_one(mixed.get(i)).unwrap());
    }
    let mut prfc = Vec::with_capacity(8192 * 8);
    for i in 0..8192 {
        append_u64(&mut prfc, parse_one(rfc.get(i)).unwrap());
    }
    let mut pasc = Vec::with_capacity(8192 * 8);
    for i in 0..8192 {
        append_u64(&mut pasc, parse_one(asc.get(i)).unwrap());
    }
    let mut pformat = Vec::with_capacity(COUNT * 29);
    for &t in &stamps {
        pformat.extend_from_slice(&imf(t));
    }
    let mut invalid = Vec::with_capacity(INVALID_COUNT);
    for i in 0..INVALID_COUNT {
        invalid.push(parse_one(bad.get(i)).is_some() as u8);
    }
    for (i, t) in stamps.iter().enumerate() {
        assert_eq!(
            u64::from_le_bytes(pimf[i * 8..i * 8 + 8].try_into().unwrap()),
            *t
        );
        assert_eq!(&pformat[i * 29..i * 29 + 29], &imf(*t));
    }
    assert!(invalid.iter().all(|x| *x == 0));
    write_answer(&root.join("peer.parse-imf"), &pimf);
    write_answer(&root.join("peer.parse-mixed"), &pmix);
    write_answer(&root.join("peer.parse-rfc850"), &prfc);
    write_answer(&root.join("peer.parse-asctime"), &pasc);
    write_answer(&root.join("peer.format-imf"), &pformat);
    write_answer(&root.join("peer.invalid.status"), &invalid);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let root = Path::new(&a[1]);
    let row = a[2].as_str();
    if row == "generate" {
        generate(root);
        return;
    }
    if row == "check" {
        check(root);
        return;
    }
    let dir = a
        .get(3)
        .map(PathBuf::from)
        .filter(|x| x.join("perf.ctl").exists());
    let stamps = read_u64s(&root.join("timestamps.bin"));
    let imf_raw = fs::read(root.join("imf.bin")).unwrap();
    let mixed = Pack::load(&root.join("mixed.pack"));
    let mut sink = Vec::with_capacity(COUNT * 29);
    let (units, ns) = match row {
        "parse-imf" => {
            let mut out = Vec::with_capacity(COUNT * 8);
            let n = timed(dir.as_deref(), || {
                for i in 0..COUNT {
                    append_u64(&mut out, parse_one(&imf_raw[i * 29..i * 29 + 29]).unwrap());
                }
            });
            sink = out;
            (COUNT, n)
        }
        "parse-mixed" => {
            let mut out = Vec::with_capacity(MIXED_COUNT * 8);
            let n = timed(dir.as_deref(), || {
                for i in 0..MIXED_COUNT {
                    append_u64(&mut out, parse_one(mixed.get(i)).unwrap());
                }
            });
            sink = out;
            (MIXED_COUNT, n)
        }
        "format-imf" => {
            let n = timed(dir.as_deref(), || {
                for &t in &stamps {
                    sink.extend_from_slice(
                        fmt_http_date(UNIX_EPOCH + Duration::from_secs(t)).as_bytes(),
                    );
                }
            });
            (COUNT, n)
        }
        _ => panic!("unknown row"),
    };
    println!(
        "{{\"op\":\"{}\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
        row,
        units,
        sha256_hex(&sink),
        ns
    );
}
