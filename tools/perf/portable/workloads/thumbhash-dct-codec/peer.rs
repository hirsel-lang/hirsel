extern crate thumbhash;

mod corpus;

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process;
use std::time::Instant;

use corpus::{
    CORPUS_MAGIC, NEGATIVE_COUNT, NEGATIVE_MAGIC, SHORT_HEADER, TIER_ALPHA, TIER_LOWRES,
    TIER_OPAQUE, TOTAL_IMAGES, TRUNCATED_AC, ZERO_DIMENSION,
};

struct Sha256 {
    h: [u32; 8],
    total: u64,
    block: [u8; 64],
    used: usize,
}

const SHA_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            total: 0,
            block: [0; 64],
            used: 0,
        }
    }

    fn compress(&mut self, p: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([p[4 * i], p[4 * i + 1], p[4 * i + 2], p[4 * i + 3]]);
        }
        for i in 16..64 {
            let a = w[i - 15];
            let b = w[i - 2];
            w[i] = w[i - 16]
                .wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3))
                .wrapping_add(w[i - 7])
                .wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10));
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.used > 0 {
            let take = (64 - self.used).min(data.len());
            self.block[self.used..self.used + take].copy_from_slice(&data[..take]);
            self.used += take;
            data = &data[take..];
            if self.used == 64 {
                let blk = self.block;
                self.compress(&blk);
                self.used = 0;
            }
        }
        while data.len() >= 64 {
            let mut blk = [0u8; 64];
            blk.copy_from_slice(&data[..64]);
            self.compress(&blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.used = data.len();
        }
    }

    fn hex(mut self) -> String {
        let bits = self.total * 8;
        self.block[self.used] = 0x80;
        self.used += 1;
        if self.used > 56 {
            for b in &mut self.block[self.used..64] {
                *b = 0;
            }
            let blk = self.block;
            self.compress(&blk);
            self.used = 0;
        }
        for b in &mut self.block[self.used..56] {
            *b = 0;
        }
        self.block[56..64].copy_from_slice(&bits.to_be_bytes());
        let blk = self.block;
        self.compress(&blk);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for word in self.h {
            for byte in word.to_be_bytes() {
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 15) as usize] as char);
            }
        }
        out
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut s = Sha256::new();
    s.update(data);
    s.hex()
}

fn die(msg: &str) -> ! {
    eprintln!("thumbhash peer: {msg}");
    process::exit(1);
}

fn has_perf_ctl(dir: Option<&str>) -> Option<&str> {
    let d = dir?;
    if d.is_empty() {
        return None;
    }
    if Path::new(d).join("perf.ctl").exists() {
        Some(d)
    } else {
        None
    }
}

fn perf_ctl(dir: Option<&str>, cmd: &str) {
    let Some(d) = dir else { return };
    let ctl_path = Path::new(d).join("perf.ctl");
    let ack_path = Path::new(d).join("perf.ack");
    let mut ctl = OpenOptions::new()
        .write(true)
        .open(&ctl_path)
        .unwrap_or_else(|e| die(&format!("open perf.ctl: {e}")));
    ctl.write_all(cmd.as_bytes())
        .unwrap_or_else(|e| die(&format!("write perf.ctl: {e}")));
    drop(ctl);
    let mut ack = File::open(&ack_path).unwrap_or_else(|e| die(&format!("open perf.ack: {e}")));
    let mut buf = [0u8; 5];
    ack.read_exact(&mut buf)
        .unwrap_or_else(|e| die(&format!("read perf.ack: {e}")));
    if &buf != b"ack\n\0" {
        die("perf did not acknowledge");
    }
}

struct Case {
    width: u32,
    height: u32,
    tier: u8,
    has_alpha: bool,
    rgba: Vec<u8>,
    hash: Vec<u8>,
}

struct Negative {
    class_id: u8,
    bytes: Vec<u8>,
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn get_u32(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
}

fn generate_cmd(dir: &Path) {
    let images = corpus::generate_images();
    let mut corpus_bin = Vec::with_capacity(68 * 1024 * 1024);
    put_u32(&mut corpus_bin, CORPUS_MAGIC);
    put_u32(&mut corpus_bin, images.len() as u32);

    let mut raw_rgba = Vec::with_capacity(66 * 1024 * 1024);
    let mut encoded_all = Vec::with_capacity(128 * 1024);
    let mut decoded_all = Vec::with_capacity(16 * 1024 * 1024);
    let mut valid_hashes = Vec::with_capacity(images.len());

    for img in &images {
        let hash = thumbhash::rgba_to_thumb_hash(img.width as usize, img.height as usize, &img.rgba);
        let (dw, dh, dec_rgba) = thumbhash::thumb_hash_to_rgba(&hash)
            .unwrap_or_else(|_| die("reference decode failed during generate"));
        if dw == 0 || dh == 0 {
            die("reference decode produced zero dimension");
        }
        put_u32(&mut corpus_bin, img.width);
        put_u32(&mut corpus_bin, img.height);
        corpus_bin.push(img.tier);
        corpus_bin.push(if img.has_alpha { 1 } else { 0 });
        put_u32(&mut corpus_bin, img.rgba.len() as u32);
        put_u32(&mut corpus_bin, hash.len() as u32);
        corpus_bin.extend_from_slice(&img.rgba);
        corpus_bin.extend_from_slice(&hash);

        raw_rgba.extend_from_slice(&img.rgba);
        put_u32(&mut encoded_all, hash.len() as u32);
        encoded_all.extend_from_slice(&hash);
        put_u32(&mut decoded_all, dw as u32);
        put_u32(&mut decoded_all, dh as u32);
        put_u32(&mut decoded_all, dec_rgba.len() as u32);
        decoded_all.extend_from_slice(&dec_rgba);

        valid_hashes.push(hash);
    }

    let negatives = corpus::generate_negatives(&valid_hashes);
    let mut neg_bin = Vec::with_capacity(4096);
    put_u32(&mut neg_bin, NEGATIVE_MAGIC);
    put_u32(&mut neg_bin, negatives.len() as u32);
    for neg in &negatives {
        neg_bin.push(neg.class_id);
        put_u32(&mut neg_bin, neg.bytes.len() as u32);
        neg_bin.extend_from_slice(&neg.bytes);
    }

    fs::write(dir.join("corpus.bin"), &corpus_bin).unwrap_or_else(|e| die(&format!("write corpus.bin: {e}")));
    fs::write(dir.join("negative.bin"), &neg_bin).unwrap_or_else(|e| die(&format!("write negative.bin: {e}")));
    fs::write(dir.join("raw.rgba"), &raw_rgba).unwrap_or_else(|e| die(&format!("write raw.rgba: {e}")));
    fs::write(dir.join("encoded.thumbhash"), &encoded_all)
        .unwrap_or_else(|e| die(&format!("write encoded.thumbhash: {e}")));
    fs::write(dir.join("decoded.rgba"), &decoded_all)
        .unwrap_or_else(|e| die(&format!("write decoded.rgba: {e}")));
}

fn load_corpus(dir: &Path) -> Vec<Case> {
    let raw = fs::read(dir.join("corpus.bin")).unwrap_or_else(|e| die(&format!("read corpus.bin: {e}")));
    if raw.len() < 8 || get_u32(&raw, 0) != CORPUS_MAGIC {
        die("bad corpus.bin header");
    }
    let count = get_u32(&raw, 4) as usize;
    if count != TOTAL_IMAGES {
        die("wrong image count");
    }
    let mut at = 8usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if at + 18 > raw.len() {
            die("truncated corpus entry header");
        }
        let width = get_u32(&raw, at);
        let height = get_u32(&raw, at + 4);
        let tier = raw[at + 8];
        let has_alpha = raw[at + 9] != 0;
        let rgba_len = get_u32(&raw, at + 10) as usize;
        let hash_len = get_u32(&raw, at + 14) as usize;
        at += 18;
        if at + rgba_len + hash_len > raw.len() {
            die("truncated corpus entry body");
        }
        let rgba = raw[at..at + rgba_len].to_vec();
        at += rgba_len;
        let hash = raw[at..at + hash_len].to_vec();
        at += hash_len;
        out.push(Case {
            width,
            height,
            tier,
            has_alpha,
            rgba,
            hash,
        });
    }
    if at != raw.len() {
        die("trailing corpus.bin bytes");
    }
    out
}

fn load_negatives(dir: &Path) -> Vec<Negative> {
    let raw = fs::read(dir.join("negative.bin")).unwrap_or_else(|e| die(&format!("read negative.bin: {e}")));
    if raw.len() < 8 || get_u32(&raw, 0) != NEGATIVE_MAGIC {
        die("bad negative.bin header");
    }
    let count = get_u32(&raw, 4) as usize;
    if count != NEGATIVE_COUNT {
        die("wrong negative count");
    }
    let mut at = 8usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if at + 5 > raw.len() {
            die("truncated negative header");
        }
        let class_id = raw[at];
        let len = get_u32(&raw, at + 1) as usize;
        at += 5;
        if at + len > raw.len() {
            die("truncated negative body");
        }
        out.push(Negative {
            class_id,
            bytes: raw[at..at + len].to_vec(),
        });
        at += len;
    }
    if at != raw.len() {
        die("trailing negative.bin bytes");
    }
    out
}

fn classify_negative_peer(bytes: &[u8]) -> Result<u8, String> {
    match thumbhash::thumb_hash_to_rgba(bytes) {
        Err(()) => {
            if bytes.len() < 5 {
                Ok(SHORT_HEADER)
            } else {
                let has_alpha = (bytes[2] & 0x80) != 0;
                if has_alpha && bytes.len() < 6 {
                    Ok(SHORT_HEADER)
                } else {
                    Ok(TRUNCATED_AC)
                }
            }
        }
        Ok((w, h, _)) => {
            if w == 0 || h == 0 {
                Ok(ZERO_DIMENSION)
            } else {
                Err(format!(
                    "malformed ThumbHash unexpectedly decoded to {w}x{h}"
                ))
            }
        }
    }
}

fn verify_cmd(dir: &Path) {
    let cases = load_corpus(dir);
    let negatives = load_negatives(dir);
    let mut out = Vec::with_capacity(20 * 1024 * 1024);
    for (idx, c) in cases.iter().enumerate() {
        let enc = thumbhash::rgba_to_thumb_hash(c.width as usize, c.height as usize, &c.rgba);
        if enc != c.hash {
            die(&format!("re-encoded ThumbHash differed at case {idx}"));
        }
        let (dw, dh, dec) = thumbhash::thumb_hash_to_rgba(&c.hash)
            .unwrap_or_else(|_| die(&format!("decode failed at case {idx}")));
        put_u32(&mut out, enc.len() as u32);
        out.extend_from_slice(&enc);
        put_u32(&mut out, dw as u32);
        put_u32(&mut out, dh as u32);
        put_u32(&mut out, dec.len() as u32);
        out.extend_from_slice(&dec);
    }
    for (idx, neg) in negatives.iter().enumerate() {
        let actual = classify_negative_peer(&neg.bytes)
            .unwrap_or_else(|e| die(&format!("negative {idx}: {e}")));
        if actual != neg.class_id {
            die(&format!(
                "negative {idx} class mismatch: got {actual}, want {}",
                neg.class_id
            ));
        }
        out.push(actual);
    }
    fs::write(dir.join("peer.bin"), &out).unwrap_or_else(|e| die(&format!("write peer.bin: {e}")));
    let digest = sha256_hex(&out);
    println!(
        "{{\"op\":\"verify\",\"units\":{},\"digest\":\"{}\",\"kernel_ns\":0}}",
        out.len(),
        digest
    );
}

fn compare_cmd(dir: &Path) {
    let peer = fs::read(dir.join("peer.bin")).unwrap_or_else(|e| die(&format!("read peer.bin: {e}")));
    let hirsel = fs::read(dir.join("hirsel.bin")).unwrap_or_else(|e| die(&format!("read hirsel.bin: {e}")));
    let mut pa = 0usize;
    let mut ha = 0usize;
    let mut max_diff: u8 = 0;
    let mut diff_1_bytes: u64 = 0;
    let mut diff_gt1_bytes: u64 = 0;
    let mut total_dec_bytes: u64 = 0;
    let mut enc_mismatch: u64 = 0;

    for idx in 0..TOTAL_IMAGES {
        if pa + 4 > peer.len() || ha + 4 > hirsel.len() {
            die(&format!("truncated verify stream at case {idx}"));
        }
        let plen = get_u32(&peer, pa) as usize;
        let hlen = get_u32(&hirsel, ha) as usize;
        pa += 4;
        ha += 4;
        if plen != hlen || peer[pa..pa + plen] != hirsel[ha..ha + hlen] {
            if enc_mismatch < 5 {
                eprintln!(
                    "encoded mismatch at case {idx}: peer_len={plen} hirsel_len={hlen} peer={:?} hirsel={:?}",
                    &peer[pa..pa + plen],
                    &hirsel[ha..ha + hlen]
                );
            }
            enc_mismatch += 1;
        }
        pa += plen;
        ha += hlen;

        let pw = get_u32(&peer, pa);
        let ph = get_u32(&peer, pa + 4);
        let pdlen = get_u32(&peer, pa + 8) as usize;
        pa += 12;
        let hw = get_u32(&hirsel, ha);
        let hh = get_u32(&hirsel, ha + 4);
        let hdlen = get_u32(&hirsel, ha + 8) as usize;
        ha += 12;
        if pw != hw || ph != hh || pdlen != hdlen {
            die(&format!(
                "decoded dimensions mismatch at case {idx}: peer={pw}x{ph}({pdlen}) hirsel={hw}x{hh}({hdlen})"
            ));
        }
        let pdec = &peer[pa..pa + pdlen];
        let hdec = &hirsel[ha..ha + hdlen];
        for i in 0..pdlen {
            let d = pdec[i].abs_diff(hdec[i]);
            if d > max_diff {
                max_diff = d;
            }
            if d == 1 {
                diff_1_bytes += 1;
            } else if d > 1 {
                diff_gt1_bytes += 1;
            }
        }
        total_dec_bytes += pdlen as u64;
        pa += pdlen;
        ha += hdlen;
    }

    if pa + NEGATIVE_COUNT != peer.len() || ha + NEGATIVE_COUNT != hirsel.len() {
        die("verify trailing byte count mismatch");
    }
    for i in 0..NEGATIVE_COUNT {
        if peer[pa + i] != hirsel[ha + i] {
            die(&format!(
                "negative {i} classification mismatch: peer={} hirsel={}",
                peer[pa + i],
                hirsel[ha + i]
            ));
        }
    }

    println!(
        "oracle_compare: encoded_exact={}/{} decoded_dims_exact={}/{} max_channel_diff={} diff_1_bytes={} diff_gt1_bytes={} total_decoded_bytes={} negatives_exact={}/{}",
        TOTAL_IMAGES as u64 - enc_mismatch,
        TOTAL_IMAGES,
        TOTAL_IMAGES,
        TOTAL_IMAGES,
        max_diff,
        diff_1_bytes,
        diff_gt1_bytes,
        total_dec_bytes,
        NEGATIVE_COUNT,
        NEGATIVE_COUNT
    );
    if enc_mismatch > 0 {
        die(&format!("encoded ThumbHash mismatch on {enc_mismatch} cases"));
    }
    if diff_gt1_bytes > 0 {
        die(&format!(
            "decoded RGBA8 exceeded +/-1 LSB tolerance on {diff_gt1_bytes} bytes (max_diff={max_diff})"
        ));
    }
}

fn timed_encode(dir: &Path, tier: u8, label: &str, passes: u64, fifo: Option<&str>) {
    let cases = load_corpus(dir);
    let selected: Vec<&Case> = cases.iter().filter(|c| c.tier == tier).collect();
    let pass_units: u64 = selected
        .iter()
        .map(|c| (c.width as u64) * (c.height as u64))
        .sum();
    let units = pass_units * passes;
    let mut results: Vec<Vec<u8>> = vec![Vec::new(); selected.len()];

    perf_ctl(fifo, "enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        for (i, c) in selected.iter().enumerate() {
            results[i] =
                thumbhash::rgba_to_thumb_hash(c.width as usize, c.height as usize, &c.rgba);
        }
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    perf_ctl(fifo, "disable\n");

    let mut records = Vec::with_capacity(selected.len() * 32);
    for buf in &results {
        put_u32(&mut records, buf.len() as u32);
        records.extend_from_slice(buf);
    }
    let digest = sha256_hex(&records);
    println!(
        "{{\"op\":\"encode-{label}\",\"units\":{units},\"digest\":\"{digest}\",\"kernel_ns\":{elapsed}}}"
    );
}

fn timed_decode(dir: &Path, want_alpha: bool, label: &str, passes: u64, fifo: Option<&str>) {
    let cases = load_corpus(dir);
    let selected: Vec<&Case> = cases.iter().filter(|c| c.has_alpha == want_alpha).collect();
    let mut results: Vec<Vec<u8>> = vec![Vec::new(); selected.len()];
    let mut dims: Vec<(u32, u32)> = vec![(0, 0); selected.len()];

    perf_ctl(fifo, "enable\n");
    let start = Instant::now();
    for _ in 0..passes {
        for (i, c) in selected.iter().enumerate() {
            let (w, h, rgba) =
                thumbhash::thumb_hash_to_rgba(&c.hash).unwrap_or_else(|_| die("timed decode failed"));
            dims[i] = (w as u32, h as u32);
            results[i] = rgba;
        }
    }
    let elapsed = start.elapsed().as_nanos() as u64;
    perf_ctl(fifo, "disable\n");

    let mut pass_units = 0u64;
    let mut records = Vec::with_capacity(10 * 1024 * 1024);
    for (i, buf) in results.iter().enumerate() {
        let (w, h) = dims[i];
        pass_units += (w as u64) * (h as u64);
        put_u32(&mut records, w);
        put_u32(&mut records, h);
        put_u32(&mut records, buf.len() as u32);
        records.extend_from_slice(buf);
    }
    let units = pass_units * passes;
    let digest = sha256_hex(&records);
    println!(
        "{{\"op\":\"decode-{label}\",\"units\":{units},\"digest\":\"{digest}\",\"kernel_ns\":{elapsed}}}"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        die("usage: peer <dir> <generate|verify|compare|encode|decode> [tier] [fifo_dir]");
    }
    let dir = Path::new(&args[1]);
    let op = args[2].as_str();
    match op {
        "generate" => generate_cmd(dir),
        "verify" => verify_cmd(dir),
        "compare" => compare_cmd(dir),
        "encode" => {
            let tier = args.get(3).map(|s| s.as_str()).unwrap_or("");
            let fifo = has_perf_ctl(args.get(4).map(|s| s.as_str()));
            match tier {
                "opaque" => timed_encode(dir, TIER_OPAQUE, tier, 1, fifo),
                "alpha" => timed_encode(dir, TIER_ALPHA, tier, 1, fifo),
                "lowres" => timed_encode(dir, TIER_LOWRES, tier, 4, fifo),
                _ => die(&format!("unknown encode tier {tier}")),
            }
        }
        "decode" => {
            let tier = args.get(3).map(|s| s.as_str()).unwrap_or("");
            let fifo = has_perf_ctl(args.get(4).map(|s| s.as_str()));
            match tier {
                "opaque" => timed_decode(dir, false, tier, 4, fifo),
                "alpha" => timed_decode(dir, true, tier, 4, fifo),
                _ => die(&format!("unknown decode tier {tier}")),
            }
        }
        _ => die(&format!("unknown op {op}")),
    }
}
