use ini::Ini;
use std::env;
use std::fmt::Write as FmtWrite;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SEED: u64 = 0x494e4931;
const PACK_MAGIC: u32 = 0x494e4950;
const NEGATIVE_MAGIC: u32 = 0x494e494e;

const MULTISECTION_COUNT: usize = 1536;
const QUOTED_COUNT: usize = 1536;
const FLAT_COUNT: usize = 1024;
const TOTAL_VALID_COUNT: usize = MULTISECTION_COUNT + QUOTED_COUNT + FLAT_COUNT;
const NEGATIVE_COUNT: usize = 256;

const NEG_UNCLOSED_SECTION: u8 = 0;
const NEG_UNTERMINATED_QUOTE: u8 = 1;
const NEG_INVALID_ESCAPE: u8 = 2;
const NEG_EMPTY_KEY: u8 = 3;
const NEG_CONTROL_BYTE: u8 = 4;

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

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    used: usize,
    total: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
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

    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            used: 0,
            total: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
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
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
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

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.used > 0 {
            let take = (64 - self.used).min(data.len());
            self.buf[self.used..self.used + take].copy_from_slice(&data[..take]);
            self.used += take;
            data = &data[take..];
            if self.used == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.used = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.h, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.used = data.len();
        }
    }

    fn update_u32(&mut self, v: u32) {
        self.update(&v.to_le_bytes());
    }

    fn update_str(&mut self, s: &str) {
        self.update_u32(s.len() as u32);
        if !s.is_empty() {
            self.update(s.as_bytes());
        }
    }

    fn finish_hex(mut self) -> String {
        let bits = self.total.wrapping_mul(8);
        self.buf[self.used] = 0x80;
        for b in &mut self.buf[self.used + 1..] {
            *b = 0;
        }
        if self.used >= 56 {
            let block = self.buf;
            Self::compress(&mut self.h, &block);
            self.buf = [0u8; 64];
        }
        self.buf[56..64].copy_from_slice(&bits.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.h, &block);
        let mut out = String::with_capacity(64);
        for w in &self.h {
            let _ = write!(out, "{:08x}", w);
        }
        out
    }
}

fn hash_ini(h: &mut Sha256, doc: &Ini) {
    let mut non_empty_sections = 0u32;
    for (sec, props) in doc.iter() {
        if sec.is_none() && props.is_empty() {
            continue;
        }
        non_empty_sections += 1;
    }
    h.update_u32(non_empty_sections);
    for (sec, props) in doc.iter() {
        if sec.is_none() && props.is_empty() {
            continue;
        }
        h.update_str(sec.unwrap_or(""));
        h.update_u32(props.len() as u32);
        for (k, v) in props.iter() {
            h.update_str(k);
            h.update_str(v);
        }
    }
}

fn digest_inis(docs: &[Ini]) -> String {
    let mut h = Sha256::new();
    h.update_u32(docs.len() as u32);
    for doc in docs {
        hash_ini(&mut h, doc);
    }
    h.finish_hex()
}

fn parse_bytes(raw: &[u8]) -> Result<Ini, String> {
    let text = std::str::from_utf8(raw).map_err(|e| format!("invalid utf8: {}", e))?;
    Ini::load_from_str(text).map_err(|e| format!("parse error: {}", e))
}

fn format_bytes(doc: &Ini) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(4096);
    doc.write_to(&mut out)
        .map_err(|e| format!("write error: {}", e))?;
    Ok(out)
}

fn gen_multisection(rng: &mut SplitMix64, idx: usize) -> Vec<u8> {
    const SEC_PREFIX: &[&str] = &[
        "Unit.service",
        "Service.worker",
        "Install.target",
        "Socket.listen",
        "Timer.schedule",
        "remote.origin",
        "branch.release",
        "core.repository",
        "http.proxy",
        "credential.store",
        "systemd.mount",
        "network.route",
    ];
    const KEYS: &[&str] = &[
        "ExecStart",
        "RestartSec",
        "After",
        "WantedBy",
        "User",
        "MemoryMax",
        "url",
        "fetch",
        "merge",
        "rebase",
        "autocrlf",
        "compression",
        "timeout",
        "endpoint",
        "workers",
        "log_level",
    ];
    const VALS: &[&str] = &[
        "always",
        "on-failure",
        "multi-user.target",
        "network-online.target",
        "/usr/bin/service-runner",
        "https://git.example.org/org/repo.git",
        "+refs/heads/main",
        "true",
        "false",
        "512M",
        "30s",
        "info",
        "warn",
        "fast-forward",
        "default-pool",
        "enabled",
    ];

    let mut out = String::with_capacity(8192);
    let _ = writeln!(out, "# generated systemd/git config doc {}", idx);
    let _ = writeln!(out, "; profile=multisection seed=0x494e4931");
    if idx % 3 == 0 {
        let _ = writeln!(out, "schema_version = 2 # global header");
    }
    let sec_count = 16 + (rng.next() as usize % 113); // 16..128 inclusive
    for s in 0..sec_count {
        let r = rng.next();
        if r & 3 == 0 {
            let _ = writeln!(out, "# section {} comment block", s);
        } else if r & 3 == 1 {
            let _ = writeln!(out, "; subsection note {}", r & 0xff);
        }
        let prefix = SEC_PREFIX[(r as usize >> 4) % SEC_PREFIX.len()];
        let sub = (r >> 12) & 0x1f;
        let inline_hdr = match (r >> 18) & 3 {
            0 => " # unit",
            1 => " ; git",
            _ => "",
        };
        let _ = writeln!(out, "[{}.{}.{}]{}", prefix, sub, s, inline_hdr);
        let key_count = 1 + ((r >> 20) as usize % 2);
        for k in 0..key_count {
            let rk = rng.next();
            let kbase = KEYS[(rk as usize) % KEYS.len()];
            let vbase = VALS[((rk >> 8) as usize) % VALS.len()];
            let sep = if (rk >> 16) & 3 == 0 { ": " } else { " = " };
            let inline = match (rk >> 18) & 3 {
                0 => " # inline",
                1 => " ; strip",
                _ => "",
            };
            let _ = writeln!(
                out,
                "{}_{}{}{}_{}{}",
                kbase,
                k,
                sep,
                vbase,
                (rk >> 24) & 0x3ff,
                inline
            );
        }
    }
    out.into_bytes()
}

fn gen_quoted_escapes(rng: &mut SplitMix64, idx: usize) -> Vec<u8> {
    const UTF8_WORDS: &[&str] = &[
        "日本語",
        "Ελληνικά",
        "Кириллица",
        "café",
        "naïve",
        "λ→∞",
        "🚀",
        "über",
    ];
    let mut out = String::with_capacity(8192);
    let _ = writeln!(out, "# escape-heavy quoted doc {}", idx);
    let sec_count = 8 + (rng.next() as usize % 17); // 8..24
    for s in 0..sec_count {
        let _ = writeln!(out, "[quoted.group.{}]", s);
        let key_count = 5 + (rng.next() as usize % 5); // 5..9
        for k in 0..key_count {
            let r = rng.next();
            let u1 = UTF8_WORDS[(r as usize) % UTF8_WORDS.len()];
            let u2 = UTF8_WORDS[((r >> 8) as usize) % UTF8_WORDS.len()];
            let tag = (r >> 16) & 0xfff;
            let inline = match (r >> 28) & 3 {
                0 => " # q-note",
                1 => " ; q-strip",
                _ => "",
            };
            if (r >> 30) & 1 == 0 {
                // Double-quoted with \n, \t, \", \\, embedded = and UTF-8
                let _ = writeln!(
                    out,
                    "dq_{} = \"p{}\\n\\t\\\"k=v:{}\\\"\\\\dir_{}_{}_end\"{}",
                    k, tag, u1, u2, tag, inline
                );
            } else {
                // Single-quoted with embedded =, :, #, ;, " and UTF-8 (no backslash)
                let _ = writeln!(
                    out,
                    "sq_{} = 's{}=a:b;c#d\"q\"_{}_{}_end'{}",
                    k, tag, u1, u2, inline
                );
            }
        }
    }
    out.into_bytes()
}

fn gen_flat_manifest(rng: &mut SplitMix64, idx: usize) -> Vec<u8> {
    let crlf = (idx & 1) == 0;
    let eol = if crlf { "\r\n" } else { "\n" };
    let key_count = 1000 + (rng.next() as usize % 129); // 1000..1128 keys
    let mut out = String::with_capacity(key_count * 18);
    let _ = write!(out, "# flat manifest {}{}", idx, eol);
    for k in 0..key_count {
        let r = rng.next();
        let sep = if (r & 7) == 0 { ":" } else { "=" };
        let val = (r >> 8) & 0xffff;
        let _ = write!(out, "k{:04}{}v{:04x}{}", k, sep, val, eol);
    }
    out.into_bytes()
}

fn gen_negatives(rng: &mut SplitMix64) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::with_capacity(NEGATIVE_COUNT);
    for i in 0..NEGATIVE_COUNT {
        let r = rng.next();
        let cls = (i % 5) as u8;
        let bytes: Vec<u8> = match cls {
            NEG_UNCLOSED_SECTION => format!("[unclosed.section.{}\nkey = val_{}\n", i, r & 0xff)
                .into_bytes(),
            NEG_UNTERMINATED_QUOTE => {
                if (i & 1) == 0 {
                    format!("[sec.{}]\nkey = \"unterminated value {}\n", i, r & 0xff).into_bytes()
                } else {
                    format!("[sec.{}]\nkey = 'unterminated single {}\n", i, r & 0xff).into_bytes()
                }
            }
            NEG_INVALID_ESCAPE => match i % 3 {
                0 => format!("[sec.{}]\nkey = \"bad\\xZZZZ\"\n", i).into_bytes(),
                1 => format!("[sec.{}]\nkey = \"bad\\xD800\"\n", i).into_bytes(),
                _ => format!("[sec.{}]\nkey = \"bad\\x12", i).into_bytes(),
            },
            NEG_EMPTY_KEY => match i % 3 {
                0 => format!("[sec.{}]\n= empty_key_{}\n", i, r & 0xff).into_bytes(),
                1 => format!("[sec.{}]\n: empty_colon_{}\n", i, r & 0xff).into_bytes(),
                _ => format!("[sec.{}]\n   = spaced_empty_{}\n", i, r & 0xff).into_bytes(),
            },
            NEG_CONTROL_BYTE | _ => match i % 3 {
                0 => {
                    let mut b = format!("[sec.{}]\nkey = bad_", i).into_bytes();
                    b.push(0xff);
                    b.push(0xfe);
                    b.push(b'\n');
                    b
                }
                1 => {
                    let mut b = format!("[bad_ctrl_{}", i).into_bytes();
                    b.push(0x07);
                    b.extend_from_slice(b"unclosed");
                    b
                }
                _ => {
                    let mut b = format!("[sec.{}]\nbad_key_{}", i, i).into_bytes();
                    b.push(0x01);
                    b.extend_from_slice(b"nodelim");
                    b
                }
            },
        };
        out.push((cls, bytes));
    }
    out
}

fn write_pack(path: &Path, docs: &[Vec<u8>]) -> Result<(), String> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&PACK_MAGIC.to_le_bytes());
    buf.extend_from_slice(&(docs.len() as u32).to_le_bytes());
    for doc in docs {
        buf.extend_from_slice(&(doc.len() as u32).to_le_bytes());
        buf.extend_from_slice(doc);
    }
    fs::write(path, &buf).map_err(|e| format!("write {:?}: {}", path, e))
}

fn write_negatives(path: &Path, items: &[(u8, Vec<u8>)]) -> Result<(), String> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&NEGATIVE_MAGIC.to_le_bytes());
    buf.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for (cls, raw) in items {
        buf.push(*cls);
        buf.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        buf.extend_from_slice(raw);
    }
    fs::write(path, &buf).map_err(|e| format!("write {:?}: {}", path, e))
}

fn read_pack(path: &Path, expected_count: usize) -> Result<Vec<Vec<u8>>, String> {
    let raw = fs::read(path).map_err(|e| format!("read {:?}: {}", path, e))?;
    if raw.len() < 8 {
        return Err("short pack".into());
    }
    let magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let count = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    if magic != PACK_MAGIC || count != expected_count {
        return Err(format!("bad pack header: magic={:#x} count={}", magic, count));
    }
    let mut at = 8usize;
    let mut docs = Vec::with_capacity(count);
    for _ in 0..count {
        if at + 4 > raw.len() {
            return Err("truncated doc length".into());
        }
        let n = u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]) as usize;
        at += 4;
        if at + n > raw.len() {
            return Err("truncated doc payload".into());
        }
        docs.push(raw[at..at + n].to_vec());
        at += n;
    }
    if at != raw.len() {
        return Err("trailing pack bytes".into());
    }
    Ok(docs)
}

fn read_negatives(path: &Path) -> Result<Vec<(u8, Vec<u8>)>, String> {
    let raw = fs::read(path).map_err(|e| format!("read {:?}: {}", path, e))?;
    if raw.len() < 8 {
        return Err("short negative pack".into());
    }
    let magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let count = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    if magic != NEGATIVE_MAGIC || count != NEGATIVE_COUNT {
        return Err(format!(
            "bad negative header: magic={:#x} count={}",
            magic, count
        ));
    }
    let mut at = 8usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if at + 5 > raw.len() {
            return Err("truncated negative header".into());
        }
        let cls = raw[at];
        let n = u32::from_le_bytes([raw[at + 1], raw[at + 2], raw[at + 3], raw[at + 4]]) as usize;
        at += 5;
        if at + n > raw.len() {
            return Err("truncated negative payload".into());
        }
        out.push((cls, raw[at..at + n].to_vec()));
        at += n;
    }
    if at != raw.len() {
        return Err("trailing negative bytes".into());
    }
    Ok(out)
}

fn perf_toggle(ctl: &str, ack: &str, cmd: &str) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .open(ctl)
        .map_err(|e| format!("open {}: {}", ctl, e))?;
    f.write_all(cmd.as_bytes())
        .map_err(|e| format!("write {}: {}", ctl, e))?;
    drop(f);
    let mut af = File::open(ack).map_err(|e| format!("open {}: {}", ack, e))?;
    let mut got = [0u8; 5];
    af.read_exact(&mut got)
        .map_err(|e| format!("read {}: {}", ack, e))?;
    if &got != b"ack\n\0" {
        return Err("perf did not acknowledge".into());
    }
    Ok(())
}

fn toggle(fifo: Option<(&str, &str)>, cmd: &str) -> Result<(), String> {
    if let Some((ctl, ack)) = fifo {
        if Path::new(ctl).exists() && Path::new(ack).exists() {
            perf_toggle(ctl, ack, cmd)?;
        }
    }
    Ok(())
}

fn cmd_generate(dir: &Path) -> Result<(), String> {
    let mut rng = SplitMix64(SEED);
    let mut multi = Vec::with_capacity(MULTISECTION_COUNT);
    for i in 0..MULTISECTION_COUNT {
        multi.push(gen_multisection(&mut rng, i));
    }
    let mut quoted = Vec::with_capacity(QUOTED_COUNT);
    for i in 0..QUOTED_COUNT {
        quoted.push(gen_quoted_escapes(&mut rng, i));
    }
    let mut flat = Vec::with_capacity(FLAT_COUNT);
    for i in 0..FLAT_COUNT {
        flat.push(gen_flat_manifest(&mut rng, i));
    }
    let negatives = gen_negatives(&mut rng);

    let b_multi: usize = multi.iter().map(|d| d.len()).sum();
    let b_quoted: usize = quoted.iter().map(|d| d.len()).sum();
    let b_flat: usize = flat.iter().map(|d| d.len()).sum();

    write_pack(&dir.join("multisection.pack"), &multi)?;
    write_pack(&dir.join("quoted-escapes.pack"), &quoted)?;
    write_pack(&dir.join("flat-manifest.pack"), &flat)?;
    write_negatives(&dir.join("negative.pack"), &negatives)?;

    println!(
        "{{\"op\":\"generate\",\"documents\":{},\"negatives\":{},\"bytes_multisection\":{},\"bytes_quoted\":{},\"bytes_flat\":{},\"bytes_total\":{}}}",
        TOTAL_VALID_COUNT,
        NEGATIVE_COUNT,
        b_multi,
        b_quoted,
        b_flat,
        b_multi + b_quoted + b_flat
    );
    Ok(())
}

fn parse_all(raws: &[Vec<u8>]) -> Result<Vec<Ini>, String> {
    let mut out = Vec::with_capacity(raws.len());
    for (i, raw) in raws.iter().enumerate() {
        out.push(parse_bytes(raw).map_err(|e| format!("doc {}: {}", i, e))?);
    }
    Ok(out)
}

fn roundtrip_digest(docs: &[Ini]) -> Result<String, String> {
    let mut h = Sha256::new();
    h.update_u32(docs.len() as u32);
    for (i, doc) in docs.iter().enumerate() {
        let encoded = format_bytes(doc).map_err(|e| format!("format {}: {}", i, e))?;
        let reparsed = parse_bytes(&encoded).map_err(|e| format!("reparse {}: {}", i, e))?;
        hash_ini(&mut h, &reparsed);
    }
    Ok(h.finish_hex())
}

fn cmd_verify(dir: &Path) -> Result<(), String> {
    let multi_raw = read_pack(&dir.join("multisection.pack"), MULTISECTION_COUNT)?;
    let quoted_raw = read_pack(&dir.join("quoted-escapes.pack"), QUOTED_COUNT)?;
    let flat_raw = read_pack(&dir.join("flat-manifest.pack"), FLAT_COUNT)?;
    let negatives = read_negatives(&dir.join("negative.pack"))?;

    let multi_docs = parse_all(&multi_raw)?;
    let quoted_docs = parse_all(&quoted_raw)?;
    let flat_docs = parse_all(&flat_raw)?;

    let d_multi = digest_inis(&multi_docs);
    let d_quoted = digest_inis(&quoted_docs);
    let d_flat = digest_inis(&flat_docs);

    let rt_multi = roundtrip_digest(&multi_docs)?;
    let rt_quoted = roundtrip_digest(&quoted_docs)?;
    let rt_flat = roundtrip_digest(&flat_docs)?;

    if d_multi != rt_multi {
        return Err(format!("multisection roundtrip mismatch: {} != {}", d_multi, rt_multi));
    }
    if d_quoted != rt_quoted {
        return Err(format!("quoted-escapes roundtrip mismatch: {} != {}", d_quoted, rt_quoted));
    }
    if d_flat != rt_flat {
        return Err(format!("flat-manifest roundtrip mismatch: {} != {}", d_flat, rt_flat));
    }

    let mut all_h = Sha256::new();
    all_h.update_u32(TOTAL_VALID_COUNT as u32);
    for doc in &multi_docs {
        hash_ini(&mut all_h, doc);
    }
    for doc in &quoted_docs {
        hash_ini(&mut all_h, doc);
    }
    for doc in &flat_docs {
        hash_ini(&mut all_h, doc);
    }
    let d_all = all_h.finish_hex();

    let mut rejected = 0usize;
    let mut seen = [0usize; 5];
    for (idx, (cls, raw)) in negatives.iter().enumerate() {
        match parse_bytes(raw) {
            Ok(_) => {
                return Err(format!(
                    "accepted malformed negative {} (class {}): {:?}",
                    idx,
                    cls,
                    String::from_utf8_lossy(raw)
                ));
            }
            Err(_) => {
                rejected += 1;
                if (*cls as usize) < 5 {
                    seen[*cls as usize] += 1;
                }
            }
        }
    }
    for (c, cnt) in seen.iter().enumerate() {
        if *cnt == 0 {
            return Err(format!("missing negative class {}", c));
        }
    }

    let report = format!(
        "multisection {}\nquoted-escapes {}\nflat-manifest {}\nall {}\nnegatives {}\n",
        d_multi, d_quoted, d_flat, d_all, rejected
    );
    fs::write(dir.join("answers.peer.txt"), report.as_bytes())
        .map_err(|e| format!("write answers.peer.txt: {}", e))?;
    println!(
        "{{\"op\":\"verify\",\"documents\":{},\"negatives\":{},\"digest\":\"{}\"}}",
        TOTAL_VALID_COUNT, rejected, d_all
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err("missing operation".into());
    }
    let mode = args[1].as_str();
    if mode == "generate" {
        let dir = args.get(2).map(|s| Path::new(s.as_str())).unwrap_or_else(|| Path::new("."));
        return cmd_generate(dir);
    }
    if mode == "verify" {
        let dir = args.get(2).map(|s| Path::new(s.as_str())).unwrap_or_else(|| Path::new("."));
        return cmd_verify(dir);
    }

    let (dir, fifo): (&Path, Option<(&str, &str)>) = match args.len() {
        2 => (Path::new("."), None),
        3 => (Path::new(args[2].as_str()), None),
        5 if args[2] == "--perf-fifo" => (Path::new("."), Some((args[3].as_str(), args[4].as_str()))),
        6 if args[3] == "--perf-fifo" => (
            Path::new(args[2].as_str()),
            Some((args[4].as_str(), args[5].as_str())),
        ),
        _ => return Err("invalid arguments".into()),
    };

    match mode {
        "parse-multisection" | "parse-quoted-escapes" | "parse-flat-manifest" => {
            let (pack, count) = match mode {
                "parse-multisection" => ("multisection.pack", MULTISECTION_COUNT),
                "parse-quoted-escapes" => ("quoted-escapes.pack", QUOTED_COUNT),
                _ => ("flat-manifest.pack", FLAT_COUNT),
            };
            let inputs = read_pack(&dir.join(pack), count)?;
            let bytes: usize = inputs.iter().map(|d| d.len()).sum();
            let mut parsed: Vec<Ini> = Vec::with_capacity(count);
            toggle(fifo, "enable\n")?;
            let start = Instant::now();
            for raw in &inputs {
                let doc = parse_bytes(raw)?;
                parsed.push(doc);
            }
            let elapsed = start.elapsed().as_nanos() as u64;
            toggle(fifo, "disable\n")?;
            let digest = digest_inis(&parsed);
            println!(
                "{{\"op\":\"{}\",\"documents\":{},\"bytes\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                mode, count, bytes, digest, elapsed
            );
            Ok(())
        }
        "format-canonical" => {
            let multi_raw = read_pack(&dir.join("multisection.pack"), MULTISECTION_COUNT)?;
            let quoted_raw = read_pack(&dir.join("quoted-escapes.pack"), QUOTED_COUNT)?;
            let flat_raw = read_pack(&dir.join("flat-manifest.pack"), FLAT_COUNT)?;
            let bytes: usize = multi_raw.iter().map(|d| d.len()).sum::<usize>()
                + quoted_raw.iter().map(|d| d.len()).sum::<usize>()
                + flat_raw.iter().map(|d| d.len()).sum::<usize>();
            let mut docs = Vec::with_capacity(TOTAL_VALID_COUNT);
            docs.extend(parse_all(&multi_raw)?);
            docs.extend(parse_all(&quoted_raw)?);
            docs.extend(parse_all(&flat_raw)?);
            let mut formatted: Vec<Vec<u8>> = Vec::with_capacity(TOTAL_VALID_COUNT);
            toggle(fifo, "enable\n")?;
            let start = Instant::now();
            for doc in &docs {
                let encoded = format_bytes(doc)?;
                formatted.push(encoded);
            }
            let elapsed = start.elapsed().as_nanos() as u64;
            toggle(fifo, "disable\n")?;
            let mut h = Sha256::new();
            h.update_u32(formatted.len() as u32);
            for raw in &formatted {
                let reparsed = parse_bytes(raw)?;
                hash_ini(&mut h, &reparsed);
            }
            let digest = h.finish_hex();
            println!(
                "{{\"op\":\"format-canonical\",\"documents\":{},\"bytes\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                TOTAL_VALID_COUNT, bytes, digest, elapsed
            );
            Ok(())
        }
        "drop-tables" => {
            let multi_raw = read_pack(&dir.join("multisection.pack"), MULTISECTION_COUNT)?;
            let quoted_raw = read_pack(&dir.join("quoted-escapes.pack"), QUOTED_COUNT)?;
            let flat_raw = read_pack(&dir.join("flat-manifest.pack"), FLAT_COUNT)?;
            let bytes: usize = multi_raw.iter().map(|d| d.len()).sum::<usize>()
                + quoted_raw.iter().map(|d| d.len()).sum::<usize>()
                + flat_raw.iter().map(|d| d.len()).sum::<usize>();
            let mut docs = Vec::with_capacity(TOTAL_VALID_COUNT);
            docs.extend(parse_all(&multi_raw)?);
            docs.extend(parse_all(&quoted_raw)?);
            docs.extend(parse_all(&flat_raw)?);
            let digest = digest_inis(&docs);
            toggle(fifo, "enable\n")?;
            let start = Instant::now();
            docs.clear();
            let elapsed = start.elapsed().as_nanos() as u64;
            toggle(fifo, "disable\n")?;
            if !docs.is_empty() {
                return Err("documents were retained".into());
            }
            println!(
                "{{\"op\":\"drop-tables\",\"documents\":{},\"bytes\":{},\"digest\":\"{}\",\"kernel_ns\":{}}}",
                TOTAL_VALID_COUNT, bytes, digest, elapsed
            );
            Ok(())
        }
        _ => Err(format!("unknown operation {}", mode)),
    }
}

fn main() {
    if let Err(why) = run() {
        eprintln!("{}", why);
        std::process::exit(1);
    }
}
