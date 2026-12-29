use crc::{CRC_32_ISO_HDLC, Crc};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

const SEED: u64 = 0x5354554e;
const COOKIE: u32 = 0x2112_a442;
const CRC_MASK: u32 = 0x5354_554e;
const CRC32: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);

const NUM_KEYS: usize = 64;
const N_REQ: usize = 32768;
const N_OK_V4: usize = 32768;
const N_OK_V6: usize = 24576;
const N_ERR: usize = 16384;
const N_UNK: usize = 24576;
const N_LONG_SHA1: usize = 16384;
const N_SHA256: usize = 16384;
const N_WRITE_REQ: usize = 32768;
const N_WRITE_OK: usize = 32768;
const N_REFUSE: usize = 1024;
const N_REFUSE_RFC: usize = 256;
const N_ICE: usize = 16384;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn u32(&mut self) -> u32 {
        self.next() as u32
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const ICE_CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+/";

fn gen_ice_text(rng: &mut Rng, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push(ICE_CHARS[rng.below(ICE_CHARS.len())]);
    }
    out
}

// Standalone RFC 6234 SHA-256 and HMAC-SHA256 for corpus generation (no extra crates).
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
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
                .wrapping_add(SHA256_K[i])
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
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    for b in k {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = [0u8; 96];
    for i in 0..64 {
        outer[i] = k[i] ^ 0x5c;
    }
    outer[64..96].copy_from_slice(&inner_hash);
    sha256(&outer)
}

fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).unwrap();
    mac.update(data);
    mac.finalize().into_bytes().into()
}

fn pad4(n: usize) -> usize {
    (n + 3) & !3
}

fn push_attr(pkt: &mut Vec<u8>, kind: u16, val: &[u8], pad_byte: u8) {
    pkt.extend_from_slice(&kind.to_be_bytes());
    pkt.extend_from_slice(&(val.len() as u16).to_be_bytes());
    pkt.extend_from_slice(val);
    let pad = pad4(val.len()) - val.len();
    for _ in 0..pad {
        pkt.push(pad_byte);
    }
}

fn finish_sha1_fp(pkt: &mut Vec<u8>, key: &[u8], add_fp: bool) {
    let mi_len = (pkt.len() - 20 + 24) as u16;
    pkt[2..4].copy_from_slice(&mi_len.to_be_bytes());
    let tag = hmac_sha1(key, pkt);
    pkt.extend_from_slice(&0x0008u16.to_be_bytes());
    pkt.extend_from_slice(&20u16.to_be_bytes());
    pkt.extend_from_slice(&tag);
    if add_fp {
        let fp_len = (pkt.len() - 20 + 8) as u16;
        pkt[2..4].copy_from_slice(&fp_len.to_be_bytes());
        let crc = CRC32.checksum(pkt) ^ CRC_MASK;
        pkt.extend_from_slice(&0x8028u16.to_be_bytes());
        pkt.extend_from_slice(&4u16.to_be_bytes());
        pkt.extend_from_slice(&crc.to_be_bytes());
    }
}

fn finish_sha256_fp(pkt: &mut Vec<u8>, key: &[u8], add_fp: bool) {
    let mi_len = (pkt.len() - 20 + 36) as u16;
    pkt[2..4].copy_from_slice(&mi_len.to_be_bytes());
    let tag = hmac_sha256(key, pkt);
    pkt.extend_from_slice(&0x001cu16.to_be_bytes());
    pkt.extend_from_slice(&32u16.to_be_bytes());
    pkt.extend_from_slice(&tag);
    if add_fp {
        let fp_len = (pkt.len() - 20 + 8) as u16;
        pkt[2..4].copy_from_slice(&fp_len.to_be_bytes());
        let crc = CRC32.checksum(pkt) ^ CRC_MASK;
        pkt.extend_from_slice(&0x8028u16.to_be_bytes());
        pkt.extend_from_slice(&4u16.to_be_bytes());
        pkt.extend_from_slice(&crc.to_be_bytes());
    }
}

fn start_pkt(msg_type: u16, tx_hi: u32, tx_lo: u64) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(128);
    pkt.extend_from_slice(&msg_type.to_be_bytes());
    pkt.extend_from_slice(&0u16.to_be_bytes());
    pkt.extend_from_slice(&COOKIE.to_be_bytes());
    pkt.extend_from_slice(&tx_hi.to_be_bytes());
    pkt.extend_from_slice(&tx_lo.to_be_bytes());
    pkt
}

fn xor_v4_attr(ip: [u8; 4], port: u16) -> [u8; 8] {
    let mut out = [0u8; 8];
    out[1] = 1;
    out[2..4].copy_from_slice(&(port ^ 0x2112).to_be_bytes());
    let cookie = COOKIE.to_be_bytes();
    for i in 0..4 {
        out[4 + i] = ip[i] ^ cookie[i];
    }
    out
}

fn xor_v6_attr(ip: [u8; 16], port: u16, tx_hi: u32, tx_lo: u64) -> [u8; 20] {
    let mut out = [0u8; 20];
    out[1] = 2;
    out[2..4].copy_from_slice(&(port ^ 0x2112).to_be_bytes());
    let mut mask = [0u8; 16];
    mask[0..4].copy_from_slice(&COOKIE.to_be_bytes());
    mask[4..8].copy_from_slice(&tx_hi.to_be_bytes());
    mask[8..16].copy_from_slice(&tx_lo.to_be_bytes());
    for i in 0..16 {
        out[4 + i] = ip[i] ^ mask[i];
    }
    out
}

struct KeyEntry {
    ufrag: Vec<u8>,
    short_key: Vec<u8>,
    long_md5: [u8; 16],
    long_sha256: [u8; 32],
}

fn write_pkt_entry(w: &mut BufWriter<File>, key_idx: u16, pkt: &[u8]) {
    w.write_all(&key_idx.to_le_bytes()).unwrap();
    w.write_all(&(pkt.len() as u16).to_le_bytes()).unwrap();
    w.write_all(pkt).unwrap();
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let dir = if args.len() > 1 { &args[1] } else { "." };
    let out_dir = Path::new(dir);
    fs::create_dir_all(out_dir).unwrap();

    let mut rng = Rng(SEED);

    // 1. Keys
    let mut keys = Vec::with_capacity(NUM_KEYS);
    for i in 0..NUM_KEYS {
        let (ufrag, short_key) = if i == 0 {
            (b"lite0001".to_vec(), b"LocalPassword1234567890A".to_vec())
        } else {
            let ulen = 4 + rng.below(9);
            let klen = 22 + rng.below(11);
            (gen_ice_text(&mut rng, ulen), gen_ice_text(&mut rng, klen))
        };
        let mut long_md5 = [0u8; 16];
        for chunk in long_md5.chunks_exact_mut(8) {
            chunk.copy_from_slice(&rng.next().to_le_bytes());
        }
        let mut long_sha256 = [0u8; 32];
        for chunk in long_sha256.chunks_exact_mut(8) {
            chunk.copy_from_slice(&rng.next().to_le_bytes());
        }
        keys.push(KeyEntry {
            ufrag,
            short_key,
            long_md5,
            long_sha256,
        });
    }

    {
        let mut w = BufWriter::new(File::create(out_dir.join("keys.bin")).unwrap());
        w.write_all(&(NUM_KEYS as u32).to_le_bytes()).unwrap();
        for k in &keys {
            w.write_all(&(k.short_key.len() as u16).to_le_bytes()).unwrap();
            w.write_all(&k.short_key).unwrap();
            w.write_all(&k.long_md5).unwrap();
            w.write_all(&k.long_sha256).unwrap();
        }
    }

    // 2. req.bin (32,768 ICE Binding requests)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("req.bin")).unwrap());
        w.write_all(&(N_REQ as u32).to_le_bytes()).unwrap();
        for i in 0..N_REQ {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let remote_len = 4 + rng.below(29);
            let mut uname = keys[key_idx].ufrag.clone();
            uname.push(b':');
            uname.extend_from_slice(&gen_ice_text(&mut rng, remote_len));
            let prio = 1 + (rng.u32() % 0x7eff_fffe);
            let controlling = (rng.next() & 1) != 0;
            let nominate = controlling && ((rng.next() & 1) != 0);
            let tie = rng.next();
            let pad_byte = if (i & 7) == 0 { 0x20 } else { 0x00 };

            let mut pkt = start_pkt(0x0001, tx_hi, tx_lo);
            push_attr(&mut pkt, 0x0006, &uname, pad_byte);
            let role_kind = if controlling { 0x802a } else { 0x8029 };
            if (i & 1) == 0 {
                push_attr(&mut pkt, 0x0024, &prio.to_be_bytes(), 0);
                push_attr(&mut pkt, role_kind, &tie.to_be_bytes(), 0);
            } else {
                push_attr(&mut pkt, role_kind, &tie.to_be_bytes(), 0);
                push_attr(&mut pkt, 0x0024, &prio.to_be_bytes(), 0);
            }
            if nominate {
                push_attr(&mut pkt, 0x0025, &[], 0);
            }
            finish_sha1_fp(&mut pkt, &keys[key_idx].short_key, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 3. ok_v4.bin (32,768 Binding success IPv4)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("ok_v4.bin")).unwrap());
        w.write_all(&(N_OK_V4 as u32).to_le_bytes()).unwrap();
        for _ in 0..N_OK_V4 {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let ip = rng.u32().to_be_bytes();
            let port = 1024 + (rng.u32() % 64000) as u16;
            let mut pkt = start_pkt(0x0101, tx_hi, tx_lo);
            let x = xor_v4_attr(ip, port);
            push_attr(&mut pkt, 0x0020, &x, 0);
            finish_sha1_fp(&mut pkt, &keys[key_idx].short_key, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 4. ok_v6.bin (24,576 Binding success IPv6)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("ok_v6.bin")).unwrap());
        w.write_all(&(N_OK_V6 as u32).to_le_bytes()).unwrap();
        for _ in 0..N_OK_V6 {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let mut ip = [0u8; 16];
            ip[0..8].copy_from_slice(&rng.next().to_be_bytes());
            ip[8..16].copy_from_slice(&rng.next().to_be_bytes());
            let port = 1024 + (rng.u32() % 64000) as u16;
            let mut pkt = start_pkt(0x0101, tx_hi, tx_lo);
            let x = xor_v6_attr(ip, port, tx_hi, tx_lo);
            push_attr(&mut pkt, 0x0020, &x, 0);
            finish_sha1_fp(&mut pkt, &keys[key_idx].short_key, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 5. err.bin (16,384 Binding error responses)
    {
        let codes: [(u16, &[u8]); 6] = [
            (400, b"Bad Request"),
            (401, b"Unauthorized"),
            (487, b"Role Conflict"),
            (400, b""),
            (401, b"Unauth!"),
            (487, b"Role Conflict \xc3\xa9"),
        ];
        let mut w = BufWriter::new(File::create(out_dir.join("err.bin")).unwrap());
        w.write_all(&(N_ERR as u32).to_le_bytes()).unwrap();
        for _ in 0..N_ERR {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let (code, reason) = codes[rng.below(codes.len())];
            let mut pkt = start_pkt(0x0111, tx_hi, tx_lo);
            let mut val = Vec::with_capacity(4 + reason.len());
            val.push(0);
            val.push(0);
            val.push((code / 100) as u8);
            val.push((code % 100) as u8);
            val.extend_from_slice(reason);
            push_attr(&mut pkt, 0x0009, &val, 0);
            finish_sha1_fp(&mut pkt, &keys[key_idx].short_key, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 6. unk.bin (24,576 Binding requests with 4..8 unknown comprehension-optional attributes)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("unk.bin")).unwrap());
        w.write_all(&(N_UNK as u32).to_le_bytes()).unwrap();
        for _ in 0..N_UNK {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let remote_len = 4 + rng.below(16);
            let mut uname = keys[key_idx].ufrag.clone();
            uname.push(b':');
            uname.extend_from_slice(&gen_ice_text(&mut rng, remote_len));
            let prio = 1 + (rng.u32() % 0x7eff_fffe);
            let tie = rng.next();
            let mut pkt = start_pkt(0x0001, tx_hi, tx_lo);
            let n_unk = 4 + rng.below(5);
            for j in 0..n_unk {
                let kind = 0x8030u16 + (rng.below(48) as u16);
                let len = 1 + rng.below(27);
                let mut val = vec![0u8; len];
                for b in &mut val {
                    *b = (rng.next() & 0xff) as u8;
                }
                let pad_b = if (j & 1) == 1 { 0x55 } else { 0 };
                push_attr(&mut pkt, kind, &val, pad_b);
            }
            push_attr(&mut pkt, 0x0006, &uname, 0);
            push_attr(&mut pkt, 0x0024, &prio.to_be_bytes(), 0);
            push_attr(&mut pkt, 0x802a, &tie.to_be_bytes(), 0);
            finish_sha1_fp(&mut pkt, &keys[key_idx].short_key, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 7. long_sha1.bin (16,384 long-term SHA-1 requests)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("long_sha1.bin")).unwrap());
        w.write_all(&(N_LONG_SHA1 as u32).to_le_bytes()).unwrap();
        for _ in 0..N_LONG_SHA1 {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let ulen = 8 + rng.below(17);
            let uname = gen_ice_text(&mut rng, ulen);
            let nlen = 12 + rng.below(21);
            let nonce = gen_ice_text(&mut rng, nlen);
            let mut pkt = start_pkt(0x0001, tx_hi, tx_lo);
            push_attr(&mut pkt, 0x0006, &uname, 0);
            push_attr(&mut pkt, 0x0014, b"example.org", 0);
            push_attr(&mut pkt, 0x0015, &nonce, 0);
            finish_sha1_fp(&mut pkt, &keys[key_idx].long_md5, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 8. sha256.bin (16,384 SHA-256 authenticated requests)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("sha256.bin")).unwrap());
        w.write_all(&(N_SHA256 as u32).to_le_bytes()).unwrap();
        for _ in 0..N_SHA256 {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let ulen = 8 + rng.below(17);
            let uname = gen_ice_text(&mut rng, ulen);
            let nlen = 12 + rng.below(21);
            let nonce = gen_ice_text(&mut rng, nlen);
            let mut pkt = start_pkt(0x0001, tx_hi, tx_lo);
            push_attr(&mut pkt, 0x0006, &uname, 0);
            push_attr(&mut pkt, 0x0014, b"example.org", 0);
            push_attr(&mut pkt, 0x0015, &nonce, 0);
            finish_sha256_fp(&mut pkt, &keys[key_idx].short_key, true);
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 9. write_req.bin (32,768 specs)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("write_req.bin")).unwrap());
        w.write_all(&(N_WRITE_REQ as u32).to_le_bytes()).unwrap();
        for _ in 0..N_WRITE_REQ {
            let key_idx = rng.below(NUM_KEYS) as u16;
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let controlling = (rng.next() & 1) != 0;
            let nominate = controlling && ((rng.next() & 1) != 0);
            let flags: u8 = (if controlling { 1 } else { 0 }) | (if nominate { 2 } else { 0 });
            let remote_len = 4 + rng.below(29);
            let mut uname = keys[key_idx as usize].ufrag.clone();
            uname.push(b':');
            uname.extend_from_slice(&gen_ice_text(&mut rng, remote_len));
            let prio = 1 + (rng.u32() % 0x7eff_fffe);
            let tie = rng.next();
            w.write_all(&tx_hi.to_le_bytes()).unwrap();
            w.write_all(&tx_lo.to_le_bytes()).unwrap();
            w.write_all(&key_idx.to_le_bytes()).unwrap();
            w.write_all(&[flags, uname.len() as u8]).unwrap();
            w.write_all(&prio.to_le_bytes()).unwrap();
            w.write_all(&tie.to_le_bytes()).unwrap();
            w.write_all(&uname).unwrap();
        }
    }

    // 10. write_ok.bin (32,768 specs: 50% v4, 50% v6)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("write_ok.bin")).unwrap());
        w.write_all(&(N_WRITE_OK as u32).to_le_bytes()).unwrap();
        for i in 0..N_WRITE_OK {
            let key_idx = rng.below(NUM_KEYS) as u16;
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let v6 = (i & 1) == 1;
            let family: u8 = if v6 { 6 } else { 4 };
            let port = 1024 + (rng.u32() % 64000) as u16;
            w.write_all(&tx_hi.to_le_bytes()).unwrap();
            w.write_all(&tx_lo.to_le_bytes()).unwrap();
            w.write_all(&key_idx.to_le_bytes()).unwrap();
            w.write_all(&[family, 0]).unwrap();
            w.write_all(&port.to_le_bytes()).unwrap();
            w.write_all(&0u16.to_le_bytes()).unwrap();
            if v6 {
                w.write_all(&rng.next().to_be_bytes()).unwrap();
                w.write_all(&rng.next().to_be_bytes()).unwrap();
            } else {
                w.write_all(&rng.u32().to_be_bytes()).unwrap();
            }
        }
    }

    // 11. refuse.bin (1,024 packets rejected by BOTH stun_ice.verify and str0m parse+crc+verify)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("refuse.bin")).unwrap());
        w.write_all(&(N_REFUSE as u32).to_le_bytes()).unwrap();
        for i in 0..N_REFUSE {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let mut uname = keys[key_idx].ufrag.clone();
            uname.push(b':');
            uname.extend_from_slice(&gen_ice_text(&mut rng, 6));
            let prio = 0x6e00_01ffu32;
            let tie = rng.next();
            let mut pkt = start_pkt(0x0001, tx_hi, tx_lo);
            push_attr(&mut pkt, 0x0006, &uname, 0);
            push_attr(&mut pkt, 0x0024, &prio.to_be_bytes(), 0);
            push_attr(&mut pkt, 0x802a, &tie.to_be_bytes(), 0);
            finish_sha1_fp(&mut pkt, &keys[key_idx].short_key, true);

            match i % 8 {
                0 => {
                    // Truncated header (< 20 bytes)
                    let cut = rng.below(20);
                    pkt.truncate(cut);
                }
                1 => {
                    // Wrong magic cookie
                    pkt[4 + (i % 4)] ^= 1;
                }
                2 => {
                    // Unaligned length or length mismatch
                    if (i & 8) == 0 {
                        pkt[3] |= 1;
                    } else {
                        pkt[3] = pkt[3].wrapping_add(4);
                    }
                }
                3 => {
                    // Truncated TLV attribute (claim attr len past end)
                    pkt[22] = 0x02;
                    pkt[23] = 0x00;
                }
                4 => {
                    // Bad attribute length (PRIORITY != 4, or MI != 20, or FP != 4, or ICE-CONTROLLING != 8)
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0006, &uname, 0);
                    match (i / 8) % 4 {
                        0 => push_attr(&mut p, 0x0024, &[1, 2, 3], 0),
                        1 => push_attr(&mut p, 0x802a, &[1, 2, 3, 4], 0),
                        2 => push_attr(&mut p, 0x0025, &[1, 2, 3, 4], 0),
                        _ => push_attr(&mut p, 0x0008, &[0u8; 16], 0),
                    }
                    let body = (p.len() - 20) as u16;
                    p[2..4].copy_from_slice(&body.to_be_bytes());
                    pkt = p;
                }
                5 => {
                    // Invalid UTF-8 in USERNAME
                    let mut bad_u = uname.clone();
                    bad_u[0] = 0xff;
                    bad_u[1] = 0xfe;
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0006, &bad_u, 0);
                    push_attr(&mut p, 0x0024, &prio.to_be_bytes(), 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    pkt = p;
                }
                6 => {
                    // Tampered FINGERPRINT CRC-32
                    let last = pkt.len() - 1;
                    pkt[last] ^= 0x01;
                }
                _ => {
                    // Tampered MESSAGE-INTEGRITY tag (with valid recomputed FINGERPRINT!)
                    let tag_pos = pkt.len() - 8 - 20 + (i % 20);
                    pkt[tag_pos] ^= 0x80;
                    let fp_at = pkt.len() - 8;
                    let crc = CRC32.checksum(&pkt[..fp_at]) ^ CRC_MASK;
                    pkt[fp_at + 4..fp_at + 8].copy_from_slice(&crc.to_be_bytes());
                }
            }
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 12. refuse_rfc.bin (256 RFC-divergent packets for oracle classification)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("refuse_rfc.bin")).unwrap());
        w.write_all(&(N_REFUSE_RFC as u32).to_le_bytes()).unwrap();
        for i in 0..N_REFUSE_RFC {
            let key_idx = rng.below(NUM_KEYS);
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let mut uname = keys[key_idx].ufrag.clone();
            uname.push(b':');
            uname.extend_from_slice(&gen_ice_text(&mut rng, 6));
            let prio = 0x6e00_01ffu32;
            let tie = rng.next();

            let pkt = match i % 8 {
                0 => {
                    // Non-zero top 2 bits (RFC 8489 §5: MUST reject; str0m masks)
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0006, &uname, 0);
                    push_attr(&mut p, 0x0024, &prio.to_be_bytes(), 0);
                    push_attr(&mut p, 0x802a, &tie.to_be_bytes(), 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    p[0] |= 0x40;
                    let fp_at = p.len() - 8;
                    let crc = CRC32.checksum(&p[..fp_at]) ^ CRC_MASK;
                    p[fp_at + 4..fp_at + 8].copy_from_slice(&crc.to_be_bytes());
                    p
                }
                1 => {
                    // Unknown comprehension-required attr 0x0042 (RFC 8489 §14: MUST reject; str0m ignores)
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0042, b"abcd", 0);
                    push_attr(&mut p, 0x0006, &uname, 0);
                    push_attr(&mut p, 0x0024, &prio.to_be_bytes(), 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    p
                }
                2 => {
                    // XOR-MAPPED-ADDRESS length 12 (IPv4) followed by MI (RFC 8489 §14.2: MUST reject; str0m ignores attr len)
                    let mut p = start_pkt(0x0101, tx_hi, tx_lo);
                    let mut x = [0u8; 12];
                    x[..8].copy_from_slice(&xor_v4_attr([192, 0, 2, 1], 32853));
                    push_attr(&mut p, 0x0020, &x, 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    p
                }
                3 => {
                    // MESSAGE-INTEGRITY at offset 0 (RFC 8489 valid; str0m treats offset 0 as missing)
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    p
                }
                4 => {
                    // Plain STUN Binding request without USERNAME/PRIORITY/MI (RFC 8489 valid; str0m rejects)
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    let fp_len = 8u16;
                    p[2..4].copy_from_slice(&fp_len.to_be_bytes());
                    let crc = CRC32.checksum(&p) ^ CRC_MASK;
                    p.extend_from_slice(&0x8028u16.to_be_bytes());
                    p.extend_from_slice(&4u16.to_be_bytes());
                    p.extend_from_slice(&crc.to_be_bytes());
                    p
                }
                5 => {
                    // ERROR-CODE with non-zero reserved bits (RFC 8489 §14.8: MUST ignore; str0m rejects)
                    let mut p = start_pkt(0x0111, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0009, &[0x12, 0x34, 0x84, 0x57], 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    p
                }
                6 => {
                    // ERROR-CODE with number = 150 (> 99) (RFC 8489 §14.8: MUST reject; str0m mods by 100)
                    let mut p = start_pkt(0x0111, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0009, &[0, 0, 4, 150], 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    p
                }
                _ => {
                    // FINGERPRINT not last attribute (RFC 8489 §14.7: MUST be last; str0m accepts)
                    let mut p = start_pkt(0x0001, tx_hi, tx_lo);
                    push_attr(&mut p, 0x0006, &uname, 0);
                    push_attr(&mut p, 0x0024, &prio.to_be_bytes(), 0);
                    finish_sha1_fp(&mut p, &keys[key_idx].short_key, true);
                    push_attr(&mut p, 0x8022, b"tail", 0);
                    let total = (p.len() - 20) as u16;
                    p[2..4].copy_from_slice(&total.to_be_bytes());
                    p
                }
            };
            write_pkt_entry(&mut w, key_idx as u16, &pkt);
        }
    }

    // 13. ice_req.bin (16,384 valid ICE-Lite checks for key 0)
    {
        let mut w = BufWriter::new(File::create(out_dir.join("ice_req.bin")).unwrap());
        w.write_all(&(N_ICE as u32).to_le_bytes()).unwrap();
        for i in 0..N_ICE {
            let tx_hi = rng.u32();
            let tx_lo = rng.next();
            let mut uname = keys[0].ufrag.clone();
            uname.push(b':');
            uname.extend_from_slice(&gen_ice_text(&mut rng, 8));
            let prio = 1 + (rng.u32() % 0x7eff_fffe);
            let nominate = (i & 1) == 1;
            let controlling = nominate || ((rng.next() & 1) != 0);
            let tie = rng.next();
            let mut pkt = start_pkt(0x0001, tx_hi, tx_lo);
            push_attr(&mut pkt, 0x0006, &uname, 0);
            push_attr(&mut pkt, 0x0024, &prio.to_be_bytes(), 0);
            let role_kind = if controlling { 0x802a } else { 0x8029 };
            push_attr(&mut pkt, role_kind, &tie.to_be_bytes(), 0);
            if nominate {
                push_attr(&mut pkt, 0x0025, &[], 0);
            }
            finish_sha1_fp(&mut pkt, &keys[0].short_key, true);
            write_pkt_entry(&mut w, 0, &pkt);
        }
    }
}
