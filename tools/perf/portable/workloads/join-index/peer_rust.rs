use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasherDefault, Hasher};
use std::io::{Read, Write};
use std::process;
use std::time::Instant;

const NONE_IDX: u32 = u32::MAX;
const CTRL_EMPTY: u8 = 0x80;
const CTRL_DELETED: u8 = 0xfe;
const FENCE_STRIDE: usize = 64;

#[derive(Clone, Copy)]
enum Mode {
    HashJoinStd,
    HashJoinSwar,
    OrderedIndexL3,
    LsmBtreeL3,
}

#[derive(Clone, Copy)]
enum Scale {
    Full,
    Smoke,
}

#[derive(Clone, Copy)]
struct Payload4 {
    a: u64,
    b: u64,
    c: u64,
    d: u64,
}

#[derive(Clone, Copy)]
struct Payload6 {
    a: u64,
    b: u64,
    c: u64,
    d: u64,
    e: u64,
    f: u64,
}

#[derive(Clone, Copy)]
enum LsmVal {
    Live(Payload6),
    Tombstone,
}

struct Summary {
    mode: &'static str,
    ops: u64,
    matched: u64,
    inserted: u64,
    updated: u64,
    deleted: u64,
    scanned: u64,
    compactions: u64,
    live_keys: u64,
    acc_xor: u64,
    acc_sum: u64,
    rolling: u64,
    kernel_ns: u64,
}

#[inline(always)]
fn mix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

#[inline(always)]
fn make_payload4(key: u64, salt: u64) -> Payload4 {
    let a = mix64(key ^ salt);
    let b = mix64(a ^ 0x11);
    let c = mix64(b ^ 0x22);
    let d = mix64(c ^ 0x33);
    Payload4 { a, b, c, d }
}

#[inline(always)]
fn make_payload4_reins(key: u64, salt: u64) -> Payload4 {
    let a = mix64(key ^ salt);
    let b = mix64(a ^ 0x44);
    let c = mix64(b ^ 0x55);
    let d = mix64(c ^ 0x66);
    Payload4 { a, b, c, d }
}

#[inline(always)]
fn make_payload6(key: u64, salt: u64) -> Payload6 {
    let a = mix64(key ^ salt);
    let b = mix64(a ^ 0x101);
    let c = mix64(b ^ 0x202);
    let d = mix64(c ^ 0x303);
    let e = mix64(d ^ 0x404);
    let f = mix64(e ^ 0x505);
    Payload6 { a, b, c, d, e, f }
}

#[inline(always)]
fn ordered_key_of(id: u64) -> u64 {
    mix64(id ^ 0x7777123456789abc)
}

fn sha256_hex(msg: &[u8]) -> String {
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
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (msg.len() as u64) * 8;
    let mut padded = Vec::with_capacity(((msg.len() + 9 + 63) / 64) * 64);
    padded.extend_from_slice(msg);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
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
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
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
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{:08x}", word);
    }
    out
}

fn summary_sha256(s: &Summary) -> String {
    let mut buf = Vec::with_capacity(88);
    for v in [
        s.ops,
        s.matched,
        s.inserted,
        s.updated,
        s.deleted,
        s.scanned,
        s.compactions,
        s.live_keys,
        s.acc_xor,
        s.acc_sum,
        s.rolling,
    ] {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    sha256_hex(&buf)
}

fn perf_fifo_ready(fifo: &Option<(String, String)>) -> Option<(String, String)> {
    let (ctl, ack) = fifo.as_ref()?;
    if fs::metadata(ctl).is_ok() && fs::metadata(ack).is_ok() {
        Some((ctl.clone(), ack.clone()))
    } else {
        None
    }
}

fn perf_toggle(ctl: &str, ack: &str, cmd: &[u8]) -> Result<(), String> {
    {
        let mut w = OpenOptions::new().write(true).open(ctl).map_err(|e| e.to_string())?;
        w.write_all(cmd).map_err(|e| e.to_string())?;
    }
    {
        let mut r = OpenOptions::new().read(true).open(ack).map_err(|e| e.to_string())?;
        let mut buf = [0u8; 5];
        r.read_exact(&mut buf).map_err(|e| e.to_string())?;
        if &buf != b"ack\n\0" {
            return Err("perf did not acknowledge".to_string());
        }
    }
    Ok(())
}

#[derive(Default)]
struct FastU64Hasher {
    h: u64,
}

impl Hasher for FastU64Hasher {
    #[inline(always)]
    fn finish(&self) -> u64 {
        self.h
    }
    #[inline(always)]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.h = self.h.wrapping_mul(0x9e3779b97f4a7c15).wrapping_add(b as u64);
        }
    }
    #[inline(always)]
    fn write_u64(&mut self, i: u64) {
        let x = i.wrapping_mul(0x9e3779b97f4a7c15);
        self.h = x ^ (x >> 32);
    }
}

type FastHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FastU64Hasher>>;

struct HashJoinInputs {
    build_keys: Vec<u64>,
    build_rows: Vec<Payload4>,
    delete_keys: Vec<u64>,
    reinsert_keys: Vec<u64>,
    reinsert_rows: Vec<Payload4>,
    probe_keys: Vec<u64>,
    probe_weights: Vec<u64>,
}

fn gen_hash_join_inputs(scale: Scale) -> HashJoinInputs {
    let (build_n, key_domain, delete_n, reinsert_n, probe_n) = match scale {
        Scale::Full => (2_097_152usize, 1_572_864u64, 262_144usize, 262_144usize, 2_097_152usize),
        Scale::Smoke => (32_768usize, 24_576u64, 4_096usize, 4_096usize, 32_768usize),
    };
    let mut build_keys = Vec::with_capacity(build_n);
    let mut build_rows = Vec::with_capacity(build_n);
    for i in 0..build_n {
        let iu = i as u64;
        let bucket = mix64(0x10000001u64 ^ iu) % key_domain;
        let k = mix64(bucket ^ 0x517cc1b727220a95);
        build_keys.push(k);
        build_rows.push(make_payload4(k, iu));
    }
    let mut delete_keys = Vec::with_capacity(delete_n);
    for i in 0..delete_n {
        let bucket = mix64(0x20000002u64 ^ (i as u64)) % key_domain;
        let k = mix64(bucket ^ 0x517cc1b727220a95);
        delete_keys.push(k);
    }
    let mut reinsert_keys = Vec::with_capacity(reinsert_n);
    let mut reinsert_rows = Vec::with_capacity(reinsert_n);
    for i in 0..reinsert_n {
        let iu = i as u64;
        let bucket = if (iu & 1) == 0 {
            mix64(0x20000002u64 ^ (iu >> 1)) % key_domain
        } else {
            key_domain + (iu >> 1)
        };
        let k = mix64(bucket ^ 0x517cc1b727220a95);
        reinsert_keys.push(k);
        reinsert_rows.push(make_payload4_reins(k, iu + (build_n as u64)));
    }
    let mut probe_keys = Vec::with_capacity(probe_n);
    let mut probe_weights = Vec::with_capacity(probe_n);
    let half_reins = (reinsert_n as u64) >> 1;
    for i in 0..probe_n {
        let r = mix64(0x30000003u64 ^ (i as u64));
        let tag = r & 3;
        let bucket = if tag == 0 || tag == 1 {
            (r >> 2) % key_domain
        } else if tag == 2 {
            key_domain + ((r >> 2) % half_reins)
        } else {
            key_domain + (reinsert_n as u64) + (r >> 2)
        };
        let k = mix64(bucket ^ 0x517cc1b727220a95);
        probe_keys.push(k);
        probe_weights.push(mix64(r ^ 0x99));
    }
    HashJoinInputs {
        build_keys,
        build_rows,
        delete_keys,
        reinsert_keys,
        reinsert_rows,
        probe_keys,
        probe_weights,
    }
}

fn run_hash_join_std_kernel(inp: &HashJoinInputs) -> Summary {
    let build_n = inp.build_keys.len();
    let delete_n = inp.delete_keys.len();
    let reinsert_n = inp.reinsert_keys.len();
    let probe_n = inp.probe_keys.len();
    let total_rows = build_n + reinsert_n;

    let mut ht: FastHashMap<u64, u32> = FastHashMap::default();
    let mut stored_rows: Vec<Payload4> = Vec::with_capacity(total_rows);
    let mut next_row: Vec<u32> = Vec::with_capacity(total_rows);

    let mut inserted = 0u64;
    let mut updated = 0u64;
    let mut deleted = 0u64;
    let mut matched = 0u64;
    let mut acc_xor = 0u64;
    let mut acc_sum = 0u64;
    let mut rolling = 0xcbf29ce484222325u64;

    for i in 0..build_n {
        let row_idx = i as u32;
        let k = inp.build_keys[i];
        stored_rows.push(inp.build_rows[i]);
        let prev = match ht.insert(k, row_idx) {
            Some(old) => {
                updated += 1;
                old
            }
            None => {
                inserted += 1;
                NONE_IDX
            }
        };
        next_row.push(prev);
    }

    for i in 0..delete_n {
        let k = inp.delete_keys[i];
        if let Some(old_head) = ht.remove(&k) {
            deleted += 1;
            acc_xor ^= mix64(k ^ (old_head as u64));
        }
    }

    for i in 0..reinsert_n {
        let row_idx = (build_n + i) as u32;
        let k = inp.reinsert_keys[i];
        stored_rows.push(inp.reinsert_rows[i]);
        let prev = match ht.insert(k, row_idx) {
            Some(old) => {
                updated += 1;
                old
            }
            None => {
                inserted += 1;
                NONE_IDX
            }
        };
        next_row.push(prev);
    }

    for i in 0..probe_n {
        let k = inp.probe_keys[i];
        let w = inp.probe_weights[i];
        if let Some(&head) = ht.get(&k) {
            let mut cur = head;
            while cur != NONE_IDX {
                let idx = cur as usize;
                let r = stored_rows[idx];
                let h = mix64(k ^ r.a ^ r.b.wrapping_mul(3) ^ r.c ^ r.d ^ w);
                acc_xor ^= h;
                acc_sum = acc_sum.wrapping_add(h);
                rolling = mix64(rolling ^ h ^ matched);
                matched += 1;
                cur = next_row[idx];
            }
        }
    }

    let live_keys = ht.len() as u64;
    let ops = (build_n + delete_n + reinsert_n + probe_n) as u64;
    Summary {
        mode: "hash-join-std",
        ops,
        matched,
        inserted,
        updated,
        deleted,
        scanned: matched,
        compactions: 0,
        live_keys,
        acc_xor,
        acc_sum,
        rolling,
        kernel_ns: 0,
    }
}

struct SwissTable {
    cap: usize,
    mask: usize,
    len: usize,
    growth_left: usize,
    ctrl: Vec<u8>,
    keys: Vec<u64>,
    vals: Vec<u32>,
}

#[inline(always)]
fn swiss_hash(k: u64) -> u64 {
    let h = k.wrapping_mul(0x9e3779b97f4a7c15);
    h ^ (h >> 32)
}

#[inline(always)]
fn match_group_byte(ctrl: &[u8], pos: usize, byte: u8) -> u32 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::*;
        let g = _mm_loadu_si128(ctrl.as_ptr().add(pos) as *const __m128i);
        let target = _mm_set1_epi8(byte as i8);
        _mm_movemask_epi8(_mm_cmpeq_epi8(g, target)) as u32
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let mut mask = 0u32;
        for i in 0..16 {
            if ctrl[pos + i] == byte {
                mask |= 1u32 << i;
            }
        }
        mask
    }
}

impl SwissTable {
    fn new(cap: usize) -> Self {
        SwissTable {
            cap,
            mask: cap - 1,
            len: 0,
            growth_left: (cap * 7) >> 3,
            ctrl: vec![CTRL_EMPTY; cap + 16],
            keys: vec![0u64; cap],
            vals: vec![NONE_IDX; cap],
        }
    }

    #[inline(always)]
    fn set_ctrl(&mut self, idx: usize, tag: u8) {
        self.ctrl[idx] = tag;
        if idx < 16 {
            self.ctrl[self.cap + idx] = tag;
        }
    }

    #[inline(always)]
    fn insert_no_grow(&mut self, k: u64, v: u32) -> u32 {
        let h = swiss_hash(k);
        let tag = (h & 0x7f) as u8;
        let mut pos = ((h >> 7) as usize) & self.mask;
        let mut first_del = usize::MAX;
        let mut step = 0usize;
        loop {
            let mut eq_mask = match_group_byte(&self.ctrl, pos, tag);
            while eq_mask != 0 {
                let lane = eq_mask.trailing_zeros() as usize;
                let idx = (pos + lane) & self.mask;
                if self.keys[idx] == k {
                    let old = self.vals[idx];
                    self.vals[idx] = v;
                    return old;
                }
                eq_mask &= eq_mask - 1;
            }
            if first_del == usize::MAX {
                let dm = match_group_byte(&self.ctrl, pos, CTRL_DELETED);
                if dm != 0 {
                    first_del = (pos + dm.trailing_zeros() as usize) & self.mask;
                }
            }
            let em = match_group_byte(&self.ctrl, pos, CTRL_EMPTY);
            if em != 0 {
                let target = if first_del != usize::MAX {
                    first_del
                } else {
                    self.growth_left -= 1;
                    (pos + em.trailing_zeros() as usize) & self.mask
                };
                self.set_ctrl(target, tag);
                self.keys[target] = k;
                self.vals[target] = v;
                self.len += 1;
                return NONE_IDX;
            }
            step += 16;
            pos = (pos + step) & self.mask;
        }
    }

    fn rehash(&mut self, new_cap: usize) {
        let mut fresh = SwissTable::new(new_cap);
        for i in 0..self.cap {
            if (self.ctrl[i] & 0x80) == 0 {
                let _ = fresh.insert_no_grow(self.keys[i], self.vals[i]);
            }
        }
        *self = fresh;
    }

    #[inline(always)]
    fn upsert(&mut self, k: u64, v: u32) -> u32 {
        if self.growth_left == 0 {
            let next_cap = if self.len * 2 < self.cap { self.cap } else { self.cap * 2 };
            self.rehash(next_cap);
        }
        self.insert_no_grow(k, v)
    }

    #[inline(always)]
    fn get(&self, k: u64) -> u32 {
        let h = swiss_hash(k);
        let tag = (h & 0x7f) as u8;
        let mut pos = ((h >> 7) as usize) & self.mask;
        let mut step = 0usize;
        loop {
            let mut eq_mask = match_group_byte(&self.ctrl, pos, tag);
            while eq_mask != 0 {
                let lane = eq_mask.trailing_zeros() as usize;
                let idx = (pos + lane) & self.mask;
                if self.keys[idx] == k {
                    return self.vals[idx];
                }
                eq_mask &= eq_mask - 1;
            }
            if match_group_byte(&self.ctrl, pos, CTRL_EMPTY) != 0 {
                return NONE_IDX;
            }
            step += 16;
            pos = (pos + step) & self.mask;
        }
    }

    #[inline(always)]
    fn remove(&mut self, k: u64) -> u32 {
        let h = swiss_hash(k);
        let tag = (h & 0x7f) as u8;
        let mut pos = ((h >> 7) as usize) & self.mask;
        let mut step = 0usize;
        loop {
            let mut eq_mask = match_group_byte(&self.ctrl, pos, tag);
            while eq_mask != 0 {
                let lane = eq_mask.trailing_zeros() as usize;
                let idx = (pos + lane) & self.mask;
                if self.keys[idx] == k {
                    let old = self.vals[idx];
                    self.set_ctrl(idx, CTRL_DELETED);
                    self.len -= 1;
                    return old;
                }
                eq_mask &= eq_mask - 1;
            }
            if match_group_byte(&self.ctrl, pos, CTRL_EMPTY) != 0 {
                return NONE_IDX;
            }
            step += 16;
            pos = (pos + step) & self.mask;
        }
    }
}

fn run_hash_join_swar_kernel(inp: &HashJoinInputs) -> Summary {
    let build_n = inp.build_keys.len();
    let delete_n = inp.delete_keys.len();
    let reinsert_n = inp.reinsert_keys.len();
    let probe_n = inp.probe_keys.len();
    let total_rows = build_n + reinsert_n;

    let mut ht = SwissTable::new(64);
    let mut stored_rows: Vec<Payload4> = Vec::with_capacity(total_rows);
    let mut next_row: Vec<u32> = Vec::with_capacity(total_rows);

    let mut inserted = 0u64;
    let mut updated = 0u64;
    let mut deleted = 0u64;
    let mut matched = 0u64;
    let mut acc_xor = 0u64;
    let mut acc_sum = 0u64;
    let mut rolling = 0xcbf29ce484222325u64;

    for i in 0..build_n {
        let row_idx = i as u32;
        let k = inp.build_keys[i];
        stored_rows.push(inp.build_rows[i]);
        let prev = ht.upsert(k, row_idx);
        next_row.push(prev);
        if prev == NONE_IDX {
            inserted += 1;
        } else {
            updated += 1;
        }
    }

    for i in 0..delete_n {
        let k = inp.delete_keys[i];
        let old_head = ht.remove(k);
        if old_head != NONE_IDX {
            deleted += 1;
            acc_xor ^= mix64(k ^ (old_head as u64));
        }
    }

    for i in 0..reinsert_n {
        let row_idx = (build_n + i) as u32;
        let k = inp.reinsert_keys[i];
        stored_rows.push(inp.reinsert_rows[i]);
        let prev = ht.upsert(k, row_idx);
        next_row.push(prev);
        if prev == NONE_IDX {
            inserted += 1;
        } else {
            updated += 1;
        }
    }

    for i in 0..probe_n {
        let k = inp.probe_keys[i];
        let w = inp.probe_weights[i];
        let mut cur = ht.get(k);
        while cur != NONE_IDX {
            let idx = cur as usize;
            let r = stored_rows[idx];
            let h = mix64(k ^ r.a ^ r.b.wrapping_mul(3) ^ r.c ^ r.d ^ w);
            acc_xor ^= h;
            acc_sum = acc_sum.wrapping_add(h);
            rolling = mix64(rolling ^ h ^ matched);
            matched += 1;
            cur = next_row[idx];
        }
    }

    let live_keys = ht.len as u64;
    let ops = (build_n + delete_n + reinsert_n + probe_n) as u64;
    Summary {
        mode: "hash-join-swar",
        ops,
        matched,
        inserted,
        updated,
        deleted,
        scanned: matched,
        compactions: 0,
        live_keys,
        acc_xor,
        acc_sum,
        rolling,
        kernel_ns: 0,
    }
}

struct OrderedIndexInputs {
    init_keys: Vec<u64>,
    init_vals: Vec<Payload6>,
    get_keys: Vec<u64>,
    upd_keys: Vec<u64>,
    upd_vals: Vec<Payload6>,
    del_keys: Vec<u64>,
    reins_keys: Vec<u64>,
    reins_vals: Vec<Payload6>,
    range_los: Vec<u64>,
    range_his: Vec<u64>,
}

fn gen_ordered_index_inputs(scale: Scale) -> OrderedIndexInputs {
    let (init_n, get_n, upd_n, del_n, reins_n, range_n, range_width) = match scale {
        Scale::Full => (
            1_048_576usize,
            524_288usize,
            262_144usize,
            262_144usize,
            131_072usize,
            16_384usize,
            0x0002db0000000000u64,
        ),
        Scale::Smoke => (
            16_384usize,
            8_192usize,
            4_096usize,
            4_096usize,
            2_048usize,
            256usize,
            0x00b6c00000000000u64,
        ),
    };
    let mut init_keys = Vec::with_capacity(init_n);
    let mut init_vals = Vec::with_capacity(init_n);
    for i in 0..init_n {
        let iu = i as u64;
        let k = ordered_key_of(iu);
        init_keys.push(k);
        init_vals.push(make_payload6(k, iu));
    }
    let mut get_keys = Vec::with_capacity(get_n);
    for i in 0..get_n {
        let iu = i as u64;
        let id = if (iu & 3) != 3 {
            mix64(0x4000u64 ^ iu) % (init_n as u64)
        } else {
            (init_n as u64) + (reins_n as u64) + iu
        };
        get_keys.push(ordered_key_of(id));
    }
    let mut upd_keys = Vec::with_capacity(upd_n);
    let mut upd_vals = Vec::with_capacity(upd_n);
    for i in 0..upd_n {
        let iu = i as u64;
        let id = mix64(0x5000u64 ^ iu) % (init_n as u64);
        let k = ordered_key_of(id);
        upd_keys.push(k);
        upd_vals.push(make_payload6(k, iu + 0x90000000u64));
    }
    let mut del_keys = Vec::with_capacity(del_n);
    for i in 0..del_n {
        let iu = i as u64;
        let id = iu * 4 + (mix64(0x6000u64 ^ iu) & 3);
        del_keys.push(ordered_key_of(id));
    }
    let mut reins_keys = Vec::with_capacity(reins_n);
    let mut reins_vals = Vec::with_capacity(reins_n);
    for i in 0..reins_n {
        let iu = i as u64;
        let id = (init_n as u64) + iu;
        let k = ordered_key_of(id);
        reins_keys.push(k);
        reins_vals.push(make_payload6(k, iu + 0xa0000000u64));
    }
    let mut range_los = Vec::with_capacity(range_n);
    let mut range_his = Vec::with_capacity(range_n);
    for i in 0..range_n {
        let lo = mix64(0x7000u64 ^ (i as u64));
        let hi = lo.saturating_add(range_width);
        range_los.push(lo);
        range_his.push(hi);
    }
    OrderedIndexInputs {
        init_keys,
        init_vals,
        get_keys,
        upd_keys,
        upd_vals,
        del_keys,
        reins_keys,
        reins_vals,
        range_los,
        range_his,
    }
}

fn run_ordered_index_kernel(inp: &OrderedIndexInputs) -> Summary {
    let init_n = inp.init_keys.len();
    let get_n = inp.get_keys.len();
    let upd_n = inp.upd_keys.len();
    let del_n = inp.del_keys.len();
    let reins_n = inp.reins_keys.len();
    let range_n = inp.range_los.len();

    let mut tree: BTreeMap<u64, Payload6> = BTreeMap::new();
    let mut inserted = 0u64;
    let mut updated = 0u64;
    let mut deleted = 0u64;
    let mut matched = 0u64;
    let mut scanned = 0u64;
    let mut acc_xor = 0u64;
    let mut acc_sum = 0u64;
    let mut rolling = 0xcbf29ce484222325u64;

    for i in 0..init_n {
        if tree.insert(inp.init_keys[i], inp.init_vals[i]).is_some() {
            updated += 1;
        } else {
            inserted += 1;
        }
    }

    for i in 0..get_n {
        let k = inp.get_keys[i];
        if let Some(v) = tree.get(&k) {
            let h = mix64(k ^ v.a ^ v.b ^ v.c ^ v.d ^ v.e ^ v.f);
            acc_xor ^= h;
            acc_sum = acc_sum.wrapping_add(h);
            rolling = mix64(rolling ^ h ^ matched);
            matched += 1;
        }
    }

    for i in 0..upd_n {
        let k = inp.upd_keys[i];
        if let Some(ov) = tree.insert(k, inp.upd_vals[i]) {
            let h = mix64(k ^ ov.a ^ ov.b ^ ov.c ^ ov.d ^ ov.e ^ ov.f);
            acc_xor ^= h;
            acc_sum = acc_sum.wrapping_add(h);
            rolling = mix64(rolling ^ h ^ updated);
            updated += 1;
        } else {
            inserted += 1;
        }
    }

    for i in 0..del_n {
        if tree.remove(&inp.del_keys[i]).is_some() {
            deleted += 1;
        }
    }

    for i in 0..reins_n {
        if tree.insert(inp.reins_keys[i], inp.reins_vals[i]).is_some() {
            updated += 1;
        } else {
            inserted += 1;
        }
    }

    for i in 0..range_n {
        let lo = inp.range_los[i];
        let hi = inp.range_his[i];
        let mut prev_set = false;
        let mut prev_k = 0u64;
        for (&k, v) in tree.range(lo..=hi) {
            if prev_set && k <= prev_k {
                acc_xor ^= 0xdeadbeefdeadbeef;
            }
            prev_k = k;
            prev_set = true;
            let h = mix64(k ^ v.a ^ v.b ^ v.c ^ v.d ^ v.e ^ v.f);
            acc_xor ^= h;
            acc_sum = acc_sum.wrapping_add(h);
            rolling = mix64(rolling ^ h ^ scanned);
            scanned += 1;
        }
    }

    let live_keys = tree.len() as u64;
    let ops = (init_n + get_n + upd_n + del_n + reins_n + range_n) as u64;
    Summary {
        mode: "ordered-index-l3",
        ops,
        matched,
        inserted,
        updated,
        deleted,
        scanned,
        compactions: 0,
        live_keys,
        acc_xor,
        acc_sum,
        rolling,
        kernel_ns: 0,
    }
}

struct SortedRun {
    keys: Vec<u64>,
    vals: Vec<LsmVal>,
    fence_keys: Vec<u64>,
    min_key: u64,
    max_key: u64,
}

impl SortedRun {
    fn build(keys: Vec<u64>, vals: Vec<LsmVal>) -> Self {
        let n = keys.len();
        let mut fence_keys = Vec::with_capacity((n + FENCE_STRIDE - 1) / FENCE_STRIDE);
        let mut i = 0;
        while i < n {
            fence_keys.push(keys[i]);
            i += FENCE_STRIDE;
        }
        let min_key = if n > 0 { keys[0] } else { 0 };
        let max_key = if n > 0 { keys[n - 1] } else { 0 };
        SortedRun { keys, vals, fence_keys, min_key, max_key }
    }

    #[inline(always)]
    fn lower_bound(&self, target: u64) -> usize {
        let n = self.keys.len();
        if n == 0 || target <= self.min_key {
            return 0;
        }
        if target > self.max_key {
            return n;
        }
        let mut flo = 0usize;
        let mut fhi = self.fence_keys.len();
        while flo < fhi {
            let mid = flo + ((fhi - flo) >> 1);
            if self.fence_keys[mid] < target {
                flo = mid + 1;
            } else {
                fhi = mid;
            }
        }
        let mut lo = if flo > 0 { (flo - 1) * FENCE_STRIDE } else { 0 };
        let mut hi = (lo + FENCE_STRIDE).min(n);
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            if self.keys[mid] < target {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    #[inline(always)]
    fn get(&self, k: u64) -> Option<LsmVal> {
        let n = self.keys.len();
        if n == 0 || k < self.min_key || k > self.max_key {
            return None;
        }
        let idx = self.lower_bound(k);
        if idx < n && self.keys[idx] == k {
            Some(self.vals[idx])
        } else {
            None
        }
    }
}

fn merge_runs(runs: &[SortedRun], drop_tombstones: bool) -> SortedRun {
    let k_runs = runs.len();
    let total_est: usize = runs.iter().map(|r| r.keys.len()).sum();
    let mut pos = vec![0usize; k_runs];
    let mut out_keys = Vec::with_capacity(total_est);
    let mut out_vals = Vec::with_capacity(total_est);
    loop {
        let mut found = false;
        let mut min_k = 0u64;
        let mut best_run = 0usize;
        for ri in 0..k_runs {
            let p = pos[ri];
            if p < runs[ri].keys.len() {
                let rk = runs[ri].keys[p];
                if !found || rk < min_k {
                    found = true;
                    min_k = rk;
                    best_run = ri;
                }
            }
        }
        if !found {
            break;
        }
        let chosen = runs[best_run].vals[pos[best_run]];
        for ri in 0..k_runs {
            let p = pos[ri];
            if p < runs[ri].keys.len() && runs[ri].keys[p] == min_k {
                pos[ri] = p + 1;
            }
        }
        match chosen {
            LsmVal::Live(p) => {
                out_keys.push(min_k);
                out_vals.push(LsmVal::Live(p));
            }
            LsmVal::Tombstone => {
                if !drop_tombstones {
                    out_keys.push(min_k);
                    out_vals.push(LsmVal::Tombstone);
                }
            }
        }
    }
    SortedRun::build(out_keys, out_vals)
}

struct LsmState {
    mem: BTreeMap<u64, LsmVal>,
    l0: Vec<SortedRun>,
    l1: Vec<SortedRun>,
    l2: Option<SortedRun>,
    l0_compact_at: usize,
    l1_compact_at: usize,
    compactions: u64,
}

impl LsmState {
    fn flush(&mut self) {
        if self.mem.is_empty() {
            return;
        }
        let n = self.mem.len();
        let mut keys = Vec::with_capacity(n);
        let mut vals = Vec::with_capacity(n);
        let mem = std::mem::take(&mut self.mem);
        for (k, v) in mem {
            keys.push(k);
            vals.push(v);
        }
        self.l0.push(SortedRun::build(keys, vals));

        if self.l0.len() >= self.l0_compact_at {
            let mut ordered = Vec::with_capacity(self.l0.len());
            while let Some(r) = self.l0.pop() {
                ordered.push(r);
            }
            let merged = merge_runs(&ordered, false);
            self.l1.push(merged);
            self.compactions += 1;
        }

        if self.l1.len() >= self.l1_compact_at {
            let mut ordered = Vec::with_capacity(self.l1.len() + 1);
            while let Some(r) = self.l1.pop() {
                ordered.push(r);
            }
            if let Some(r) = self.l2.take() {
                ordered.push(r);
            }
            let merged = merge_runs(&ordered, true);
            self.l2 = Some(merged);
            self.compactions += 1;
        }
    }

    fn compact_all(&mut self) {
        if !self.mem.is_empty() {
            let n = self.mem.len();
            let mut keys = Vec::with_capacity(n);
            let mut vals = Vec::with_capacity(n);
            let mem = std::mem::take(&mut self.mem);
            for (k, v) in mem {
                keys.push(k);
                vals.push(v);
            }
            self.l0.push(SortedRun::build(keys, vals));
        }
        if self.l0.is_empty() && self.l1.is_empty() {
            return;
        }
        let mut ordered = Vec::with_capacity(self.l0.len() + self.l1.len() + 1);
        while let Some(r) = self.l0.pop() {
            ordered.push(r);
        }
        while let Some(r) = self.l1.pop() {
            ordered.push(r);
        }
        if let Some(r) = self.l2.take() {
            ordered.push(r);
        }
        let merged = merge_runs(&ordered, true);
        self.l2 = Some(merged);
        self.compactions += 1;
    }

    fn get(&self, k: u64) -> Option<Payload6> {
        if let Some(&v) = self.mem.get(&k) {
            return match v {
                LsmVal::Live(p) => Some(p),
                LsmVal::Tombstone => None,
            };
        }
        for r in self.l0.iter().rev() {
            if let Some(v) = r.get(k) {
                return match v {
                    LsmVal::Live(p) => Some(p),
                    LsmVal::Tombstone => None,
                };
            }
        }
        for r in self.l1.iter().rev() {
            if let Some(v) = r.get(k) {
                return match v {
                    LsmVal::Live(p) => Some(p),
                    LsmVal::Tombstone => None,
                };
            }
        }
        if let Some(r) = &self.l2 {
            if let Some(v) = r.get(k) {
                return match v {
                    LsmVal::Live(p) => Some(p),
                    LsmVal::Tombstone => None,
                };
            }
        }
        None
    }

    fn scan(
        &self,
        lo: u64,
        hi: u64,
        acc_xor: &mut u64,
        acc_sum: &mut u64,
        rolling: &mut u64,
        scanned: &mut u64,
    ) {
        let mut streams: Vec<(Vec<u64>, Vec<LsmVal>, usize)> = Vec::with_capacity(10);
        if !self.mem.is_empty() {
            let mut mk = Vec::new();
            let mut mv = Vec::new();
            for (&k, &v) in self.mem.range(lo..=hi) {
                mk.push(k);
                mv.push(v);
            }
            if !mk.is_empty() {
                streams.push((mk, mv, 0));
            }
        }
        let push_run = |streams: &mut Vec<(Vec<u64>, Vec<LsmVal>, usize)>, r: &SortedRun| {
            let n = r.keys.len();
            if n == 0 || hi < r.min_key || lo > r.max_key {
                return;
            }
            let mut idx = r.lower_bound(lo);
            let mut ks = Vec::new();
            let mut vs = Vec::new();
            while idx < n && r.keys[idx] <= hi {
                ks.push(r.keys[idx]);
                vs.push(r.vals[idx]);
                idx += 1;
            }
            if !ks.is_empty() {
                streams.push((ks, vs, 0));
            }
        };
        for r in self.l0.iter().rev() {
            push_run(&mut streams, r);
        }
        for r in self.l1.iter().rev() {
            push_run(&mut streams, r);
        }
        if let Some(r) = &self.l2 {
            push_run(&mut streams, r);
        }
        let n_streams = streams.len();
        if n_streams == 0 {
            return;
        }
        loop {
            let mut found = false;
            let mut min_k = 0u64;
            let mut best_si = 0usize;
            for si in 0..n_streams {
                let p = streams[si].2;
                if p < streams[si].0.len() {
                    let sk = streams[si].0[p];
                    if !found || sk < min_k {
                        found = true;
                        min_k = sk;
                        best_si = si;
                    }
                }
            }
            if !found {
                break;
            }
            let chosen = streams[best_si].1[streams[best_si].2];
            for si in 0..n_streams {
                let p = streams[si].2;
                if p < streams[si].0.len() && streams[si].0[p] == min_k {
                    streams[si].2 = p + 1;
                }
            }
            if let LsmVal::Live(v) = chosen {
                let h = mix64(min_k ^ v.a ^ v.b ^ v.c ^ v.d ^ v.e ^ v.f);
                *acc_xor ^= h;
                *acc_sum = acc_sum.wrapping_add(h);
                *rolling = mix64(*rolling ^ h ^ *scanned);
                *scanned += 1;
            }
        }
    }
}

struct LsmInputs {
    epochs: usize,
    writes_per_epoch: usize,
    mem_limit: usize,
    l0_compact_at: usize,
    l1_compact_at: usize,
    lookups_per_epoch: usize,
    scans_per_epoch: usize,
    write_keys: Vec<u64>,
    write_is_del: Vec<u8>,
    write_vals: Vec<Payload6>,
    lookup_keys: Vec<u64>,
    scan_los: Vec<u64>,
    scan_his: Vec<u64>,
}

fn gen_lsm_inputs(scale: Scale) -> LsmInputs {
    let (
        epochs,
        writes_per_epoch,
        mem_limit,
        l0_compact_at,
        l1_compact_at,
        lookups_per_epoch,
        scans_per_epoch,
        key_space,
        range_width,
    ) = match scale {
        Scale::Full => (
            48usize,
            32_768usize,
            32_768usize,
            4usize,
            4usize,
            8_192usize,
            256usize,
            1_310_720u64,
            0x0002800000000000u64,
        ),
        Scale::Smoke => (
            12usize,
            1_024usize,
            1_024usize,
            4usize,
            3usize,
            256usize,
            32usize,
            8_192u64,
            0x0180000000000000u64,
        ),
    };
    let total_writes = epochs * writes_per_epoch;
    let total_lookups = epochs * lookups_per_epoch;
    let total_scans = epochs * scans_per_epoch;

    let mut write_keys = Vec::with_capacity(total_writes);
    let mut write_is_del = Vec::with_capacity(total_writes);
    let mut write_vals = Vec::with_capacity(total_writes);
    for i in 0..total_writes {
        let iu = i as u64;
        let r = mix64(0x80000001u64 ^ iu);
        let is_del = if (iu & 3) == 3 { 1u8 } else { 0u8 };
        let id = r % key_space;
        let k = ordered_key_of(id);
        write_keys.push(k);
        write_is_del.push(is_del);
        write_vals.push(make_payload6(k, iu + 0x55550000u64));
    }

    let mut lookup_keys = Vec::with_capacity(total_lookups);
    for i in 0..total_lookups {
        let iu = i as u64;
        let r = mix64(0x90000002u64 ^ iu);
        let id = if (iu & 3) != 3 { r % key_space } else { key_space + iu };
        lookup_keys.push(ordered_key_of(id));
    }

    let mut scan_los = Vec::with_capacity(total_scans);
    let mut scan_his = Vec::with_capacity(total_scans);
    for i in 0..total_scans {
        let lo = mix64(0xa0000003u64 ^ (i as u64));
        let hi = lo.saturating_add(range_width);
        scan_los.push(lo);
        scan_his.push(hi);
    }

    LsmInputs {
        epochs,
        writes_per_epoch,
        mem_limit,
        l0_compact_at,
        l1_compact_at,
        lookups_per_epoch,
        scans_per_epoch,
        write_keys,
        write_is_del,
        write_vals,
        lookup_keys,
        scan_los,
        scan_his,
    }
}

fn run_lsm_btree_kernel(inp: &LsmInputs) -> Summary {
    let mut state = LsmState {
        mem: BTreeMap::new(),
        l0: Vec::new(),
        l1: Vec::new(),
        l2: None,
        l0_compact_at: inp.l0_compact_at,
        l1_compact_at: inp.l1_compact_at,
        compactions: 0,
    };

    let mut inserted = 0u64;
    let mut updated = 0u64;
    let mut deleted = 0u64;
    let mut matched = 0u64;
    let mut scanned = 0u64;
    let mut acc_xor = 0u64;
    let mut acc_sum = 0u64;
    let mut rolling = 0xcbf29ce484222325u64;

    let mut w_off = 0usize;
    let mut l_off = 0usize;
    let mut s_off = 0usize;

    for _ in 0..inp.epochs {
        for _ in 0..inp.writes_per_epoch {
            let k = inp.write_keys[w_off];
            if inp.write_is_del[w_off] != 0 {
                let _ = state.mem.insert(k, LsmVal::Tombstone);
                deleted += 1;
            } else if state.mem.insert(k, LsmVal::Live(inp.write_vals[w_off])).is_some() {
                updated += 1;
            } else {
                inserted += 1;
            }
            w_off += 1;
            if state.mem.len() >= inp.mem_limit {
                state.flush();
            }
        }
        state.flush();

        for _ in 0..inp.lookups_per_epoch {
            let k = inp.lookup_keys[l_off];
            l_off += 1;
            if let Some(v) = state.get(k) {
                let h = mix64(k ^ v.a ^ v.b ^ v.c ^ v.d ^ v.e ^ v.f);
                acc_xor ^= h;
                acc_sum = acc_sum.wrapping_add(h);
                rolling = mix64(rolling ^ h ^ matched);
                matched += 1;
            }
        }

        for _ in 0..inp.scans_per_epoch {
            let lo = inp.scan_los[s_off];
            let hi = inp.scan_his[s_off];
            s_off += 1;
            state.scan(lo, hi, &mut acc_xor, &mut acc_sum, &mut rolling, &mut scanned);
        }
    }

    state.compact_all();
    let live_keys = state.l2.as_ref().map_or(0, |r| r.keys.len() as u64);
    let ops = (w_off + l_off + s_off) as u64;
    Summary {
        mode: "lsm-btree-l3",
        ops,
        matched,
        inserted,
        updated,
        deleted,
        scanned,
        compactions: state.compactions,
        live_keys,
        acc_xor,
        acc_sum,
        rolling,
        kernel_ns: 0,
    }
}

fn main() {
    let raw: Vec<String> = env::args().skip(1).collect();
    let mut pos: Vec<String> = Vec::new();
    let mut fifo: Option<(String, String)> = None;
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == "--perf-fifo" {
            if i + 2 >= raw.len() {
                process::exit(2);
            }
            fifo = Some((raw[i + 1].clone(), raw[i + 2].clone()));
            i += 3;
        } else {
            pos.push(raw[i].clone());
            i += 1;
        }
    }
    if pos.is_empty() {
        process::exit(2);
    }
    let mode = match pos[0].as_str() {
        "hash-join-std" => Mode::HashJoinStd,
        "hash-join-swar" => Mode::HashJoinSwar,
        "ordered-index-l3" => Mode::OrderedIndexL3,
        "lsm-btree-l3" => Mode::LsmBtreeL3,
        _ => process::exit(2),
    };
    let scale = if pos.len() >= 2 {
        match pos[1].as_str() {
            "full" => Scale::Full,
            "smoke" => Scale::Smoke,
            _ => process::exit(2),
        }
    } else {
        Scale::Full
    };

    let active_fifo = perf_fifo_ready(&fifo);

    let summary = match mode {
        Mode::HashJoinStd => {
            let inp = gen_hash_join_inputs(scale);
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"enable\n").is_err() {
                    process::exit(1);
                }
            }
            let t0 = Instant::now();
            let mut s = run_hash_join_std_kernel(&inp);
            let ns = t0.elapsed().as_nanos() as u64;
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"disable\n").is_err() {
                    process::exit(1);
                }
            }
            s.kernel_ns = ns;
            s
        }
        Mode::HashJoinSwar => {
            let inp = gen_hash_join_inputs(scale);
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"enable\n").is_err() {
                    process::exit(1);
                }
            }
            let t0 = Instant::now();
            let mut s = run_hash_join_swar_kernel(&inp);
            let ns = t0.elapsed().as_nanos() as u64;
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"disable\n").is_err() {
                    process::exit(1);
                }
            }
            s.kernel_ns = ns;
            s
        }
        Mode::OrderedIndexL3 => {
            let inp = gen_ordered_index_inputs(scale);
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"enable\n").is_err() {
                    process::exit(1);
                }
            }
            let t0 = Instant::now();
            let mut s = run_ordered_index_kernel(&inp);
            let ns = t0.elapsed().as_nanos() as u64;
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"disable\n").is_err() {
                    process::exit(1);
                }
            }
            s.kernel_ns = ns;
            s
        }
        Mode::LsmBtreeL3 => {
            let inp = gen_lsm_inputs(scale);
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"enable\n").is_err() {
                    process::exit(1);
                }
            }
            let t0 = Instant::now();
            let mut s = run_lsm_btree_kernel(&inp);
            let ns = t0.elapsed().as_nanos() as u64;
            if let Some((ref ctl, ref ack)) = active_fifo {
                if perf_toggle(ctl, ack, b"disable\n").is_err() {
                    process::exit(1);
                }
            }
            s.kernel_ns = ns;
            s
        }
    };

    let sha = summary_sha256(&summary);
    println!(
        "{{\"mode\":\"{}\",\"ops\":{},\"matched\":{},\"inserted\":{},\"updated\":{},\"deleted\":{},\"scanned\":{},\"compactions\":{},\"live_keys\":{},\"digest\":\"{:016x}\",\"sha256\":\"{}\",\"kernel_ns\":{}}}",
        summary.mode,
        summary.ops,
        summary.matched,
        summary.inserted,
        summary.updated,
        summary.deleted,
        summary.scanned,
        summary.compactions,
        summary.live_keys,
        summary.rolling,
        sha,
        summary.kernel_ns
    );
}
