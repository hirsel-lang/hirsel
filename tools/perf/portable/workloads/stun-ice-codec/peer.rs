use crc::{CRC_32_ISO_HDLC, Crc};
use is::stun::{Class, StunMessage, TransId};
use is::{DefaultSha1HmacProvider, Sha1HmacProvider};
use std::env;
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::time::Instant;

const CRC_MASK: u32 = 0x5354_554e;
const CRC32: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);

fn perf_toggle(fifo: Option<(&str, &str)>, cmd: &str) {
    let Some((ctl_path, ack_path)) = fifo else {
        return;
    };
    if !Path::new(ctl_path).exists() || !Path::new(ack_path).exists() {
        return;
    }
    let mut ctl = OpenOptions::new().write(true).open(ctl_path).unwrap();
    ctl.write_all(cmd.as_bytes()).unwrap();
    drop(ctl);
    let mut ack = File::open(ack_path).unwrap();
    let mut buf = [0u8; 5];
    ack.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, b"ack\n\0", "perf did not acknowledge");
}

#[inline(always)]
fn mix(acc: u64, v: u64) -> u64 {
    acc.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(v ^ (v >> 32))
}

#[inline(always)]
fn format_tid_words(msg: &StunMessage<'_>) -> (u32, u64) {
    const {
        assert!(std::mem::size_of::<TransId>() == 12);
        assert!(std::mem::align_of::<TransId>() == 1);
    }
    let bytes: [u8; 12] = unsafe { std::mem::transmute(msg.trans_id()) };
    let hi = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let lo = u64::from_be_bytes([
        bytes[4], bytes[5], bytes[6], bytes[7], bytes[8], bytes[9], bytes[10], bytes[11],
    ]);
    (hi, lo)
}

#[inline(always)]
fn make_trans_id(hi: u32, lo: u64) -> TransId {
    let mut b = [0u8; 12];
    b[0..4].copy_from_slice(&hi.to_be_bytes());
    b[4..12].copy_from_slice(&lo.to_be_bytes());
    unsafe { std::mem::transmute(b) }
}

#[inline(always)]
fn fold_msg(msg: &StunMessage<'_>) -> u64 {
    let class_tag: u64 = match msg.class() {
        Class::Request => 1,
        Class::Indication => 2,
        Class::Success => 3,
        Class::Failure => 4,
        Class::Unknown => 5,
    };
    let tid = format_tid_words(msg);
    let u_mix: u64 = match msg.username() {
        None => 0,
        Some(s) => {
            let b = s.as_bytes();
            if b.is_empty() {
                1
            } else {
                ((b.len() as u64) << 16) | ((b[0] as u64) << 8) | (b[b.len() - 1] as u64)
            }
        }
    };
    let a_mix: u64 = match msg.mapped_address() {
        None => 0,
        Some(SocketAddr::V4(v4)) => {
            let ip = u32::from_be_bytes(v4.ip().octets()) as u64;
            (1u64 << 48) | ((v4.port() as u64) << 32) | ip
        }
        Some(SocketAddr::V6(v6)) => {
            let oct = v6.ip().octets();
            let hi = u64::from_be_bytes(oct[0..8].try_into().unwrap());
            let lo = u64::from_be_bytes(oct[8..16].try_into().unwrap());
            (2u64 << 48) ^ ((v6.port() as u64) << 32) ^ hi ^ lo
        }
    };
    let p_mix: u64 = match msg.prio() {
        None => 0,
        Some(p) => 1 + (p as u64),
    };
    let r_mix: u64 = if let Some(t) = msg.ice_controlling() {
        1u64 ^ t.rotate_left(1)
    } else if let Some(t) = msg.ice_controlled() {
        2u64 ^ t.rotate_left(2)
    } else {
        0
    };
    let c_mix: u64 = match msg.error_code() {
        None => 0,
        Some((code, _)) => code as u64,
    };
    let n_mix: u64 = if msg.use_candidate() { 1 } else { 0 };
    class_tag
        ^ ((tid.0 as u64) << 4)
        ^ tid.1
        ^ u_mix
        ^ a_mix
        ^ p_mix
        ^ r_mix
        ^ (c_mix << 20)
        ^ (n_mix << 3)
}

#[inline(always)]
fn check_fingerprint(pkt: &[u8]) -> bool {
    if pkt.len() >= 28 {
        let at = pkt.len() - 8;
        if pkt[at] == 0x80 && pkt[at + 1] == 0x28 && pkt[at + 2] == 0x00 && pkt[at + 3] == 0x04 {
            let got = u32::from_be_bytes([pkt[at + 4], pkt[at + 5], pkt[at + 6], pkt[at + 7]]);
            return got == (CRC32.checksum(&pkt[..at]) ^ CRC_MASK);
        }
    }
    true
}

#[inline(always)]
fn sha1_hmac_fn(key: &[u8], payloads: &[&[u8]]) -> [u8; 20] {
    DefaultSha1HmacProvider.sha1_hmac(key, payloads)
}

struct Keys {
    short_keys: Vec<Vec<u8>>,
}

fn load_keys(dir: &Path) -> Keys {
    let data = std::fs::read(dir.join("keys.bin")).unwrap();
    let count = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
    let mut pos = 4;
    let mut short_keys = Vec::with_capacity(count);
    for _ in 0..count {
        let slen = u16::from_le_bytes(data[pos..pos + 2].try_into().unwrap()) as usize;
        pos += 2;
        short_keys.push(data[pos..pos + slen].to_vec());
        pos += slen + 16 + 32;
    }
    Keys { short_keys }
}

struct PktBatch {
    raw: Vec<u8>,
    entries: Vec<(u16, usize, usize)>,
    pkt_bytes: u64,
}

fn load_pkts(dir: &Path, name: &str) -> PktBatch {
    let raw = std::fs::read(dir.join(name)).unwrap();
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut pos = 4;
    let mut pkt_bytes = 0u64;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let kidx = u16::from_le_bytes(raw[pos..pos + 2].try_into().unwrap());
        let len = u16::from_le_bytes(raw[pos + 2..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        entries.push((kidx, pos, pos + len));
        pos += len;
        pkt_bytes += len as u64;
    }
    PktBatch {
        raw,
        entries,
        pkt_bytes,
    }
}

struct WriteReqSpec {
    tx_hi: u32,
    tx_lo: u64,
    key_idx: u16,
    controlling: bool,
    nominate: bool,
    prio: u32,
    tie: u64,
    uname: String,
}

fn load_write_req(dir: &Path) -> Vec<WriteReqSpec> {
    let raw = std::fs::read(dir.join("write_req.bin")).unwrap();
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut pos = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let tx_hi = u32::from_le_bytes(raw[pos..pos + 4].try_into().unwrap());
        let tx_lo = u64::from_le_bytes(raw[pos + 4..pos + 12].try_into().unwrap());
        let key_idx = u16::from_le_bytes(raw[pos + 12..pos + 14].try_into().unwrap());
        let flags = raw[pos + 14];
        let ulen = raw[pos + 15] as usize;
        let prio = u32::from_le_bytes(raw[pos + 16..pos + 20].try_into().unwrap());
        let tie = u64::from_le_bytes(raw[pos + 20..pos + 28].try_into().unwrap());
        pos += 28;
        let uname = std::str::from_utf8(&raw[pos..pos + ulen])
            .unwrap()
            .to_string();
        pos += ulen;
        out.push(WriteReqSpec {
            tx_hi,
            tx_lo,
            key_idx,
            controlling: (flags & 1) != 0,
            nominate: (flags & 2) != 0,
            prio,
            tie,
            uname,
        });
    }
    out
}

struct WriteOkSpec {
    tx_hi: u32,
    tx_lo: u64,
    key_idx: u16,
    addr: SocketAddr,
}

fn load_write_ok(dir: &Path) -> Vec<WriteOkSpec> {
    let raw = std::fs::read(dir.join("write_ok.bin")).unwrap();
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut pos = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let tx_hi = u32::from_le_bytes(raw[pos..pos + 4].try_into().unwrap());
        let tx_lo = u64::from_le_bytes(raw[pos + 4..pos + 12].try_into().unwrap());
        let key_idx = u16::from_le_bytes(raw[pos + 12..pos + 14].try_into().unwrap());
        let fam = raw[pos + 14];
        let port = u16::from_le_bytes(raw[pos + 16..pos + 18].try_into().unwrap());
        pos += 20;
        let ip = if fam == 4 {
            let a = Ipv4Addr::new(raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]);
            pos += 4;
            IpAddr::V4(a)
        } else {
            let oct: [u8; 16] = raw[pos..pos + 16].try_into().unwrap();
            pos += 16;
            IpAddr::V6(Ipv6Addr::from(oct))
        };
        out.push(WriteOkSpec {
            tx_hi,
            tx_lo,
            key_idx,
            addr: SocketAddr::new(ip, port),
        });
    }
    out
}

fn run_decode(
    batch: &PktBatch,
    rounds: u64,
    with_crc: bool,
    fifo: Option<(&str, &str)>,
) -> (u64, u64, u64, u64) {
    let units = (batch.entries.len() as u64) * rounds;
    let bytes = batch.pkt_bytes * rounds;
    let mut acc = 0u64;
    perf_toggle(fifo, "enable\n");
    let t0 = Instant::now();
    for _ in 0..rounds {
        for &(_, lo, hi) in &batch.entries {
            let pkt = black_box(&batch.raw[lo..hi]);
            if with_crc && !check_fingerprint(pkt) {
                panic!("fingerprint mismatch");
            }
            let msg = StunMessage::parse(pkt).unwrap();
            acc = mix(acc, fold_msg(&msg));
        }
    }
    let ns = t0.elapsed().as_nanos() as u64;
    perf_toggle(fifo, "disable\n");
    (units, bytes, ns, black_box(acc))
}

fn run_verify(
    batch: &PktBatch,
    keys: &Keys,
    rounds: u64,
    with_crc: bool,
    fifo: Option<(&str, &str)>,
) -> (u64, u64, u64, u64) {
    let units = (batch.entries.len() as u64) * rounds;
    let bytes = batch.pkt_bytes * rounds;
    let mut acc = 0u64;
    perf_toggle(fifo, "enable\n");
    let t0 = Instant::now();
    for _ in 0..rounds {
        for &(kidx, lo, hi) in &batch.entries {
            let pkt = black_box(&batch.raw[lo..hi]);
            if with_crc && !check_fingerprint(pkt) {
                panic!("fingerprint mismatch");
            }
            let msg = StunMessage::parse(pkt).unwrap();
            let ok = msg.verify(&keys.short_keys[kidx as usize], sha1_hmac_fn);
            if !ok {
                panic!("verify failed");
            }
            acc = mix(acc, fold_msg(&msg));
        }
    }
    let ns = t0.elapsed().as_nanos() as u64;
    perf_toggle(fifo, "disable\n");
    (units, bytes, ns, black_box(acc))
}

fn run_write_req(
    specs: &[WriteReqSpec],
    keys: &Keys,
    rounds: u64,
    fifo: Option<(&str, &str)>,
) -> (u64, u64, u64, u64) {
    let units = (specs.len() as u64) * rounds;
    let mut buf = [0u8; 256];
    let mut acc = 0u64;
    let mut len_sum = 0u64;
    perf_toggle(fifo, "enable\n");
    let t0 = Instant::now();
    for _ in 0..rounds {
        for s in specs {
            let tid = make_trans_id(s.tx_hi, s.tx_lo);
            let msg = StunMessage::binding_request(
                black_box(s.uname.as_str()),
                tid,
                s.controlling,
                s.tie,
                s.prio,
                s.nominate,
            );
            let n = msg
                .to_bytes(
                    Some(&keys.short_keys[s.key_idx as usize]),
                    &mut buf,
                    sha1_hmac_fn,
                )
                .unwrap();
            let w0 = u64::from_be_bytes(buf[0..8].try_into().unwrap());
            let w_mi = u64::from_be_bytes(buf[n - 28..n - 20].try_into().unwrap());
            let w_fp = u64::from_be_bytes(buf[n - 8..n].try_into().unwrap());
            acc = mix(acc, (n as u64) ^ w0 ^ w_mi ^ w_fp);
            len_sum += n as u64;
        }
    }
    let ns = t0.elapsed().as_nanos() as u64;
    perf_toggle(fifo, "disable\n");
    (units, black_box(len_sum), ns, black_box(acc))
}

fn run_write_ok(
    specs: &[WriteOkSpec],
    keys: &Keys,
    rounds: u64,
    fifo: Option<(&str, &str)>,
) -> (u64, u64, u64, u64) {
    let units = (specs.len() as u64) * rounds;
    let mut buf = [0u8; 256];
    let mut acc = 0u64;
    let mut len_sum = 0u64;
    perf_toggle(fifo, "enable\n");
    let t0 = Instant::now();
    for _ in 0..rounds {
        for s in specs {
            let tid = make_trans_id(s.tx_hi, s.tx_lo);
            let msg = StunMessage::binding_reply(tid, black_box(s.addr));
            let n = msg
                .to_bytes(
                    Some(&keys.short_keys[s.key_idx as usize]),
                    &mut buf,
                    sha1_hmac_fn,
                )
                .unwrap();
            let w0 = u64::from_be_bytes(buf[0..8].try_into().unwrap());
            let w_mi = u64::from_be_bytes(buf[n - 28..n - 20].try_into().unwrap());
            let w_fp = u64::from_be_bytes(buf[n - 8..n].try_into().unwrap());
            acc = mix(acc, (n as u64) ^ w0 ^ w_mi ^ w_fp);
            len_sum += n as u64;
        }
    }
    let ns = t0.elapsed().as_nanos() as u64;
    perf_toggle(fifo, "disable\n");
    (units, black_box(len_sum), ns, black_box(acc))
}

fn run_refusals(
    batch: &PktBatch,
    keys: &Keys,
    rounds: u64,
    fifo: Option<(&str, &str)>,
) -> (u64, u64, u64, u64) {
    let units = (batch.entries.len() as u64) * rounds;
    let bytes = batch.pkt_bytes * rounds;
    let mut acc = 0u64;
    perf_toggle(fifo, "enable\n");
    let t0 = Instant::now();
    for _ in 0..rounds {
        for &(kidx, lo, hi) in &batch.entries {
            let pkt = black_box(&batch.raw[lo..hi]);
            let rejected = if !check_fingerprint(pkt) {
                true
            } else {
                match StunMessage::parse(pkt) {
                    Err(_) => true,
                    Ok(msg) => !msg.verify(&keys.short_keys[kidx as usize], sha1_hmac_fn),
                }
            };
            acc = mix(acc, if rejected { 1 } else { 0 });
        }
    }
    let ns = t0.elapsed().as_nanos() as u64;
    perf_toggle(fifo, "disable\n");
    (units, bytes, ns, black_box(acc))
}

fn run_check(dir: &Path) {
    // 1. RFC 5769 test vectors
    let rfc_req: &[u8] = b"\x00\x01\x00\x58\x21\x12\xa4\x42\xb7\xe7\xa7\x01\xbc\x34\xd6\x86\xfa\x87\xdf\xae\x80\x22\x00\x10\x53\x54\x55\x4e\x20\x74\x65\x73\x74\x20\x63\x6c\x69\x65\x6e\x74\x00\x24\x00\x04\x6e\x00\x01\xff\x80\x29\x00\x08\x93\x2f\xf9\xb1\x51\x26\x3b\x36\x00\x06\x00\x09\x65\x76\x74\x6a\x3a\x68\x36\x76\x59\x20\x20\x20\x00\x08\x00\x14\x9a\xea\xa7\x0c\xbf\xd8\xcb\x56\x78\x1e\xf2\xb5\xb2\xd3\xf2\x49\xc1\xb5\x71\xa2\x80\x28\x00\x04\xe5\x7a\x3b\xcf";
    assert!(check_fingerprint(rfc_req));
    let m = StunMessage::parse(rfc_req).unwrap();
    assert!(m.verify(b"VOkJxbRl1RmTxUk/WvJxBt", sha1_hmac_fn));
    assert_eq!(m.username(), Some("evtj:h6vY"));
    assert_eq!(m.prio(), Some(0x6e00_01ff));
    assert_eq!(m.ice_controlled(), Some(0x932f_f9b1_5126_3b36));

    let rfc_v4: &[u8] = b"\x01\x01\x00\x3c\x21\x12\xa4\x42\xb7\xe7\xa7\x01\xbc\x34\xd6\x86\xfa\x87\xdf\xae\x80\x22\x00\x0b\x74\x65\x73\x74\x20\x76\x65\x63\x74\x6f\x72\x20\x00\x20\x00\x08\x00\x01\xa1\x47\xe1\x12\xa6\x43\x00\x08\x00\x14\x2b\x91\xf5\x99\xfd\x9e\x90\xc3\x8c\x74\x89\xf9\x2a\xf9\xba\x53\xf0\x6b\xe7\xd7\x80\x28\x00\x04\xc0\x7d\x4c\x96";
    assert!(check_fingerprint(rfc_v4));
    let m4 = StunMessage::parse(rfc_v4).unwrap();
    assert!(m4.verify(b"VOkJxbRl1RmTxUk/WvJxBt", sha1_hmac_fn));
    assert_eq!(m4.mapped_address(), Some("192.0.2.1:32853".parse().unwrap()));

    let rfc_v6: &[u8] = b"\x01\x01\x00\x48\x21\x12\xa4\x42\xb7\xe7\xa7\x01\xbc\x34\xd6\x86\xfa\x87\xdf\xae\x80\x22\x00\x0b\x74\x65\x73\x74\x20\x76\x65\x63\x74\x6f\x72\x20\x00\x20\x00\x14\x00\x02\xa1\x47\x01\x13\xa9\xfa\xa5\xd3\xf1\x79\xbc\x25\xf4\xb5\xbe\xd2\xb9\xd9\x00\x08\x00\x14\xa3\x82\x95\x4e\x4b\xe6\x7b\xf1\x17\x84\xc9\x7c\x82\x92\xc2\x75\xbf\xe3\xed\x41\x80\x28\x00\x04\xc8\xfb\x0b\x4c";
    assert!(check_fingerprint(rfc_v6));
    let m6 = StunMessage::parse(rfc_v6).unwrap();
    assert!(m6.verify(b"VOkJxbRl1RmTxUk/WvJxBt", sha1_hmac_fn));
    assert_eq!(
        m6.mapped_address(),
        Some("[2001:db8:1234:5678:11:2233:4455:6677]:32853".parse().unwrap())
    );

    // 2. Verify refusals
    let keys = load_keys(dir);
    let refuse = load_pkts(dir, "refuse.bin");
    for (idx, &(kidx, lo, hi)) in refuse.entries.iter().enumerate() {
        let pkt = &refuse.raw[lo..hi];
        let rejected = !check_fingerprint(pkt)
            || match StunMessage::parse(pkt) {
                Err(_) => true,
                Ok(msg) => !msg.verify(&keys.short_keys[kidx as usize], sha1_hmac_fn),
            };
        assert!(
            rejected,
            "refuse.bin[{idx}] (class {}) was accepted by peer",
            idx % 8
        );
    }

    // 3. Classify RFC-divergent packets
    let rfc_div = load_pkts(dir, "refuse_rfc.bin");
    let mut parse_ok_by_class = [0usize; 8];
    for (idx, &(_, lo, hi)) in rfc_div.entries.iter().enumerate() {
        if StunMessage::parse(&rfc_div.raw[lo..hi]).is_ok() {
            parse_ok_by_class[idx % 8] += 1;
        }
    }
    assert_eq!(parse_ok_by_class, [32, 32, 32, 0, 0, 0, 32, 32]);

    // 4. Write all serialized write-ok and write-req packets for Hirsel cross-check
    let wok = load_write_ok(dir);
    let mut buf = [0u8; 256];
    let mut out_ok = Vec::new();
    for s in &wok {
        let msg = StunMessage::binding_reply(make_trans_id(s.tx_hi, s.tx_lo), s.addr);
        let n = msg
            .to_bytes(
                Some(&keys.short_keys[s.key_idx as usize]),
                &mut buf,
                sha1_hmac_fn,
            )
            .unwrap();
        out_ok.extend_from_slice(&buf[..n]);
    }
    std::fs::write(dir.join("peer.write-ok.bin"), &out_ok).unwrap();

    let wreq = load_write_req(dir);
    let mut out_req = Vec::new();
    for s in &wreq {
        let msg = StunMessage::binding_request(
            &s.uname,
            make_trans_id(s.tx_hi, s.tx_lo),
            s.controlling,
            s.tie,
            s.prio,
            s.nominate,
        );
        let n = msg
            .to_bytes(
                Some(&keys.short_keys[s.key_idx as usize]),
                &mut buf,
                sha1_hmac_fn,
            )
            .unwrap();
        out_req.extend_from_slice(&buf[..n]);
    }
    std::fs::write(dir.join("peer.write-req.bin"), &out_req).unwrap();

    println!(
        "{{\"check\":\"ok\",\"rfc_div_parse_ok\":{:?}}}",
        parse_ok_by_class
    );
}

fn run_cross(dir: &Path) {
    let keys = load_keys(dir);
    let specs = load_write_req(dir);
    let raw = std::fs::read(dir.join("hirsel.write-req.bin")).unwrap();
    let mut pos = 0usize;
    for (i, s) in specs.iter().enumerate() {
        let len = u16::from_le_bytes(raw[pos..pos + 2].try_into().unwrap()) as usize;
        pos += 2;
        let pkt = &raw[pos..pos + len];
        pos += len;
        assert!(check_fingerprint(pkt), "hirsel write-req[{i}] bad crc");
        let msg = StunMessage::parse(pkt).unwrap();
        assert!(
            msg.verify(&keys.short_keys[s.key_idx as usize], sha1_hmac_fn),
            "hirsel write-req[{i}] bad hmac"
        );
        assert_eq!(format_tid_words(&msg), (s.tx_hi, s.tx_lo));
        assert_eq!(msg.username(), Some(s.uname.as_str()));
        assert_eq!(msg.prio(), Some(s.prio));
        assert_eq!(msg.use_candidate(), s.nominate);
        if s.controlling {
            assert_eq!(msg.ice_controlling(), Some(s.tie));
            assert_eq!(msg.ice_controlled(), None);
        } else {
            assert_eq!(msg.ice_controlled(), Some(s.tie));
            assert_eq!(msg.ice_controlling(), None);
        }
    }
    assert_eq!(pos, raw.len());
    println!("{{\"cross\":\"ok\",\"checked\":{}}}", specs.len());
}

fn hex64(v: u64) -> String {
    let mut s = String::with_capacity(16);
    write!(s, "{v:016x}").unwrap();
    s
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: peer <mode> <corpus_dir> [<op> <rounds> [--perf-fifo ctl ack]]");
        std::process::exit(2);
    }
    let mode = args[1].as_str();
    let dir = Path::new(&args[2]);
    if mode == "check" {
        run_check(dir);
        return;
    }
    if mode == "cross" {
        run_cross(dir);
        return;
    }
    let op = args[3].as_str();
    let rounds: u64 = args[4].parse().unwrap();
    let fifo = if args.len() >= 8 && args[5] == "--perf-fifo" {
        Some((args[6].as_str(), args[7].as_str()))
    } else {
        None
    };
    let with_crc = match mode {
        "str0m-crc" | "str0m" | "str0m-crc-const" => true,
        "str0m-raw" => false,
        _ => panic!("unknown mode: {mode}"),
    };

    match op {
        "decode-request" => {
            let b = load_pkts(dir, "req.bin");
            let (u, bytes, ns, d) = run_decode(&b, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "decode-success-v4" => {
            let b = load_pkts(dir, "ok_v4.bin");
            let (u, bytes, ns, d) = run_decode(&b, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "decode-success-v6" => {
            let b = load_pkts(dir, "ok_v6.bin");
            let (u, bytes, ns, d) = run_decode(&b, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "decode-error" => {
            let b = load_pkts(dir, "err.bin");
            let (u, bytes, ns, d) = run_decode(&b, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "decode-unknown" => {
            let b = load_pkts(dir, "unk.bin");
            let (u, bytes, ns, d) = run_decode(&b, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "verify-request" => {
            let keys = load_keys(dir);
            let b = load_pkts(dir, "req.bin");
            let (u, bytes, ns, d) = run_verify(&b, &keys, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "verify-success" => {
            let keys = load_keys(dir);
            let b = load_pkts(dir, "ok_v4.bin");
            let (u, bytes, ns, d) = run_verify(&b, &keys, rounds, with_crc, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "write-request" => {
            let keys = load_keys(dir);
            let specs = load_write_req(dir);
            let (u, lsum, ns, d) = run_write_req(&specs, &keys, rounds, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{lsum},\"length_sum\":{lsum},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "write-success" => {
            let keys = load_keys(dir);
            let specs = load_write_ok(dir);
            let (u, lsum, ns, d) = run_write_ok(&specs, &keys, rounds, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{lsum},\"length_sum\":{lsum},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        "refusals" => {
            let keys = load_keys(dir);
            let b = load_pkts(dir, "refuse.bin");
            let (u, bytes, ns, d) = run_refusals(&b, &keys, rounds, fifo);
            println!(
                "{{\"op\":\"{op}\",\"units\":{u},\"bytes\":{bytes},\"kernel_ns\":{ns},\"digest\":\"{}\"}}",
                hex64(d)
            );
        }
        _ => panic!("unknown op: {op}"),
    }
}
