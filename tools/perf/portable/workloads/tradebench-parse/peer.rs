// Adapted from mazshakibaii/modern-systems-benchmark, tradebench/rust/src/main_safe.rs.
// Copyright (c) 2026 mazshakibaii. MIT license in LICENSE.
#![forbid(unsafe_code)]

use std::env;
use std::process;
use std::time::Instant;

const P: u64 = 1_099_511_628_211;
const H0: u64 = 14_695_981_039_346_656_037;

#[inline(always)]
fn mix(h: u64, x: u64) -> u64 {
    (h ^ x).wrapping_mul(P)
}

#[inline(always)]
fn fnv1a32(data: &[u8; 20]) -> u32 {
    let mut c: u32 = 2_166_136_261;
    for &b in data {
        c = (c ^ b as u32).wrapping_mul(16_777_619);
    }
    c
}

struct ParseGen {
    g_sym: u64,
    g_price: u64,
    g_qty: u64,
    g_acct: u64,
    r10: u32,
    r13: u32,
    r17: u32,
    r19: u32,
}

impl ParseGen {
    #[inline(always)]
    fn next(&mut self, idx: usize, rec: &mut [u8; 20]) -> bool {
        let mut typ: u8 = if self.r10 == 0 || self.r10 == 5 { 2 } else { 1 };
        let side: u8 = (idx & 1) as u8;
        let sym = ((self.g_sym >> 16) & 7) as u32;
        self.g_sym = self.g_sym.wrapping_add(2_654_435_761);
        let acct = ((self.g_acct >> 16) & 255) as u32;
        self.g_acct = self.g_acct.wrapping_add(2_246_822_519);
        let oid = idx as u32;
        let mut price = 100_000 + sym * 10_000 + ((self.g_price >> 16) & 255) as u32;
        self.g_price = self.g_price.wrapping_add(1_103_515_245);
        let mut qty = (1 + ((self.g_qty >> 16) % 1000)) as u32;
        self.g_qty = self.g_qty.wrapping_add(3_266_489_917);
        if self.r13 == 12 {
            typ = 0;
        }
        if self.r17 == 16 {
            qty = 0;
        }
        if self.r19 == 18 {
            price = 0;
        }
        rec[0] = typ;
        rec[1] = side;
        rec[2] = sym as u8;
        rec[3] = 0;
        rec[4..8].copy_from_slice(&oid.to_le_bytes());
        rec[8..12].copy_from_slice(&price.to_le_bytes());
        rec[12..16].copy_from_slice(&qty.to_le_bytes());
        rec[16..20].copy_from_slice(&acct.to_le_bytes());
        let corrupt = self.r10 == 9;
        self.r10 = if self.r10 == 9 { 0 } else { self.r10 + 1 };
        self.r13 = if self.r13 == 12 { 0 } else { self.r13 + 1 };
        self.r17 = if self.r17 == 16 { 0 } else { self.r17 + 1 };
        self.r19 = if self.r19 == 18 { 0 } else { self.r19 + 1 };
        corrupt
    }
}

#[inline(always)]
fn parse_validate_one(
    rec: &[u8; 20],
    stored: u32,
    c: u32,
    accepted: &mut u64,
    rejected: &mut u64,
    newc: &mut u64,
    cancelc: &mut u64,
    h: &mut u64,
) {
    let typ = rec[0];
    let side = rec[1];
    let sym = rec[2];
    let oid = u32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]);
    let price = u32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]);
    let qty = u32::from_le_bytes([rec[12], rec[13], rec[14], rec[15]]);
    let acct = u32::from_le_bytes([rec[16], rec[17], rec[18], rec[19]]);
    let ok = (c == stored)
        & ((typ == 1) | (typ == 2))
        & (side <= 1)
        & (sym < 8)
        & (acct < 256)
        & (qty >= 1)
        & (qty <= 1000)
        & (price >= 100_000)
        & (price <= 170_255);
    if ok {
        *accepted += 1;
        if typ == 1 {
            *newc += 1;
        } else {
            *cancelc += 1;
        }
        let mut hh = *h;
        hh = mix(hh, typ as u64);
        hh = mix(hh, side as u64);
        hh = mix(hh, sym as u64);
        hh = mix(hh, acct as u64);
        hh = mix(hh, oid as u64);
        hh = mix(hh, price as u64);
        hh = mix(hh, qty as u64);
        *h = hh;
    } else {
        *rejected += 1;
    }
}

fn run_parse(n: usize) {
    let start_time = Instant::now();
    let total = n.checked_mul(24).expect("parse buffer size overflow");
    let mut buf: Vec<u8> = vec![0u8; total];

    let mut gen = ParseGen {
        g_sym: 0,
        g_price: 0,
        g_qty: 0,
        g_acct: 0,
        r10: 0,
        r13: 0,
        r17: 0,
        r19: 0,
    };

    for (idx, chunk) in buf.chunks_exact_mut(24).enumerate() {
        let (rec_bytes, tail) = chunk.split_at_mut(20);
        let rec: &mut [u8; 20] = rec_bytes.try_into().expect("20-byte record");
        let corrupt = gen.next(idx, rec);
        let mut c = fnv1a32(rec);
        if corrupt {
            c = c.wrapping_add(1);
        }
        tail[0..4].copy_from_slice(&c.to_le_bytes());
    }

    let mut accepted: u64 = 0;
    let mut rejected: u64 = 0;
    let mut newc: u64 = 0;
    let mut cancelc: u64 = 0;
    let mut h: u64 = H0;

    for chunk in buf.chunks_exact(24) {
        let rec_bytes = &chunk[..20];
        let rec: &[u8; 20] = rec_bytes.try_into().expect("20-byte record");
        let stored = u32::from_le_bytes([chunk[20], chunk[21], chunk[22], chunk[23]]);
        let c = fnv1a32(rec);
        parse_validate_one(
            rec,
            stored,
            c,
            &mut accepted,
            &mut rejected,
            &mut newc,
            &mut cancelc,
            &mut h,
        );
    }

    let ns = start_time.elapsed().as_nanos();
    println!(
        r#"{{"op":"parse","messages":{n},"accepted":{accepted},"rejected":{rejected},"new":{newc},"cancel":{cancelc},"checksum":{h},"work":{n},"kernel_ns":{ns}}}"#
    );
}

fn main() {
    let mut args = env::args().skip(1);
    let Some(op) = args.next() else {
        process::exit(2)
    };
    let Some(n) = args.next().and_then(|v| v.parse::<usize>().ok()) else {
        process::exit(2)
    };
    match op.as_str() {
        "parse" => run_parse(n),
        _ => process::exit(2),
    }
}
