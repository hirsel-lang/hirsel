use std::collections::HashMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

const SUB_BASE: u32 = 100;
const SUB_STRIDE: u32 = 3;

const CASE_NAMES: &[&str] = &[
    "n64-none",
    "n64-every16",
    "n64-alt",
    "n64-half",
    "n64-all",
    "n1024-none",
    "n1024-every16",
    "n1024-alt",
    "n1024-half",
    "n1024-all",
    "n16384-none",
    "n16384-every16",
    "n16384-alt",
    "n16384-half",
    "n16384-all",
];

#[derive(Clone)]
struct SubRow {
    sub: u32,
    key: Vec<u8>,
    value: Option<Vec<u8>>,
}

#[derive(Clone)]
struct Content {
    rows: Vec<SubRow>,
    stamps: Vec<(u32, u64)>,
    due: Vec<u32>,
}

struct Fixture {
    n_subs: usize,
    content: Content,
    refused: Vec<u32>,
}

#[inline(always)]
fn sub_index_of(sub: u32) -> usize {
    ((sub - SUB_BASE) / SUB_STRIDE) as usize
}

fn sub_id(index: usize) -> u32 {
    SUB_BASE + (index as u32) * SUB_STRIDE
}

fn absent_stamp_index(n_subs: usize) -> usize {
    if n_subs > 16 { 16 } else { 0 }
}

// Self-contained FIPS 180-4 SHA-256 (zero external crates).
struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
            0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
            0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
            0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
            0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
            0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
            0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
        ];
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
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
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
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.buf_len = 0;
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
            self.buf_len = data.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let bits = self.total_len * 8;
        self.update(&[0x80]);
        if self.buf_len > 56 {
            let pad = [0u8; 64];
            self.update(&pad[..64 - self.buf_len]);
        }
        let pad = [0u8; 56];
        self.update(&pad[..56 - self.buf_len]);
        self.update(&bits.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.h {
            use std::fmt::Write;
            let _ = write!(out, "{:08x}", word);
        }
        out
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finish_hex()
}

fn read_u32_le(raw: &[u8], pos: &mut usize) -> Result<u32, String> {
    if *pos + 4 > raw.len() {
        return Err("truncated u32".into());
    }
    let v = u32::from_le_bytes([raw[*pos], raw[*pos + 1], raw[*pos + 2], raw[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_u64_le(raw: &[u8], pos: &mut usize) -> Result<u64, String> {
    if *pos + 8 > raw.len() {
        return Err("truncated u64".into());
    }
    let v = u64::from_le_bytes([
        raw[*pos], raw[*pos + 1], raw[*pos + 2], raw[*pos + 3],
        raw[*pos + 4], raw[*pos + 5], raw[*pos + 6], raw[*pos + 7],
    ]);
    *pos += 8;
    Ok(v)
}

fn decode_fixture(raw: &[u8]) -> Result<Fixture, String> {
    if raw.len() < 28 || &raw[..8] != b"RSRBAT01" {
        return Err("invalid fixture header".into());
    }
    let mut pos = 8usize;
    let n_subs = read_u32_le(raw, &mut pos)? as usize;
    let n_rows = read_u32_le(raw, &mut pos)? as usize;
    let n_stamps = read_u32_le(raw, &mut pos)? as usize;
    let n_due = read_u32_le(raw, &mut pos)? as usize;
    let n_refused = read_u32_le(raw, &mut pos)? as usize;

    let mut rows = Vec::with_capacity(n_rows);
    for _ in 0..n_rows {
        let sub = read_u32_le(raw, &mut pos)?;
        let klen = read_u32_le(raw, &mut pos)? as usize;
        if pos + klen > raw.len() {
            return Err("truncated key".into());
        }
        let key = raw[pos..pos + klen].to_vec();
        pos += klen;
        if pos >= raw.len() {
            return Err("truncated value tag".into());
        }
        let has_val = raw[pos];
        pos += 1;
        let value = match has_val {
            0 => None,
            1 => {
                let vlen = read_u32_le(raw, &mut pos)? as usize;
                if pos + vlen > raw.len() {
                    return Err("truncated value".into());
                }
                let v = raw[pos..pos + vlen].to_vec();
                pos += vlen;
                Some(v)
            }
            _ => return Err("invalid value tag".into()),
        };
        rows.push(SubRow { sub, key, value });
    }
    let mut stamps = Vec::with_capacity(n_stamps);
    for _ in 0..n_stamps {
        let sub = read_u32_le(raw, &mut pos)?;
        let gen = read_u64_le(raw, &mut pos)?;
        stamps.push((sub, gen));
    }
    let mut due = Vec::with_capacity(n_due);
    for _ in 0..n_due {
        due.push(read_u32_le(raw, &mut pos)?);
    }
    let mut refused = Vec::with_capacity(n_refused);
    for _ in 0..n_refused {
        refused.push(read_u32_le(raw, &mut pos)?);
    }
    if pos != raw.len() {
        return Err("trailing fixture bytes".into());
    }
    Ok(Fixture {
        n_subs,
        content: Content { rows, stamps, due },
        refused,
    })
}

fn seed_generations_map(refused: &[u32]) -> HashMap<u32, u64> {
    let mut generations = HashMap::new();
    for &sub in refused {
        generations.insert(sub, 0u64);
    }
    generations
}

fn build_refused_mask(n_subs: usize, refused: &[u32]) -> Vec<u8> {
    let mut mask = vec![0u8; n_subs];
    for &sub in refused {
        let idx = sub_index_of(sub);
        if idx < n_subs {
            mask[idx] = 1;
        }
    }
    mask
}

// Primary pinned Rust peer: Vec::retain with closures capturing the same seeded HashMap<u32, u64>.
#[inline(never)]
fn retain_scoped(content: &mut Content, generations: &mut HashMap<u32, u64>) {
    content.rows.retain(|row| !generations.contains_key(&row.sub));
    content.stamps.retain(|stamp| {
        if let Some(slot) = generations.get_mut(&stamp.0) {
            *slot = stamp.1;
            return false;
        }
        true
    });
    content.due.retain(|due| !generations.contains_key(due));
}

// Explicit-loop control in Rust: no Vec::retain, no closures.
#[inline(never)]
fn retain_loop(content: &mut Content, generations: &mut HashMap<u32, u64>) {
    let n_rows = content.rows.len();
    let mut w_rows = 0usize;
    for r in 0..n_rows {
        if !generations.contains_key(&content.rows[r].sub) {
            if r != w_rows {
                content.rows.swap(r, w_rows);
            }
            w_rows += 1;
        }
    }
    content.rows.truncate(w_rows);

    let n_stamps = content.stamps.len();
    let mut w_stamps = 0usize;
    for r in 0..n_stamps {
        let stamp = content.stamps[r];
        if let Some(slot) = generations.get_mut(&stamp.0) {
            *slot = stamp.1;
        } else {
            if r != w_stamps {
                content.stamps[w_stamps] = stamp;
            }
            w_stamps += 1;
        }
    }
    content.stamps.truncate(w_stamps);

    let n_due = content.due.len();
    let mut w_due = 0usize;
    for r in 0..n_due {
        let d = content.due[r];
        if !generations.contains_key(&d) {
            if r != w_due {
                content.due[w_due] = d;
            }
            w_due += 1;
        }
    }
    content.due.truncate(w_due);
}

#[inline(never)]
fn probe_only(content: &Content, generations: &mut HashMap<u32, u64>) -> u64 {
    let mut acc = 0u64;
    for row in &content.rows {
        if !generations.contains_key(&row.sub) {
            acc += 1;
        }
    }
    for &(sub, gen) in &content.stamps {
        if let Some(slot) = generations.get_mut(&sub) {
            *slot = gen;
        } else {
            acc += 1;
        }
    }
    for &due in &content.due {
        if !generations.contains_key(&due) {
            acc += 1;
        }
    }
    acc
}

#[inline(never)]
fn callback_only_scoped(content: &mut Content, mask: &[u8], out_gens: &mut [u64]) {
    content.rows.retain(|row| mask[sub_index_of(row.sub)] == 0);
    content.stamps.retain(|stamp| {
        let idx = sub_index_of(stamp.0);
        if mask[idx] != 0 {
            out_gens[idx] = stamp.1;
            return false;
        }
        true
    });
    content.due.retain(|due| mask[sub_index_of(*due)] == 0);
}

#[inline(never)]
fn callback_only_loop(content: &mut Content, mask: &[u8], out_gens: &mut [u64]) {
    let n_rows = content.rows.len();
    let mut w_rows = 0usize;
    for r in 0..n_rows {
        if mask[sub_index_of(content.rows[r].sub)] == 0 {
            if r != w_rows {
                content.rows.swap(r, w_rows);
            }
            w_rows += 1;
        }
    }
    content.rows.truncate(w_rows);

    let n_stamps = content.stamps.len();
    let mut w_stamps = 0usize;
    for r in 0..n_stamps {
        let stamp = content.stamps[r];
        let idx = sub_index_of(stamp.0);
        if mask[idx] != 0 {
            out_gens[idx] = stamp.1;
        } else {
            if r != w_stamps {
                content.stamps[w_stamps] = stamp;
            }
            w_stamps += 1;
        }
    }
    content.stamps.truncate(w_stamps);

    let n_due = content.due.len();
    let mut w_due = 0usize;
    for r in 0..n_due {
        let d = content.due[r];
        if mask[sub_index_of(d)] == 0 {
            if r != w_due {
                content.due[w_due] = d;
            }
            w_due += 1;
        }
    }
    content.due.truncate(w_due);
}

fn oracle_partition(f: &Fixture) -> (Content, Vec<(u32, u64)>) {
    let mut sorted = f.refused.clone();
    sorted.sort_unstable();
    let rows = f
        .content
        .rows
        .iter()
        .filter(|r| sorted.binary_search(&r.sub).is_err())
        .cloned()
        .collect();
    let stamps = f
        .content
        .stamps
        .iter()
        .copied()
        .filter(|s| sorted.binary_search(&s.0).is_err())
        .collect();
    let due = f
        .content
        .due
        .iter()
        .copied()
        .filter(|d| sorted.binary_search(d).is_err())
        .collect();
    let refused_gens = f
        .refused
        .iter()
        .map(|&sub| {
            let gen = f
                .content
                .stamps
                .iter()
                .rev()
                .find(|s| s.0 == sub)
                .map(|s| s.1)
                .unwrap_or(0);
            (sub, gen)
        })
        .collect();
    (Content { rows, stamps, due }, refused_gens)
}

fn collect_refused_gens(refused: &[u32], generations: &HashMap<u32, u64>) -> Vec<(u32, u64)> {
    refused
        .iter()
        .map(|&sub| (sub, generations.get(&sub).copied().unwrap_or(0)))
        .collect()
}

fn verify_exact(
    got: &Content,
    got_rg: &[(u32, u64)],
    want: &Content,
    want_rg: &[(u32, u64)],
) -> Result<(), String> {
    if got.rows.len() != want.rows.len() {
        return Err("rows len mismatch".into());
    }
    for (i, (a, b)) in got.rows.iter().zip(want.rows.iter()).enumerate() {
        if a.sub != b.sub || a.key != b.key || a.value != b.value {
            return Err(format!("row mismatch at {i}"));
        }
    }
    if got.stamps != want.stamps {
        return Err("stamps mismatch".into());
    }
    if got.due != want.due {
        return Err("due mismatch".into());
    }
    if got_rg != want_rg {
        return Err("refused_gens mismatch".into());
    }
    Ok(())
}

fn digest_output(content: &Content, refused_gens: &[(u32, u64)]) -> String {
    let mut h = Sha256::new();
    h.update(&(content.rows.len() as u64).to_le_bytes());
    for row in &content.rows {
        h.update(&row.sub.to_le_bytes());
        h.update(&(row.key.len() as u32).to_le_bytes());
        h.update(&row.key);
        match &row.value {
            None => h.update(&[0u8]),
            Some(v) => {
                h.update(&[1u8]);
                h.update(&(v.len() as u32).to_le_bytes());
                h.update(v);
            }
        }
    }
    h.update(&(content.stamps.len() as u64).to_le_bytes());
    for &(sub, gen) in &content.stamps {
        h.update(&sub.to_le_bytes());
        h.update(&gen.to_le_bytes());
    }
    h.update(&(content.due.len() as u64).to_le_bytes());
    for &d in &content.due {
        h.update(&d.to_le_bytes());
    }
    h.update(&(refused_gens.len() as u64).to_le_bytes());
    for &(sub, gen) in refused_gens {
        h.update(&sub.to_le_bytes());
        h.update(&gen.to_le_bytes());
    }
    h.finish_hex()
}

fn perf_ctl(ctl: Option<&str>, ack: Option<&str>, cmd: &str) -> Result<(), String> {
    let (Some(ctl_path), Some(ack_path)) = (ctl, ack) else {
        return Ok(());
    };
    if !Path::new(ctl_path).exists() {
        return Ok(());
    }
    let mut f_ctl = OpenOptions::new()
        .write(true)
        .open(ctl_path)
        .map_err(|e| format!("open perf.ctl: {e}"))?;
    f_ctl
        .write_all(cmd.as_bytes())
        .map_err(|e| format!("write perf.ctl: {e}"))?;
    drop(f_ctl);
    let mut f_ack = OpenOptions::new()
        .read(true)
        .open(ack_path)
        .map_err(|e| format!("open perf.ack: {e}"))?;
    let mut got = [0u8; 5];
    f_ack
        .read_exact(&mut got)
        .map_err(|e| format!("read perf.ack: {e}"))?;
    if &got != b"ack\n\0" {
        return Err("perf did not acknowledge".into());
    }
    Ok(())
}

fn check_one(dir: &str, name: &str) -> Result<(), String> {
    let path = format!("{dir}/{name}.bin");
    let raw = fs::read(&path).map_err(|e| format!("read {path}: {e}"))?;
    let in_digest = sha256_hex(&raw);
    let f = decode_fixture(&raw)?;
    let (want_c, want_rg) = oracle_partition(&f);

    let mut c_scoped = f.content.clone();
    let mut m_scoped = seed_generations_map(&f.refused);
    retain_scoped(&mut c_scoped, &mut m_scoped);
    let rg_scoped = collect_refused_gens(&f.refused, &m_scoped);
    verify_exact(&c_scoped, &rg_scoped, &want_c, &want_rg)?;
    let d_scoped = digest_output(&c_scoped, &rg_scoped);

    let mut c_loop = f.content.clone();
    let mut m_loop = seed_generations_map(&f.refused);
    retain_loop(&mut c_loop, &mut m_loop);
    let rg_loop = collect_refused_gens(&f.refused, &m_loop);
    verify_exact(&c_loop, &rg_loop, &want_c, &want_rg)?;
    let d_loop = digest_output(&c_loop, &rg_loop);
    if d_scoped != d_loop {
        return Err(format!("{name}: scoped vs loop digest mismatch"));
    }

    if !f.refused.is_empty() && f.n_subs > 0 {
        let absent_sub = sub_id(absent_stamp_index(f.n_subs));
        let mut saw_absent = false;
        for &(sub, gen) in &rg_scoped {
            if sub == absent_sub {
                if gen != 0 {
                    return Err(format!("{name}: absent stamp did not yield 0"));
                }
                saw_absent = true;
            } else if gen == 0 {
                return Err(format!("{name}: present stamp yielded 0"));
            }
        }
        if !saw_absent {
            return Err(format!("{name}: absent stamp was not refused"));
        }
    }

    println!(
        "{name} {} {} {} {} {} {in_digest} {d_scoped}",
        f.n_subs,
        c_scoped.rows.len(),
        c_scoped.stamps.len(),
        c_scoped.due.len(),
        f.refused.len()
    );
    Ok(())
}

fn main() {
    if let Err(why) = run() {
        eprintln!("error: {why}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err("usage: peer check <dir> | peer <run|run-loop|run-probe|run-callback|run-callback-loop> <case> <rounds> <dir> [ctl] [ack]".into());
    }
    let mode = args[1].as_str();
    if mode == "check" {
        let dir = args.get(2).map(|s| s.as_str()).unwrap_or(".");
        check_one(dir, "n0-empty")?;
        for &name in CASE_NAMES {
            check_one(dir, name)?;
        }
        return Ok(());
    }
    if !matches!(
        mode,
        "run" | "run-loop" | "run-probe" | "run-callback" | "run-callback-loop"
    ) {
        return Err(format!("unknown mode {mode}"));
    }
    let name = args.get(2).ok_or("missing case")?.as_str();
    let rounds: usize = args
        .get(3)
        .ok_or("missing rounds")?
        .parse()
        .map_err(|_| "invalid rounds")?;
    if rounds == 0 {
        return Err("rounds must be >= 1".into());
    }
    let dir = args.get(4).map(|s| s.as_str()).unwrap_or(".");
    let ctl = args.get(5).map(|s| s.as_str());
    let ack = args.get(6).map(|s| s.as_str());

    let path = format!("{dir}/{name}.bin");
    let raw = fs::read(&path).map_err(|e| format!("read {path}: {e}"))?;
    let input_digest = sha256_hex(&raw);
    let fixture = decode_fixture(&raw)?;
    let total_rows = fixture.content.rows.len() * rounds;
    let total_items =
        (fixture.content.rows.len() + fixture.content.stamps.len() + fixture.content.due.len())
            * rounds;

    if mode == "run" || mode == "run-loop" {
        let mut contents: Vec<Content> = Vec::with_capacity(rounds);
        let mut maps: Vec<HashMap<u32, u64>> = Vec::with_capacity(rounds);
        for _ in 0..rounds {
            contents.push(fixture.content.clone());
            maps.push(seed_generations_map(&fixture.refused));
        }
        perf_ctl(ctl, ack, "enable\n")?;
        let start = Instant::now();
        if mode == "run" {
            for r in 0..rounds {
                retain_scoped(&mut contents[r], &mut maps[r]);
            }
        } else {
            for r in 0..rounds {
                retain_loop(&mut contents[r], &mut maps[r]);
            }
        }
        let ns = start.elapsed().as_nanos() as u64;
        perf_ctl(ctl, ack, "disable\n")?;

        let rows_kept = contents[0].rows.len();
        let stamps_kept = contents[0].stamps.len();
        let due_kept = contents[0].due.len();
        let mut checksum = 0u64;
        for r in 0..rounds {
            if contents[r].rows.len() != rows_kept
                || contents[r].stamps.len() != stamps_kept
                || contents[r].due.len() != due_kept
            {
                return Err("inconsistent round lengths".into());
            }
            checksum = checksum.wrapping_add(
                (contents[r].rows.len() + contents[r].stamps.len() + contents[r].due.len()) as u64,
            );
        }
        let rg = collect_refused_gens(&fixture.refused, &maps[0]);
        let output_digest = digest_output(&contents[0], &rg);
        println!(
            "{{\"case\":\"{name}\",\"mode\":\"{mode}\",\"rounds\":{rounds},\"subs\":{},\"rows\":{total_rows},\"items\":{total_items},\"rows_kept\":{rows_kept},\"stamps_kept\":{stamps_kept},\"due_kept\":{due_kept},\"refused_count\":{},\"checksum\":{checksum},\"input_digest\":\"{input_digest}\",\"output_digest\":\"{output_digest}\",\"kernel_ns\":{ns}}}",
            fixture.n_subs,
            fixture.refused.len()
        );
        return Ok(());
    }

    if mode == "run-probe" {
        let mut contents: Vec<Content> = Vec::with_capacity(rounds);
        let mut maps: Vec<HashMap<u32, u64>> = Vec::with_capacity(rounds);
        for _ in 0..rounds {
            contents.push(fixture.content.clone());
            maps.push(seed_generations_map(&fixture.refused));
        }
        let mut acc = 0u64;
        perf_ctl(ctl, ack, "enable\n")?;
        let start = Instant::now();
        for r in 0..rounds {
            acc = acc.wrapping_add(probe_only(&contents[r], &mut maps[r]));
        }
        let ns = start.elapsed().as_nanos() as u64;
        perf_ctl(ctl, ack, "disable\n")?;
        println!(
            "{{\"case\":\"{name}\",\"mode\":\"{mode}\",\"rounds\":{rounds},\"rows\":{total_rows},\"items\":{total_items},\"acc\":{acc},\"kernel_ns\":{ns}}}"
        );
        return Ok(());
    }

    let mask = build_refused_mask(fixture.n_subs, &fixture.refused);
    let mut contents: Vec<Content> = Vec::with_capacity(rounds);
    let mut gen_tables: Vec<Vec<u64>> = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        contents.push(fixture.content.clone());
        gen_tables.push(vec![0u64; fixture.n_subs]);
    }
    perf_ctl(ctl, ack, "enable\n")?;
    let start = Instant::now();
    if mode == "run-callback" {
        for r in 0..rounds {
            callback_only_scoped(&mut contents[r], &mask, &mut gen_tables[r]);
        }
    } else {
        for r in 0..rounds {
            callback_only_loop(&mut contents[r], &mask, &mut gen_tables[r]);
        }
    }
    let ns = start.elapsed().as_nanos() as u64;
    perf_ctl(ctl, ack, "disable\n")?;
    let mut checksum = 0u64;
    for r in 0..rounds {
        checksum = checksum.wrapping_add(
            (contents[r].rows.len() + contents[r].stamps.len() + contents[r].due.len()) as u64,
        );
    }
    println!(
        "{{\"case\":\"{name}\",\"mode\":\"{mode}\",\"rounds\":{rounds},\"rows\":{total_rows},\"items\":{total_items},\"rows_kept\":{},\"stamps_kept\":{},\"due_kept\":{},\"checksum\":{checksum},\"kernel_ns\":{ns}}}",
        contents[0].rows.len(),
        contents[0].stamps.len(),
        contents[0].due.len()
    );
    Ok(())
}
