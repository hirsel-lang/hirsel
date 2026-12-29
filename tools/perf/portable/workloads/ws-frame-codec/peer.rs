use bytes::Bytes;
use sha2::{Digest, Sha256};
use std::fs;
use std::hint::black_box;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tungstenite::protocol::{Message, Role, WebSocket, WebSocketConfig};
use tungstenite::Utf8Bytes;

const MAX_FRAME: usize = 2 * 1024 * 1024;
const FLUSH_THRESHOLD: usize = 128 * 1024;
const SINK_CAP: usize = 256 * 1024;
const SEED: u64 = 0x5753_3634;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.next() as usize % (hi - lo + 1))
    }

    fn mask(&mut self) -> [u8; 4] {
        (self.next() as u32).to_le_bytes()
    }
}

#[inline(always)]
fn mix(acc: u64, v: u64) -> u64 {
    (acc ^ v).wrapping_mul(0x0100_0000_01b3)
}

#[inline(always)]
fn fold_msg(acc: u64, opcode: u8, data: &[u8]) -> u64 {
    let n = data.len() as u64;
    let first = data.first().copied().unwrap_or(0) as u64;
    let last = data.last().copied().unwrap_or(0) as u64;
    let tag = ((opcode as u64) << 56) ^ (n << 16) ^ (first << 8) ^ last;
    mix(acc, tag)
}

struct MemStream<'a> {
    src: &'a [u8],
    pos: usize,
    chunk_size: usize,
    sink: &'a mut Vec<u8>,
    sink_len: usize,
    wire_bytes: u64,
    wire_fold: u64,
    record_wire: Option<Vec<u8>>,
}

impl<'a> MemStream<'a> {
    fn new(src: &'a [u8], chunk_size: usize, sink: &'a mut Vec<u8>) -> Self {
        Self {
            src,
            pos: 0,
            chunk_size,
            sink,
            sink_len: 0,
            wire_bytes: 0,
            wire_fold: 0xcbf2_9ce4_8422_2325,
            record_wire: None,
        }
    }

    fn new_recording(src: &'a [u8], chunk_size: usize, sink: &'a mut Vec<u8>, cap: usize) -> Self {
        let mut s = Self::new(src, chunk_size, sink);
        s.record_wire = Some(Vec::with_capacity(cap));
        s
    }
}

impl Read for MemStream<'_> {
    #[inline]
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        let rem = self.src.len() - self.pos;
        if rem == 0 {
            return Ok(0);
        }
        let n = rem.min(self.chunk_size).min(dst.len());
        dst[..n].copy_from_slice(&self.src[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl Write for MemStream<'_> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = buf.len();
        if n == 0 {
            return Ok(0);
        }
        if let Some(rec) = &mut self.record_wire {
            rec.extend_from_slice(buf);
        } else {
            let mut off = 0;
            while off < n {
                let take = (n - off).min(SINK_CAP);
                if self.sink_len + take > SINK_CAP {
                    self.sink_len = 0;
                }
                self.sink[self.sink_len..self.sink_len + take]
                    .copy_from_slice(&buf[off..off + take]);
                self.sink_len += take;
                off += take;
            }
        }
        self.wire_bytes += n as u64;
        let first = buf[0] as u64;
        let last = buf[n - 1] as u64;
        self.wire_fold = mix(self.wire_fold, ((n as u64) << 16) ^ (first << 8) ^ last);
        Ok(n)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn push_frame(out: &mut Vec<u8>, fin: bool, opcode: u8, mask: Option<[u8; 4]>, payload: &[u8]) {
    let b0 = (if fin { 0x80 } else { 0 }) | (opcode & 0x0f);
    let mbit = if mask.is_some() { 0x80 } else { 0 };
    let n = payload.len();
    out.push(b0);
    if n < 126 {
        out.push(mbit | (n as u8));
    } else if n <= 65535 {
        out.push(mbit | 126);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        out.push(mbit | 127);
        out.extend_from_slice(&(n as u64).to_be_bytes());
    }
    if let Some(m) = mask {
        out.extend_from_slice(&m);
        let start = out.len();
        out.extend_from_slice(payload);
        for (i, byte) in out[start..].iter_mut().enumerate() {
            *byte ^= m[i & 3];
        }
    } else {
        out.extend_from_slice(payload);
    }
}

fn gen_ascii_text(rng: &mut SplitMix64, len: usize) -> Vec<u8> {
    const ALPHA: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _-:,./";
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push(ALPHA[(rng.next() as usize) % ALPHA.len()]);
    }
    out
}

fn gen_json_1k(rng: &mut SplitMix64, id: usize) -> Vec<u8> {
    let target = rng.range(768, 1280);
    let mut s = format!(
        "{{\"id\":{},\"channel\":\"events.telemetry.v2\",\"ts\":{},\"ok\":true,\"tags\":[\"ws\",\"perf\",\"frame\"],\"payload\":\"",
        id,
        1_735_000_000_000u64 + (id as u64) * 37
    )
    .into_bytes();
    const HEX: &[u8] = b"0123456789abcdef";
    while s.len() + 32 < target {
        let mut w = rng.next();
        for _ in 0..16 {
            s.push(HEX[(w & 15) as usize]);
            w >>= 4;
        }
    }
    s.extend_from_slice(b"\",\"seq\":");
    s.extend_from_slice((id % 9999).to_string().as_bytes());
    s.push(b'}');
    s
}

fn push_multibyte_scalar(rng: &mut SplitMix64, out: &mut Vec<u8>) {
    let pick = rng.next() % 10;
    let ch: char = if pick < 3 {
        // 2-byte UTF-8: Greek / Cyrillic / Latin-ext (U+00C0..U+04FF)
        let cp = match rng.next() % 3 {
            0 => 0x00c0 + (rng.next() as u32 % 0x0040),
            1 => 0x0391 + (rng.next() as u32 % 0x0038),
            _ => 0x0410 + (rng.next() as u32 % 0x0040),
        };
        char::from_u32(cp).unwrap()
    } else if pick < 7 {
        // 3-byte UTF-8: CJK / Hangul / Symbols (U+20AC, U+3041..U+3096, U+4E00..U+9FFF)
        let cp = match rng.next() % 3 {
            0 => 0x20ac,
            1 => 0x3041 + (rng.next() as u32 % 0x0050),
            _ => 0x4e00 + (rng.next() as u32 % 0x1000),
        };
        char::from_u32(cp).unwrap()
    } else if pick < 9 {
        // 4-byte UTF-8: Emoji / SMP (U+1F300..U+1F64F)
        let cp = 0x1f300 + (rng.next() as u32 % 0x0340);
        char::from_u32(cp).unwrap()
    } else {
        // 1-byte ASCII delimiter
        b' ' as char
    };
    let mut buf = [0u8; 4];
    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
}

fn gen_utf8_multi(rng: &mut SplitMix64, target: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target + 4);
    while out.len() < target {
        push_multibyte_scalar(rng, &mut out);
    }
    out
}

fn gen_binary(rng: &mut SplitMix64, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut i = 0;
    while i + 8 <= len {
        out.extend_from_slice(&rng.next().to_le_bytes());
        i += 8;
    }
    while i < len {
        out.push(rng.next() as u8);
        i += 1;
    }
    out
}

fn write_pack(path: &Path, items: &[(u8, Vec<u8>)]) {
    let mut out = Vec::new();
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for (op, data) in items {
        let tag = (if *op == 1 { 0x8000_0000u32 } else { 0u32 }) | (data.len() as u32);
        out.extend_from_slice(&tag.to_le_bytes());
    }
    for (_, data) in items {
        out.extend_from_slice(data);
    }
    fs::write(path, &out).unwrap();
}

struct PackItem {
    is_text: bool,
    data: Bytes,
}

fn read_pack(path: &Path) -> Vec<PackItem> {
    let raw = fs::read(path).unwrap();
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut off = 4 + count * 4;
    let buf = Bytes::from(raw);
    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        let tag = u32::from_le_bytes(buf[4 + i * 4..8 + i * 4].try_into().unwrap());
        let is_text = (tag & 0x8000_0000) != 0;
        let len = (tag & 0x7fff_ffff) as usize;
        items.push(PackItem { is_text, data: buf.slice(off..off + len) });
        off += len;
    }
    assert_eq!(off, buf.len());
    items
}

struct NegCase {
    role: u8,         // 0=Server, 1=Client
    expect_peer: u8,  // 0=both_reject, 1=hirsel_reject_peer_accepts, 2=hirsel_reject_peer_rewrites, 3=hirsel_accepts_1014_peer_rewrites
    hirsel_code: u16, // 1002, 1007, 1009, or 8 (Closed accepted)
    wire: Vec<u8>,
}

fn write_neg_pack(path: &Path, cases: &[NegCase]) {
    let mut out = Vec::new();
    out.extend_from_slice(&(cases.len() as u32).to_le_bytes());
    for c in cases {
        out.push(c.role);
        out.push(c.expect_peer);
        out.extend_from_slice(&c.hirsel_code.to_le_bytes());
        out.extend_from_slice(&(c.wire.len() as u32).to_le_bytes());
    }
    for c in cases {
        out.extend_from_slice(&c.wire);
    }
    fs::write(path, &out).unwrap();
}

fn read_neg_pack(path: &Path) -> Vec<NegCase> {
    let raw = fs::read(path).unwrap();
    let count = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let mut off = 4 + count * 8;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let h = 4 + i * 8;
        let role = raw[h];
        let expect_peer = raw[h + 1];
        let hirsel_code = u16::from_le_bytes([raw[h + 2], raw[h + 3]]);
        let len = u32::from_le_bytes(raw[h + 4..h + 8].try_into().unwrap()) as usize;
        out.push(NegCase { role, expect_peer, hirsel_code, wire: raw[off..off + len].to_vec() });
        off += len;
    }
    assert_eq!(off, raw.len());
    out
}

fn generate(root: &Path) {
    let mut rng = SplitMix64(SEED);

    // 1 & 2: small text (20..125 B), 65,536 frames, both server (masked) and client (unmasked)
    let mut srv_small = Vec::with_capacity(6 * 1024 * 1024);
    let mut cli_small = Vec::with_capacity(6 * 1024 * 1024);
    let mut write_small_items = Vec::with_capacity(65_536);
    for i in 0..65_536 {
        let len = rng.range(20, 125);
        let msg = gen_ascii_text(&mut rng, len);
        push_frame(&mut srv_small, true, 1, Some(rng.mask()), &msg);
        push_frame(&mut cli_small, true, 1, None, &msg);
        let op = if i % 2 == 0 { 1u8 } else { 2u8 };
        write_small_items.push((op, msg));
    }
    fs::write(root.join("srv_small_text.ws"), &srv_small).unwrap();
    fs::write(root.join("cli_small_text.ws"), &cli_small).unwrap();
    write_pack(&root.join("write_small.pack"), &write_small_items);

    // 3: 1 KiB JSON text, 16,384 frames
    let mut srv_json = Vec::with_capacity(18 * 1024 * 1024);
    for i in 0..16_384 {
        let msg = gen_json_1k(&mut rng, i);
        push_frame(&mut srv_json, true, 1, Some(rng.mask()), &msg);
    }
    fs::write(root.join("srv_json_1k.ws"), &srv_json).unwrap();

    // 4: ~1 KiB multibyte UTF-8 text (mostly 2-4 byte scalars), 16,384 frames
    let mut srv_multi = Vec::with_capacity(18 * 1024 * 1024);
    for _ in 0..16_384 {
        let target = rng.range(900, 1150);
        let msg = gen_utf8_multi(&mut rng, target);
        push_frame(&mut srv_multi, true, 1, Some(rng.mask()), &msg);
    }
    fs::write(root.join("srv_utf8_multi.ws"), &srv_multi).unwrap();

    // 5 & 7 & write_large: 64 KiB binary, 512 frames (32 MiB)
    let mut srv_64k = Vec::with_capacity(33 * 1024 * 1024);
    let mut cli_64k = Vec::with_capacity(33 * 1024 * 1024);
    let mut write_large_items = Vec::with_capacity(512);
    for _ in 0..512 {
        let msg = gen_binary(&mut rng, 65_536);
        push_frame(&mut srv_64k, true, 2, Some(rng.mask()), &msg);
        push_frame(&mut cli_64k, true, 2, None, &msg);
        write_large_items.push((2u8, msg));
    }
    fs::write(root.join("srv_bin_64k.ws"), &srv_64k).unwrap();
    fs::write(root.join("cli_bin_64k.ws"), &cli_64k).unwrap();
    write_pack(&root.join("write_large.pack"), &write_large_items);

    // 6: 1 MiB binary, 32 frames (32 MiB)
    let mut srv_1m = Vec::with_capacity(33 * 1024 * 1024);
    for _ in 0..32 {
        let msg = gen_binary(&mut rng, 1_048_576);
        push_frame(&mut srv_1m, true, 2, Some(rng.mask()), &msg);
    }
    fs::write(root.join("srv_bin_1m.ws"), &srv_1m).unwrap();

    // 8: 1 MiB UTF-8 text in 1 KiB fragments (cutting multibyte scalars across fragment edges)
    //    with 16 interleaved masked Pings per message, 16 messages (16 MiB)
    let mut srv_frag = Vec::with_capacity(17 * 1024 * 1024);
    for _ in 0..16 {
        let mut msg = Vec::with_capacity(1_048_580);
        while msg.len() < 1_048_576 {
            if rng.next() % 3 == 0 {
                msg.extend_from_slice(b"{\"k\":\"val\",\"n\":12345}");
            } else {
                push_multibyte_scalar(&mut rng, &mut msg);
            }
        }
        let total = msg.len();
        let mut off = 0;
        let mut frag_idx = 0usize;
        while off < total {
            let step = (total - off).min(1024);
            let fin = off + step == total;
            let op = if frag_idx == 0 { 1u8 } else { 0u8 };
            push_frame(&mut srv_frag, fin, op, Some(rng.mask()), &msg[off..off + step]);
            off += step;
            frag_idx += 1;
            if !fin && frag_idx % 64 == 0 {
                let ping_len = rng.range(8, 64);
                let ping = gen_ascii_text(&mut rng, ping_len);
                push_frame(&mut srv_frag, true, 9, Some(rng.mask()), &ping);
            }
        }
    }
    fs::write(root.join("srv_frag_1m_pings.ws"), &srv_frag).unwrap();

    // 9: Mixed 24 B..4 KiB frames + Pings for 1,460-byte TCP MSS arrival cuts
    let mut srv_mtu = Vec::with_capacity(20 * 1024 * 1024);
    for i in 0..16_384 {
        let kind = i % 10;
        if kind < 4 {
            let len = rng.range(24, 1500);
            let msg = gen_ascii_text(&mut rng, len);
            push_frame(&mut srv_mtu, true, 1, Some(rng.mask()), &msg);
        } else if kind < 7 {
            let len = rng.range(64, 2048);
            let msg = gen_utf8_multi(&mut rng, len);
            push_frame(&mut srv_mtu, true, 1, Some(rng.mask()), &msg);
        } else {
            let len = rng.range(128, 4096);
            let msg = gen_binary(&mut rng, len);
            push_frame(&mut srv_mtu, true, 2, Some(rng.mask()), &msg);
        }
        if i % 64 == 31 && i + 1 < 16_384 {
            let plen = rng.range(4, 48);
            let ping = gen_ascii_text(&mut rng, plen);
            push_frame(&mut srv_mtu, true, 9, Some(rng.mask()), &ping);
        }
    }
    fs::write(root.join("srv_mtu_1460.ws"), &srv_mtu).unwrap();

    // 10: Negative/refusal vectors covering every RFC 6455 class (and documenting peer divergences)
    let mut neg = Vec::new();
    let mask = [0x37u8, 0xfa, 0x21, 0x3d];
    let make_masked = |head: &[u8], payload: &[u8]| -> Vec<u8> {
        let mut v = head.to_vec();
        v.extend_from_slice(&mask);
        for (i, &b) in payload.iter().enumerate() {
            v.push(b ^ mask[i & 3]);
        }
        v
    };

    // Class A (expect_peer = 0): both engines MUST reject
    // RSV1, RSV2, RSV3 set (RFC 6455 §5.2)
    for rsv in [0x40u8, 0x20, 0x10, 0x70] {
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x82 | rsv, 0x82], b"hi") });
        neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![0x82 | rsv, 0x02, b'h', b'i'] });
    }
    // Reserved opcodes 3..7, 11..15 (RFC 6455 §5.2)
    for op in [3u8, 4, 5, 6, 7, 11, 12, 13, 14, 15] {
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x80 | op, 0x80], b"") });
        neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![0x80 | op, 0x00] });
    }
    // Fragmented control frames (RFC 6455 §5.5)
    for op in [8u8, 9, 10] {
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[op, 0x80], b"") });
        neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![op, 0x00] });
    }
    // Control frame payload > 125 bytes (126 bytes, RFC 6455 §5.5)
    for op in [8u8, 9, 10] {
        let p = vec![b'x'; 126];
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x80 | op, 0xfe, 0x00, 0x7e], &p) });
        let mut c = vec![0x80 | op, 0x7e, 0x00, 0x7e];
        c.extend_from_slice(&p);
        neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: c });
    }
    // Unmasked client->server & masked server->client (RFC 6455 §5.1/§5.3)
    neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: vec![0x82, 0x02, b'o', b'k'] });
    neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x82, 0x82], b"ok") });
    // Stray continuation frame (RFC 6455 §5.4)
    neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x80, 0x81], b"a") });
    neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![0x80, 0x01, b'a'] });
    // Nested data frame during fragmentation (RFC 6455 §5.4)
    {
        let mut w = make_masked(&[0x01, 0x81], b"a");
        w.extend_from_slice(&make_masked(&[0x81, 0x81], b"b"));
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: w });
        neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![0x01, 0x01, b'a', 0x81, 0x01, b'b'] });
    }
    // 1-byte close frame (RFC 6455 §5.5.1)
    neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x88, 0x81], &[0x03]) });
    neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![0x88, 0x01, 0x03] });
    // Invalid UTF-8 in text frame (RFC 6455 §5.6/§8.1)
    let bad_utf8: &[&[u8]] = &[
        b"\x80", b"\xc0\x80", b"\xc1\xbf", b"\xe0\x80\x80", b"\xed\xa0\x80",
        b"\xed\xbf\xbf", b"\xf0\x80\x80\x80", b"\xf4\x90\x80\x80", b"\xe2\x82",
    ];
    for bad in bad_utf8 {
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1007, wire: make_masked(&[0x81, 0x80 | bad.len() as u8], bad) });
        let mut c = vec![0x81, bad.len() as u8];
        c.extend_from_slice(bad);
        neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1007, wire: c });
        // Also as close reason after valid 1000 code
        let mut reason = vec![0x03, 0xe8];
        reason.extend_from_slice(bad);
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1007, wire: make_masked(&[0x88, 0x80 | reason.len() as u8], &reason) });
    }
    // Single frame > MAX_FRAME (2 MiB + 1, header only) (RFC 6455 §7.4.1 1009)
    {
        let mut h = vec![0x82, 0xff];
        h.extend_from_slice(&((MAX_FRAME as u64) + 1).to_be_bytes());
        h.extend_from_slice(&mask);
        neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1009, wire: h });
    }

    // Class B1 (expect_peer = 1): RFC 6455 §5.2 forbids non-minimal lengths; Hirsel rejects (1002), tungstenite 0.30.0 accepts!
    neg.push(NegCase { role: 0, expect_peer: 1, hirsel_code: 1002, wire: make_masked(&[0x82, 0xfe, 0x00, 0x05], b"hello") });
    neg.push(NegCase { role: 1, expect_peer: 1, hirsel_code: 1002, wire: vec![0x82, 0x7e, 0x00, 0x05, b'h', b'e', b'l', b'l', b'o'] });
    neg.push(NegCase { role: 0, expect_peer: 1, hirsel_code: 1002, wire: make_masked(&[0x82, 0xff, 0, 0, 0, 0, 0, 0, 0, 5], b"hello") });
    neg.push(NegCase { role: 1, expect_peer: 1, hirsel_code: 1002, wire: vec![0x82, 0x7f, 0, 0, 0, 0, 0, 0, 0, 5, b'h', b'e', b'l', b'l', b'o'] });
    // Control frame with non-minimal 16-bit length <= 125 (RFC 6455 §5.2/§5.5): Hirsel rejects (1002), tungstenite accepts!
    neg.push(NegCase { role: 0, expect_peer: 1, hirsel_code: 1002, wire: make_masked(&[0x89, 0xfe, 0x00, 0x04], b"ping") });

    // Class B1b: 64-bit length with MSB bit 63 set (RFC 6455 §5.2): Hirsel rejects 1002 (protocol), tungstenite trips CapacityError (MessageTooLong)
    // With MAX_FRAME set, tungstenite does return Err(CapacityError), so expect_peer = 0 (both error, though different error class).
    neg.push(NegCase { role: 0, expect_peer: 0, hirsel_code: 1002, wire: make_masked(&[0x82, 0xff, 0x80, 0, 0, 0, 0, 0, 0, 0], b"") });
    neg.push(NegCase { role: 1, expect_peer: 0, hirsel_code: 1002, wire: vec![0x82, 0x7f, 0x80, 0, 0, 0, 0, 0, 0, 0] });

    // Class B2 (expect_peer = 2): Disallowed close codes (RFC 6455 §7.4.1): Hirsel rejects 1002, tungstenite returns Ok(Close(1002))!
    for code in [0u16, 999, 1004, 1005, 1006, 1015, 1016, 2999, 5000, 65535] {
        let b = code.to_be_bytes();
        neg.push(NegCase { role: 0, expect_peer: 2, hirsel_code: 1002, wire: make_masked(&[0x88, 0x82], &b) });
        neg.push(NegCase { role: 1, expect_peer: 2, hirsel_code: 1002, wire: vec![0x88, 0x02, b[0], b[1]] });
    }

    // Class B3 (expect_peer = 3): IANA-registered close code 1014 (Bad Gateway): Hirsel accepts (8), tungstenite rewrites to Ok(Close(1002))!
    {
        let b = 1014u16.to_be_bytes();
        neg.push(NegCase { role: 0, expect_peer: 3, hirsel_code: 8, wire: make_masked(&[0x88, 0x82], &b) });
        neg.push(NegCase { role: 1, expect_peer: 3, hirsel_code: 8, wire: vec![0x88, 0x02, b[0], b[1]] });
    }

    write_neg_pack(&root.join("negative.pack"), &neg);
}

fn ws_config(chunk_size: usize) -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(chunk_size)
        .write_buffer_size(FLUSH_THRESHOLD)
        .max_write_buffer_size(MAX_FRAME + FLUSH_THRESHOLD)
        .max_frame_size(Some(MAX_FRAME))
        .max_message_size(Some(MAX_FRAME))
}

#[inline(never)]
fn decode_row_timed(wire: &[u8], role: Role, chunk_size: usize, rounds: usize) -> (u64, u64, u64) {
    let mut units = 0u64;
    let mut bytes = 0u64;
    let mut acc = 0xcbf2_9ce4_8422_2325u64;
    let cfg = ws_config(chunk_size);
    let mut sink = vec![0u8; SINK_CAP];
    for _ in 0..rounds {
        let stream = MemStream::new(wire, chunk_size, &mut sink);
        let mut ws = WebSocket::from_raw_socket(stream, role, Some(cfg));
        loop {
            match ws.read() {
                Ok(Message::Text(s)) => {
                    let b = s.as_bytes();
                    acc = fold_msg(acc, 1, b);
                    units += 1;
                    bytes += b.len() as u64;
                }
                Ok(Message::Binary(b)) => {
                    acc = fold_msg(acc, 2, &b);
                    units += 1;
                    bytes += b.len() as u64;
                }
                Ok(Message::Ping(b)) => {
                    acc = fold_msg(acc, 9, &b);
                    units += 1;
                    bytes += b.len() as u64;
                }
                Ok(Message::Pong(b)) => {
                    acc = fold_msg(acc, 10, &b);
                    units += 1;
                    bytes += b.len() as u64;
                }
                Ok(Message::Close(_)) => break,
                Ok(Message::Frame(_)) => panic!("unexpected raw frame"),
                Err(tungstenite::Error::Protocol(
                    tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
                )) => break,
                Err(e) => panic!("unexpected decode error: {e:?}"),
            }
        }
        black_box(ws.get_ref().wire_bytes);
    }
    (units, bytes, acc)
}

fn decode_stream_sha256(wire: &[u8], role: Role, chunk_size: usize) -> (String, u64, u64) {
    let mut hasher = Sha256::new();
    let mut units = 0u64;
    let mut bytes = 0u64;
    let cfg = ws_config(chunk_size);
    let mut sink = vec![0u8; SINK_CAP];
    let stream = MemStream::new(wire, chunk_size, &mut sink);
    let mut ws = WebSocket::from_raw_socket(stream, role, Some(cfg));
    loop {
        match ws.read() {
            Ok(Message::Text(s)) => {
                let b = s.as_bytes();
                hasher.update([1u8]);
                hasher.update((b.len() as u64).to_le_bytes());
                hasher.update(b);
                units += 1;
                bytes += b.len() as u64;
            }
            Ok(Message::Binary(b)) => {
                hasher.update([2u8]);
                hasher.update((b.len() as u64).to_le_bytes());
                hasher.update(&b);
                units += 1;
                bytes += b.len() as u64;
            }
            Ok(Message::Ping(b)) => {
                hasher.update([9u8]);
                hasher.update((b.len() as u64).to_le_bytes());
                hasher.update(&b);
                units += 1;
                bytes += b.len() as u64;
            }
            Ok(Message::Pong(b)) => {
                hasher.update([10u8]);
                hasher.update((b.len() as u64).to_le_bytes());
                hasher.update(&b);
                units += 1;
                bytes += b.len() as u64;
            }
            Ok(Message::Close(_)) => break,
            Ok(Message::Frame(_)) => panic!("unexpected raw frame"),
            Err(tungstenite::Error::Protocol(
                tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
            )) => break,
            Err(e) => panic!("unexpected decode error: {e:?}"),
        }
    }
    let digest = format!("{:x}", hasher.finalize());
    (digest, units, bytes)
}

#[inline(never)]
fn encode_row_timed(items: &[PackItem], role: Role, rounds: usize) -> (u64, u64, u64, u64) {
    let mut units = 0u64;
    let mut bytes = 0u64;
    let mut wire_bytes = 0u64;
    let mut wire_fold = 0xcbf2_9ce4_8422_2325u64;
    let cfg = ws_config(16 * 1024);
    let mut sink = vec![0u8; SINK_CAP];
    for _ in 0..rounds {
        let stream = MemStream::new(&[], 16 * 1024, &mut sink);
        let mut ws = WebSocket::from_raw_socket(stream, role, Some(cfg));
        for item in items {
            let msg = if item.is_text {
                let txt = Utf8Bytes::try_from(item.data.clone()).unwrap();
                Message::Text(txt)
            } else {
                Message::Binary(item.data.clone())
            };
            ws.write(msg).unwrap();
            units += 1;
            bytes += item.data.len() as u64;
        }
        ws.flush().unwrap();
        let inner = ws.into_inner();
        wire_bytes += inner.wire_bytes;
        wire_fold = mix(wire_fold, inner.wire_fold);
    }
    (units, bytes, wire_bytes, wire_fold)
}

fn encode_pack_wire(items: &[PackItem], role: Role) -> Vec<u8> {
    let total: usize = items.iter().map(|i| i.data.len() + 14).sum();
    let cfg = ws_config(16 * 1024);
    let mut sink = vec![0u8; SINK_CAP];
    let stream = MemStream::new_recording(&[], 16 * 1024, &mut sink, total);
    let mut ws = WebSocket::from_raw_socket(stream, role, Some(cfg));
    for item in items {
        let msg = if item.is_text {
            Message::Text(Utf8Bytes::try_from(item.data.clone()).unwrap())
        } else {
            Message::Binary(item.data.clone())
        };
        ws.write(msg).unwrap();
    }
    ws.flush().unwrap();
    ws.into_inner().record_wire.unwrap()
}

fn check(root: &Path) {
    let decode_cases: &[(&str, &str, Role, usize)] = &[
        ("decode-srv-small-text", "srv_small_text.ws", Role::Server, 16_384),
        ("decode-cli-small-text", "cli_small_text.ws", Role::Client, 16_384),
        ("decode-srv-json-1k", "srv_json_1k.ws", Role::Server, 16_384),
        ("decode-srv-utf8-multi", "srv_utf8_multi.ws", Role::Server, 16_384),
        ("decode-srv-bin-64k", "srv_bin_64k.ws", Role::Server, 65_536),
        ("decode-srv-bin-1m", "srv_bin_1m.ws", Role::Server, 65_536),
        ("decode-cli-bin-64k", "cli_bin_64k.ws", Role::Client, 65_536),
        ("decode-srv-frag-1m-pings", "srv_frag_1m_pings.ws", Role::Server, 16_384),
        ("decode-srv-mtu-1460", "srv_mtu_1460.ws", Role::Server, 1_460),
    ];
    let mut dec_lines = String::new();
    for &(name, file, role, chunk) in decode_cases {
        let wire = fs::read(root.join(file)).unwrap();
        let (sha, units, bytes) = decode_stream_sha256(&wire, role, chunk);
        dec_lines.push_str(&format!("{name} {units} {bytes} {sha}\n"));
    }
    fs::write(root.join("peer.decode.sha256"), &dec_lines).unwrap();

    // Server encode exact wire hashes
    let mut enc_lines = String::new();
    for &(name, file) in &[
        ("encode-srv-small", "write_small.pack"),
        ("encode-srv-large", "write_large.pack"),
    ] {
        let items = read_pack(&root.join(file));
        let wire = encode_pack_wire(&items, Role::Server);
        let sha = format!("{:x}", Sha256::digest(&wire));
        enc_lines.push_str(&format!("{name} {} {} {sha}\n", items.len(), wire.len()));
    }
    fs::write(root.join("peer.encode_srv.sha256"), &enc_lines).unwrap();

    // Client encode (random masks): write wire file + decode back and verify payload SHA256
    let large_items = read_pack(&root.join("write_large.pack"));
    let cli_wire = encode_pack_wire(&large_items, Role::Client);
    fs::write(root.join("peer.cli_large.ws"), &cli_wire).unwrap();
    let (decoded_sha, dec_units, dec_bytes) = decode_stream_sha256(&cli_wire, Role::Server, 65_536);
    let mut orig_h = Sha256::new();
    for item in &large_items {
        orig_h.update([if item.is_text { 1u8 } else { 2u8 }]);
        orig_h.update((item.data.len() as u64).to_le_bytes());
        orig_h.update(&item.data);
    }
    let orig_sha = format!("{:x}", orig_h.finalize());
    assert_eq!(decoded_sha, orig_sha, "client write roundtrip mismatch");
    fs::write(
        root.join("peer.encode_cli.sha256"),
        format!("encode-cli-large {dec_units} {dec_bytes} {} {decoded_sha}\n", cli_wire.len()),
    )
    .unwrap();

    // Negative/refusal audit
    let negs = read_neg_pack(&root.join("negative.pack"));
    let mut ref_lines = String::new();
    let mut neg_sink = vec![0u8; SINK_CAP];
    for (idx, c) in negs.iter().enumerate() {
        let role = if c.role == 0 { Role::Server } else { Role::Client };
        let cfg = ws_config(4096);
        let stream = MemStream::new(&c.wire, 4096, &mut neg_sink);
        let mut ws = WebSocket::from_raw_socket(stream, role, Some(cfg));
        let outcome = match ws.read() {
            Ok(Message::Close(Some(cf))) => format!("ok_close:{}", u16::from(cf.code)),
            Ok(Message::Close(None)) => "ok_close:none".to_string(),
            Ok(Message::Text(_)) => "ok_text".to_string(),
            Ok(Message::Binary(_)) => "ok_bin".to_string(),
            Ok(Message::Ping(_)) => "ok_ping".to_string(),
            Ok(Message::Pong(_)) => "ok_pong".to_string(),
            Ok(Message::Frame(_)) => "ok_frame".to_string(),
            Err(_) => "reject".to_string(),
        };
        match c.expect_peer {
            0 => assert_eq!(outcome, "reject", "neg case {idx} expected reject, got {outcome}"),
            1 => assert!(outcome.starts_with("ok_"), "neg case {idx} expected tungstenite accept, got {outcome}"),
            2 | 3 => assert_eq!(outcome, "ok_close:1002", "neg case {idx} expected tungstenite close rewrite 1002, got {outcome}"),
            _ => panic!("bad expect_peer"),
        }
        ref_lines.push_str(&format!("{idx} {} {outcome}\n", c.expect_peer));
    }
    fs::write(root.join("peer.refusals.txt"), &ref_lines).unwrap();
}

fn cross_decode(root: &Path, wire_file: &str) {
    let wire = fs::read(root.join(wire_file)).unwrap();
    let (decoded_sha, units, bytes) = decode_stream_sha256(&wire, Role::Server, 65_536);
    let large_items = read_pack(&root.join("write_large.pack"));
    let mut orig_h = Sha256::new();
    for item in &large_items {
        orig_h.update([if item.is_text { 1u8 } else { 2u8 }]);
        orig_h.update((item.data.len() as u64).to_le_bytes());
        orig_h.update(&item.data);
    }
    let orig_sha = format!("{:x}", orig_h.finalize());
    assert_eq!(decoded_sha, orig_sha, "cross-decode mismatch on {wire_file}");
    assert_eq!(units as usize, large_items.len());
    println!("cross-decode ok: {wire_file} units={units} bytes={bytes} sha={decoded_sha}");
}

fn perf_ctl(dir: Option<&Path>, cmd: &[u8]) {
    let Some(dir) = dir else { return };
    let ctl = dir.join("perf.ctl");
    if !ctl.exists() {
        return;
    }
    let mut f = fs::OpenOptions::new().write(true).open(&ctl).unwrap();
    f.write_all(cmd).unwrap();
    drop(f);
    let mut a = [0u8; 5];
    fs::File::open(dir.join("perf.ack")).unwrap().read_exact(&mut a).unwrap();
    assert_eq!(&a, b"ack\n\0");
}

fn run_row(root: &Path, op: &str, rounds: usize, dir: Option<&Path>) {
    match op {
        "decode-srv-small-text"
        | "decode-cli-small-text"
        | "decode-srv-json-1k"
        | "decode-srv-utf8-multi"
        | "decode-srv-bin-64k"
        | "decode-srv-bin-1m"
        | "decode-cli-bin-64k"
        | "decode-srv-frag-1m-pings"
        | "decode-srv-mtu-1460" => {
            let (file, role, chunk) = match op {
                "decode-srv-small-text" => ("srv_small_text.ws", Role::Server, 16_384),
                "decode-cli-small-text" => ("cli_small_text.ws", Role::Client, 16_384),
                "decode-srv-json-1k" => ("srv_json_1k.ws", Role::Server, 16_384),
                "decode-srv-utf8-multi" => ("srv_utf8_multi.ws", Role::Server, 16_384),
                "decode-srv-bin-64k" => ("srv_bin_64k.ws", Role::Server, 65_536),
                "decode-srv-bin-1m" => ("srv_bin_1m.ws", Role::Server, 65_536),
                "decode-cli-bin-64k" => ("cli_bin_64k.ws", Role::Client, 65_536),
                "decode-srv-frag-1m-pings" => ("srv_frag_1m_pings.ws", Role::Server, 16_384),
                "decode-srv-mtu-1460" => ("srv_mtu_1460.ws", Role::Server, 1_460),
                _ => unreachable!(),
            };
            let wire = fs::read(root.join(file)).unwrap();
            perf_ctl(dir, b"enable\n");
            let t0 = Instant::now();
            let (units, bytes, acc) = decode_row_timed(&wire, role, chunk, rounds);
            let ns = t0.elapsed().as_nanos();
            perf_ctl(dir, b"disable\n");
            println!(
                "{{\"op\":\"{op}\",\"units\":{units},\"bytes\":{bytes},\"digest\":\"{acc:016x}\",\"kernel_ns\":{ns}}}"
            );
        }
        "encode-srv-small" | "encode-srv-large" | "encode-cli-large" => {
            let (file, role, fixed_digest) = match op {
                "encode-srv-small" => ("write_small.pack", Role::Server, true),
                "encode-srv-large" => ("write_large.pack", Role::Server, true),
                "encode-cli-large" => ("write_large.pack", Role::Client, false),
                _ => unreachable!(),
            };
            let items = read_pack(&root.join(file));
            perf_ctl(dir, b"enable\n");
            let t0 = Instant::now();
            let (units, bytes, wire_bytes, fold) = encode_row_timed(&items, role, rounds);
            let ns = t0.elapsed().as_nanos();
            perf_ctl(dir, b"disable\n");
            if fixed_digest {
                println!(
                    "{{\"op\":\"{op}\",\"units\":{units},\"bytes\":{bytes},\"wire_bytes\":{wire_bytes},\"digest\":\"{fold:016x}\",\"kernel_ns\":{ns}}}"
                );
            } else {
                black_box(fold);
                println!(
                    "{{\"op\":\"{op}\",\"units\":{units},\"bytes\":{bytes},\"wire_bytes\":{wire_bytes},\"mask_fold\":\"{fold:016x}\",\"kernel_ns\":{ns}}}"
                );
            }
        }
        _ => panic!("unknown op: {op}"),
    }
}

#[inline(never)]
fn harness_decode_timed(wire: &[u8], chunk_size: usize, rounds: usize, units_per_round: u64) -> (u64, u64, u64) {
    let mut acc = 0xcbf2_9ce4_8422_2325u64;
    let mut rx = vec![0u8; chunk_size];
    let mut sink = vec![0u8; SINK_CAP];
    let mut bytes = 0u64;
    for _ in 0..rounds {
        let mut stream = MemStream::new(wire, chunk_size, &mut sink);
        loop {
            let n = stream.read(&mut rx).unwrap();
            if n == 0 {
                break;
            }
            bytes += n as u64;
            acc = fold_msg(acc, 1, &rx[..n]);
        }
        for i in 0..units_per_round {
            let off = (i as usize) % rx.len().max(1);
            acc = fold_msg(acc, 1, &rx[off..off + 1]);
        }
    }
    (units_per_round * rounds as u64, bytes, black_box(acc))
}

#[inline(never)]
fn harness_encode_timed(items: &[PackItem], rounds: usize) -> (u64, u64, u64) {
    let mut sink = vec![0u8; SINK_CAP];
    let mut units = 0u64;
    let mut bytes = 0u64;
    let mut wire_fold = 0xcbf2_9ce4_8422_2325u64;
    for _ in 0..rounds {
        let mut stream = MemStream::new(&[], 16 * 1024, &mut sink);
        for item in items {
            let _ = stream.write(&item.data).unwrap();
            units += 1;
            bytes += item.data.len() as u64;
        }
        wire_fold = mix(wire_fold, stream.wire_fold);
    }
    (units, bytes, black_box(wire_fold))
}

fn run_harness(root: &Path, op: &str, rounds: usize, dir: Option<&Path>) {
    match op {
        "decode-srv-small-text"
        | "decode-cli-small-text"
        | "decode-srv-json-1k"
        | "decode-srv-utf8-multi"
        | "decode-srv-bin-64k"
        | "decode-srv-bin-1m"
        | "decode-cli-bin-64k"
        | "decode-srv-frag-1m-pings"
        | "decode-srv-mtu-1460" => {
            let (file, chunk, units_per_round) = match op {
                "decode-srv-small-text" => ("srv_small_text.ws", 16_384, 16_384),
                "decode-cli-small-text" => ("cli_small_text.ws", 16_384, 16_384),
                "decode-srv-json-1k" => ("srv_json_1k.ws", 16_384, 4_096),
                "decode-srv-utf8-multi" => ("srv_utf8_multi.ws", 16_384, 4_096),
                "decode-srv-bin-64k" => ("srv_bin_64k.ws", 65_536, 128),
                "decode-srv-bin-1m" => ("srv_bin_1m.ws", 65_536, 8),
                "decode-cli-bin-64k" => ("cli_bin_64k.ws", 65_536, 128),
                "decode-srv-frag-1m-pings" => ("srv_frag_1m_pings.ws", 16_384, 1_312),
                "decode-srv-mtu-1460" => ("srv_mtu_1460.ws", 1_460, 8_192),
                _ => unreachable!(),
            };
            let wire = fs::read(root.join(file)).unwrap();
            perf_ctl(dir, b"enable\n");
            let t0 = Instant::now();
            let (units, bytes, acc) = harness_decode_timed(&wire, chunk, rounds, units_per_round);
            let ns = t0.elapsed().as_nanos();
            perf_ctl(dir, b"disable\n");
            println!(
                "{{\"op\":\"harness-{op}\",\"units\":{units},\"bytes\":{bytes},\"digest\":\"{acc:016x}\",\"kernel_ns\":{ns}}}"
            );
        }
        "encode-srv-small" | "encode-srv-large" | "encode-cli-large" => {
            let file = if op == "encode-srv-small" {
                "write_small.pack"
            } else {
                "write_large.pack"
            };
            let items = read_pack(&root.join(file));
            perf_ctl(dir, b"enable\n");
            let t0 = Instant::now();
            let (units, bytes, fold) = harness_encode_timed(&items, rounds);
            let ns = t0.elapsed().as_nanos();
            perf_ctl(dir, b"disable\n");
            println!(
                "{{\"op\":\"harness-{op}\",\"units\":{units},\"bytes\":{bytes},\"digest\":\"{fold:016x}\",\"kernel_ns\":{ns}}}"
            );
        }
        _ => panic!("unknown harness op: {op}"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        panic!("usage: peer <root> <generate|check|cross-decode|harness|row> [args...]");
    }
    let root = PathBuf::from(&args[1]);
    match args[2].as_str() {
        "generate" => generate(&root),
        "check" => check(&root),
        "cross-decode" => cross_decode(&root, &args[3]),
        "harness" => {
            let op = &args[3];
            let rounds: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1);
            let dir = args.get(5).map(PathBuf::from);
            run_harness(&root, op, rounds, dir.as_deref());
        }
        op => {
            let rounds: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
            let dir = args.get(4).map(PathBuf::from);
            run_row(&root, op, rounds, dir.as_deref());
        }
    }
}
