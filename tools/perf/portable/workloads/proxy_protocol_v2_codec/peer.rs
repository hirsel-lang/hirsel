use std::convert::TryInto;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use ppp::v1::{Addresses as V1Addresses, Header as V1Header};
use ppp::v2::{
    Addresses as V2Addresses, Builder, Header as V2Header, Protocol, Unix, WriteToHeader, Writer,
};

const SIG: &[u8] = b"\r\n\r\n\0\r\nQUIT\n";
const MAX_HEADER_LEN: usize = 536;
const MAX_TLVS: usize = 64;
const MAX_TLV_VALUE_LEN: usize = 536;
const MAX_UNIQUE_ID_LEN: usize = 128;

const V2_DIGEST: &str = "2a5cacf8b1b75d72fff2de3f86aa6a7f8c0191e1a8764feaab0321f6c88713a4";
const V1_DIGEST: &str = "14d8e0060815764bb1cdc4ec68d6da9d975c6a891976658356c8fc23346927ec";
const NEG_DIGEST: &str = "dc78ef1f27b612d8de8cf8cb512fd737dd8fe1b2158db565a781aec4a13876de";

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn header_crc32c(header: &[u8], crc_val_off: usize) -> u32 {
    let c0 = crc32c::crc32c(&header[..crc_val_off]);
    let c1 = crc32c::crc32c_append(c0, &[0u8; 4]);
    crc32c::crc32c_append(c1, &header[crc_val_off + 4..])
}

fn tlv(kind: u8, v: &[u8], o: &mut Vec<u8>) {
    o.push(kind);
    o.extend_from_slice(&(v.len() as u16).to_be_bytes());
    o.extend_from_slice(v);
}

fn v2_addr(kind: u8, seed: u64) -> Vec<u8> {
    let mut o = Vec::from(SIG);
    o.extend_from_slice(&[0x21, kind, 0, 0]);
    match kind {
        0x11 | 0x12 => {
            for j in 0..4 {
                o.push((seed >> (j * 8)) as u8);
            }
            for j in 0..4 {
                o.push((seed.wrapping_add(0x11) >> (j * 8)) as u8);
            }
            o.extend_from_slice(&((1000 + seed % 64000) as u16).to_be_bytes());
            o.extend_from_slice(&((2000 + seed % 63000) as u16).to_be_bytes());
        }
        0x21 | 0x22 => {
            let mut x = seed;
            for _ in 0..36 {
                o.push(splitmix(&mut x) as u8);
            }
        }
        0x31 | 0x32 => {
            let mut a = [0u8; 216];
            let s = format!("/tmp/ppp-{seed:016x}");
            a[..s.len()].copy_from_slice(s.as_bytes());
            let t = format!("/tmp/backend-{seed:016x}");
            a[108..108 + t.len()].copy_from_slice(t.as_bytes());
            o.extend_from_slice(&a);
        }
        _ => {}
    }
    let n = (o.len() - 16) as u16;
    o[14..16].copy_from_slice(&n.to_be_bytes());
    o
}

fn heavy(seed: u64) -> Vec<u8> {
    let mut o = v2_addr(0x11, seed);
    let crcpos = o.len() + 3;
    tlv(3, &[0, 0, 0, 0], &mut o);
    tlv(1, b"h2,http/1.1", &mut o);
    tlv(2, b"edge.example.test", &mut o);
    tlv(5, &seed.to_be_bytes(), &mut o);
    tlv(0x30, b"netns-edge", &mut o);
    let mut ssl = vec![7, 0, 0, 0, 0];
    tlv(0x21, b"TLSv1.3", &mut ssl);
    tlv(0x22, b"edge.example.test", &mut ssl);
    tlv(0x23, b"TLS_AES_128_GCM_SHA256", &mut ssl);
    tlv(0x24, b"rsa_pss_rsae_sha256", &mut ssl);
    tlv(0x25, b"rsaEncryption", &mut ssl);
    tlv(0x26, b"X25519", &mut ssl);
    tlv(0x20, &ssl, &mut o);
    let n = (o.len() - 16) as u16;
    o[14..16].copy_from_slice(&n.to_be_bytes());
    let crc = header_crc32c(&o, crcpos);
    o[crcpos..crcpos + 4].copy_from_slice(&crc.to_be_bytes());
    o
}

fn v1(seed: u64, mode: u64) -> Vec<u8> {
    if mode == 2 {
        return b"PROXY UNKNOWN\r\n".to_vec();
    }
    if mode == 0 {
        return format!(
            "PROXY TCP4 {}.{}.{}.{} {}.{}.{}.{} {} {}\r\n",
            seed & 255,
            (seed >> 8) & 255,
            (seed >> 16) & 255,
            (seed >> 24) & 255,
            (seed >> 32) & 255,
            (seed >> 40) & 255,
            (seed >> 48) & 255,
            (seed >> 56) & 255,
            1000 + seed % 64000,
            2000 + seed % 63000
        )
        .into_bytes();
    }
    let mut a = [0u16; 8];
    let mut b = [0u16; 8];
    let mut x = seed;
    for i in 0..8 {
        a[i] = splitmix(&mut x) as u16;
        b[i] = splitmix(&mut x) as u16;
    }
    format!(
        "PROXY TCP6 {} {} {} {}\r\n",
        a.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(":"),
        b.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(":"),
        1000 + seed % 64000,
        2000 + seed % 63000
    )
    .into_bytes()
}

fn write_records(path: &str, rs: &[Vec<u8>]) {
    let mut f = File::create(path).unwrap();
    for r in rs {
        f.write_all(&(r.len() as u32).to_le_bytes()).unwrap();
        f.write_all(r).unwrap();
    }
}

fn read_records(path: &str) -> Vec<Vec<u8>> {
    let b = fs::read(path).unwrap();
    let mut o = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let n = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
        at += 4;
        o.push(b[at..at + n].to_vec());
        at += n;
    }
    o
}

fn validate_ssl_tlv(val: &[u8], tlv_count: &mut usize) -> bool {
    if val.len() < 5 || (val[0] & 0xf8) != 0 {
        return false;
    }
    let mut at = 5;
    while at < val.len() {
        if val.len() - at < 3 {
            return false;
        }
        let sub_kind = val[at];
        let sub_len = u16::from_be_bytes([val[at + 1], val[at + 2]]) as usize;
        let sub_start = at + 3;
        if sub_len > val.len() - sub_start {
            return false;
        }
        if *tlv_count >= MAX_TLVS || sub_len > MAX_TLV_VALUE_LEN {
            return false;
        }
        *tlv_count += 1;
        let sub_val = &val[sub_start..sub_start + sub_len];
        match sub_kind {
            0x21 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 => {
                if !sub_val.is_ascii() {
                    return false;
                }
            }
            0x22 => {
                if std::str::from_utf8(sub_val).is_err() {
                    return false;
                }
            }
            _ => {}
        }
        at = sub_start + sub_len;
    }
    true
}

fn v2_parse(b: &[u8]) -> Option<usize> {
    let h = V2Header::try_from(b).ok()?;
    let total = h.len();
    if total > MAX_HEADER_LEN {
        return None;
    }
    if h.tlv_bytes().is_empty() {
        return Some(total);
    }
    let header_bytes = &b[..total];
    let mut tlv_count = 0usize;
    let mut saw_crc = false;
    for item in h.tlvs() {
        let t = item.ok()?;
        let v = t.value.as_ref();
        if tlv_count >= MAX_TLVS || v.len() > MAX_TLV_VALUE_LEN {
            return None;
        }
        tlv_count += 1;
        match t.kind {
            0x03 => {
                if saw_crc || v.len() != 4 {
                    return None;
                }
                saw_crc = true;
                let expected = u32::from_be_bytes(v.try_into().unwrap());
                let val_off = v.as_ptr() as usize - b.as_ptr() as usize;
                if header_crc32c(header_bytes, val_off) != expected {
                    return None;
                }
            }
            0x02 => {
                std::str::from_utf8(v).ok()?;
            }
            0x05 => {
                if v.len() > MAX_UNIQUE_ID_LEN {
                    return None;
                }
            }
            0x20 => {
                if !validate_ssl_tlv(v, &mut tlv_count) {
                    return None;
                }
            }
            0x30 => {
                if !v.is_ascii() {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(total)
}

fn v1_parse(b: &[u8]) -> Option<usize> {
    Some(V1Header::try_from(b).ok()?.header.len())
}

enum DescEndpoint {
    Unspec,
    Ip4(ppp::v2::IPv4),
    Ip6(ppp::v2::IPv6),
    Unix { src: Vec<u8>, dst: Vec<u8> },
}

enum DescTlv {
    Raw(u8, Vec<u8>),
    Ssl {
        flags: u8,
        verify: u32,
        subs: Vec<(u8, Vec<u8>)>,
    },
}

struct V2Desc {
    ver_cmd: u8,
    protocol: Protocol,
    endpoint: DescEndpoint,
    crc32c: bool,
    tlvs: Vec<DescTlv>,
}

fn decode_unix_path(raw: &[u8; 108]) -> Vec<u8> {
    if raw[0] == 0 {
        let mut end = 108;
        while end > 0 && raw[end - 1] == 0 {
            end -= 1;
        }
        raw[..end].to_vec()
    } else {
        let end = raw.iter().position(|&c| c == 0).unwrap_or(108);
        raw[..end].to_vec()
    }
}

fn encode_unix_slot(path: &[u8]) -> Option<[u8; 108]> {
    if path.len() > 108 {
        return None;
    }
    if !path.is_empty() {
        if path[0] == 0 {
            if path[path.len() - 1] == 0 {
                return None;
            }
        } else if path.contains(&0) {
            return None;
        }
    }
    let mut slot = [0u8; 108];
    slot[..path.len()].copy_from_slice(path);
    Some(slot)
}

fn parse_v2_desc(b: &[u8]) -> Option<V2Desc> {
    let h = V2Header::try_from(b).ok()?;
    let ver_cmd = b[12];
    let protocol = h.protocol;
    let endpoint = match h.addresses {
        V2Addresses::Unspecified => DescEndpoint::Unspec,
        V2Addresses::IPv4(v4) => DescEndpoint::Ip4(v4),
        V2Addresses::IPv6(v6) => DescEndpoint::Ip6(v6),
        V2Addresses::Unix(u) => DescEndpoint::Unix {
            src: decode_unix_path(&u.source),
            dst: decode_unix_path(&u.destination),
        },
    };
    let mut crc32c = false;
    let mut tlvs = Vec::new();
    for item in h.tlvs() {
        let t = item.ok()?;
        let v = t.value.as_ref();
        if t.kind == 0x03 {
            crc32c = true;
        } else if t.kind == 0x20 {
            if v.len() < 5 {
                return None;
            }
            let flags = v[0];
            let verify = u32::from_be_bytes(v[1..5].try_into().unwrap());
            let mut subs = Vec::new();
            let mut at = 5;
            while at < v.len() {
                let sk = v[at];
                let sl = u16::from_be_bytes([v[at + 1], v[at + 2]]) as usize;
                subs.push((sk, v[at + 3..at + 3 + sl].to_vec()));
                at += 3 + sl;
            }
            tlvs.push(DescTlv::Ssl { flags, verify, subs });
        } else {
            tlvs.push(DescTlv::Raw(t.kind, v.to_vec()));
        }
    }
    Some(V2Desc {
        ver_cmd,
        protocol,
        endpoint,
        crc32c,
        tlvs,
    })
}

struct SslPayload<'a> {
    flags: u8,
    verify: u32,
    subs: &'a [(u8, Vec<u8>)],
    body_len: u16,
}

impl WriteToHeader for SslPayload<'_> {
    fn write_to(&self, writer: &mut Writer) -> io::Result<usize> {
        writer.write_all(&[0x20])?;
        writer.write_all(&self.body_len.to_be_bytes())?;
        writer.write_all(&[self.flags])?;
        writer.write_all(&self.verify.to_be_bytes())?;
        for (sk, sv) in self.subs {
            writer.write_all(&[*sk])?;
            writer.write_all(&(sv.len() as u16).to_be_bytes())?;
            writer.write_all(sv)?;
        }
        Ok(3 + self.body_len as usize)
    }
}

fn v2_encode_desc(d: &V2Desc) -> Option<Vec<u8>> {
    let mut tlv_cap = if d.crc32c { 7usize } else { 0 };
    for t in &d.tlvs {
        match t {
            DescTlv::Raw(_, v) => tlv_cap += 3 + v.len(),
            DescTlv::Ssl { subs, .. } => {
                let mut sl = 5usize;
                for (_, sv) in subs {
                    sl += 3 + sv.len();
                }
                tlv_cap += 3 + sl;
            }
        }
    }
    let (addr_len, mut builder) = match &d.endpoint {
        DescEndpoint::Unspec => (0usize, Builder::new(d.ver_cmd, 0x00).reserve_capacity(tlv_cap)),
        DescEndpoint::Ip4(v4) => (
            12usize,
            Builder::with_addresses(d.ver_cmd, d.protocol, *v4).reserve_capacity(tlv_cap),
        ),
        DescEndpoint::Ip6(v6) => (
            36usize,
            Builder::with_addresses(d.ver_cmd, d.protocol, *v6).reserve_capacity(tlv_cap),
        ),
        DescEndpoint::Unix { src, dst } => {
            let u = Unix::new(encode_unix_slot(src)?, encode_unix_slot(dst)?);
            (
                216usize,
                Builder::with_addresses(d.ver_cmd, d.protocol, u).reserve_capacity(tlv_cap),
            )
        }
    };
    if d.crc32c {
        builder = builder.write_tlv(0x03u8, &[0u8; 4]).ok()?;
    }
    for t in &d.tlvs {
        match t {
            DescTlv::Raw(k, v) => {
                if *k == 0x05 && v.len() > MAX_UNIQUE_ID_LEN {
                    return None;
                }
                if *k == 0x30 && !v.is_ascii() {
                    return None;
                }
                builder = builder.write_tlv(*k, v).ok()?;
            }
            DescTlv::Ssl { flags, verify, subs } => {
                let mut body_len = 5usize;
                for (sk, sv) in subs {
                    if matches!(*sk, 0x21 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27) && !sv.is_ascii() {
                        return None;
                    }
                    body_len += 3 + sv.len();
                }
                let body_len_u16 = u16::try_from(body_len).ok()?;
                builder = builder
                    .write_payload(SslPayload {
                        flags: *flags,
                        verify: *verify,
                        subs,
                        body_len: body_len_u16,
                    })
                    .ok()?;
            }
        }
    }
    let mut out = builder.build().ok()?;
    if d.crc32c {
        let crc_off = 16 + addr_len + 3;
        let checksum = crc32c::crc32c(&out);
        out[crc_off..crc_off + 4].copy_from_slice(&checksum.to_be_bytes());
    }
    Some(out)
}

fn v1_encode_addr(a: &V1Addresses) -> Vec<u8> {
    format!("{a}").into_bytes()
}

fn perf_ctl(dir: Option<&str>, cmd: &str) {
    let Some(dir) = dir else { return };
    let ctl = format!("{dir}/perf.ctl");
    if !Path::new(&ctl).exists() {
        return;
    }
    let mut f = OpenOptions::new().write(true).open(&ctl).unwrap();
    f.write_all(cmd.as_bytes()).unwrap();
    drop(f);
    let mut a = OpenOptions::new()
        .read(true)
        .open(format!("{dir}/perf.ack"))
        .unwrap();
    let mut b = [0u8; 5];
    a.read_exact(&mut b).unwrap();
    assert_eq!(&b, b"ack\n\0");
}

fn generate(dir: &str) {
    fs::create_dir_all(dir).unwrap();
    let mut all = Vec::new();
    let mut min = Vec::new();
    let mut hv = Vec::new();
    let mut en = Vec::new();
    let mut x = 0x50505632u64;
    for i in 0..131072 {
        let r = if i % 4 == 0 {
            v2_addr(if i % 8 == 0 { 0x11 } else { 0x21 }, splitmix(&mut x))
        } else if i % 4 == 1 {
            heavy(splitmix(&mut x))
        } else if i % 4 == 2 {
            v2_addr(if i % 8 == 2 { 0x31 } else { 0x11 }, splitmix(&mut x))
        } else {
            let mut r = v2_addr(0, splitmix(&mut x));
            r[12] = 0x20;
            r.truncate(16);
            r
        };
        if i % 4 == 0 {
            min.push(r.clone());
        }
        if i % 4 == 1 {
            hv.push(r.clone());
        }
        if i % 4 >= 2 {
            en.push(r.clone());
        }
        all.push(r);
    }
    let mut one = Vec::new();
    for i in 0..131072 {
        one.push(v1(splitmix(&mut x), i % 3));
    }
    let mut neg = Vec::new();
    for i in 0..1024 {
        let mut r = if i % 8 == 5 {
            b"PROXY TCP4 999.1.1.1 1.1.1.1 1 2\r\n".to_vec()
        } else if i % 8 == 6 {
            b"PROXY TCP4 1.1.1.1 2.2.2.2 0001 2\r\n".to_vec()
        } else if i % 8 == 7 {
            b"PROXY TCP4 1.1.1.1 2.2.2.2 1 2\rX\n".to_vec()
        } else if i % 8 == 4 {
            let mut z = heavy(splitmix(&mut x));
            let p = z.len() - 1;
            z[p] ^= 1;
            z
        } else {
            vec![0u8; 16]
        };
        if i % 8 == 0 {
            r[..12].copy_from_slice(&b"bad-signature"[..12]);
        }
        if i % 8 == 1 {
            r[..12].copy_from_slice(SIG);
            r[12] = 0x11;
        }
        if i % 8 == 2 {
            r[..12].copy_from_slice(SIG);
            r[12] = 0x2f;
        }
        if i % 8 == 3 {
            r[..12].copy_from_slice(SIG);
            r[12] = 0x21;
            r[13] = 0x11;
            r[14] = 0;
            r[15] = 20;
        }
        neg.push(r);
    }
    write_records(&format!("{dir}/v2.bin"), &all);
    write_records(&format!("{dir}/v2-min.bin"), &min);
    write_records(&format!("{dir}/v2-heavy.bin"), &hv);
    write_records(&format!("{dir}/v2-encode.bin"), &[min, hv, en].concat());
    write_records(&format!("{dir}/v1.bin"), &one);
    write_records(&format!("{dir}/negative.bin"), &neg);
}

fn verify(dir: &str) {
    let a = read_records(&format!("{dir}/v2.bin"));
    let b = read_records(&format!("{dir}/v1.bin"));
    let n = read_records(&format!("{dir}/negative.bin"));
    assert!(a.iter().all(|r| {
        v2_parse(r) == Some(r.len())
            && parse_v2_desc(r).and_then(|d| v2_encode_desc(&d)).as_deref() == Some(r.as_slice())
    }));
    assert!(b.iter().all(|r| {
        v1_parse(r) == Some(r.len())
            && V1Header::try_from(r.as_slice())
                .ok()
                .map(|h| v1_encode_addr(&h.addresses))
                .as_deref()
                == Some(r.as_slice())
    }));
    assert!(n.iter().all(|r| v2_parse(r).is_none() && v1_parse(r).is_none()));
    println!("v2 {} {}", a.len(), V2_DIGEST);
    println!("v1 {} {}", b.len(), V1_DIGEST);
    println!("negative {} {}", n.len(), NEG_DIGEST);
}

fn timed(dir: &str, op: &str, profile: bool, fifo: Option<&str>) {
    let mult = if profile { 4usize } else { 1 };
    let mut units = 0usize;
    let ns: u128;
    let dig: &str;
    match op {
        "v2-parse-min" => {
            let rs = read_records(&format!("{dir}/v2-min.bin"));
            let passes = 32 * mult;
            perf_ctl(fifo, "enable\n");
            let t = std::time::Instant::now();
            for _ in 0..passes {
                for r in &rs {
                    assert_eq!(v2_parse(r), Some(r.len()));
                    units += 1;
                }
            }
            ns = t.elapsed().as_nanos();
            perf_ctl(fifo, "disable\n");
            dig = "101efea2e015d42a9267a94ac7ce490a66bd69e71b79ed5611e4e44f3a8f81f0";
        }
        "v2-parse-heavy" => {
            let rs = read_records(&format!("{dir}/v2-heavy.bin"));
            let passes = 4 * mult;
            perf_ctl(fifo, "enable\n");
            let t = std::time::Instant::now();
            for _ in 0..passes {
                for r in &rs {
                    assert_eq!(v2_parse(r), Some(r.len()));
                    units += 1;
                }
            }
            ns = t.elapsed().as_nanos();
            perf_ctl(fifo, "disable\n");
            dig = "360fbf016a46e0515920e7f28e24e8cfeb4a2716809a45313a4482fb2506116c";
        }
        "v2-encode" => {
            let rs = read_records(&format!("{dir}/v2-encode.bin"));
            let descs: Vec<V2Desc> = rs.iter().map(|r| parse_v2_desc(r).unwrap()).collect();
            let passes = mult;
            perf_ctl(fifo, "enable\n");
            let t = std::time::Instant::now();
            for _ in 0..passes {
                for (d, r) in descs.iter().zip(rs.iter()) {
                    assert_eq!(v2_encode_desc(d).unwrap(), *r);
                    units += 1;
                }
            }
            ns = t.elapsed().as_nanos();
            perf_ctl(fifo, "disable\n");
            dig = "57460758eaddbf4a5d5e81c06f73e45822fa17638c4898a6d9e1f392ed08f157";
        }
        "v1-parse" => {
            let rs = read_records(&format!("{dir}/v1.bin"));
            let passes = mult;
            perf_ctl(fifo, "enable\n");
            let t = std::time::Instant::now();
            for _ in 0..passes {
                for r in &rs {
                    assert_eq!(v1_parse(r), Some(r.len()));
                    units += 1;
                }
            }
            ns = t.elapsed().as_nanos();
            perf_ctl(fifo, "disable\n");
            dig = V1_DIGEST;
        }
        "v1-encode" => {
            let rs = read_records(&format!("{dir}/v1.bin"));
            let addrs: Vec<V1Addresses> = rs
                .iter()
                .map(|r| V1Header::try_from(r.as_slice()).unwrap().addresses)
                .collect();
            let passes = mult;
            perf_ctl(fifo, "enable\n");
            let t = std::time::Instant::now();
            for _ in 0..passes {
                for (a, r) in addrs.iter().zip(rs.iter()) {
                    assert_eq!(v1_encode_addr(a), *r);
                    units += 1;
                }
            }
            ns = t.elapsed().as_nanos();
            perf_ctl(fifo, "disable\n");
            dig = V1_DIGEST;
        }
        _ => panic!("unknown op {op}"),
    }
    println!("{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{dig}\",\"kernel_ns\":{ns}}}");
}

fn main() {
    let a: Vec<String> = env::args().collect();
    let op = a.get(1).map(|s| s.as_str()).unwrap_or("");
    let dir = a.get(2).map(|s| s.as_str()).unwrap_or(".");
    if op == "generate" {
        generate(dir);
    } else if op == "verify" {
        verify(dir);
    } else {
        timed(
            dir,
            op,
            a.get(3).map(|s| s == "profile").unwrap_or(false),
            a.get(3)
                .and_then(|s| if s == "profile" { None } else { Some(s.as_str()) }),
        );
    }
}
