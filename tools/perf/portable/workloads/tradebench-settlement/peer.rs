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

const ACCOUNTS: usize = 4096;
const BATCH: usize = 65_536;
const INITIAL_BALANCE: i64 = 1_000_000_000_000;

fn post_batch<'a>(
    entries: impl Iterator<Item = (&'a mut i64, &'a mut i64)>,
    postings: &mut u64,
    netted: &mut u64,
) {
    for (balance, pending) in entries {
        let amount = *pending;
        if amount != 0 {
            *balance += amount;
            if amount > 0 {
                *netted = netted.wrapping_add(amount as u64);
            }
            *postings += 1;
            *pending = 0;
        }
    }
}

fn run_settle(n: usize) {
    let start_time = Instant::now();
    let mut balances = [INITIAL_BALANCE; ACCOUNTS];
    let mut pending = [0i64; ACCOUNTS];
    let mut settled_postings: u64 = 0;
    let mut netted_volume: u64 = 0;

    let mut g_buy: u64 = 17;
    let mut g_sell: u64 = 37;
    let mut g_amt: u64 = 12_345;

    let mut start = 0usize;
    while start < n {
        let end = (start + BATCH).min(n);
        for _ in start..end {
            let buyer = ((g_buy >> 16) & (ACCOUNTS as u64 - 1)) as usize;
            g_buy = g_buy.wrapping_add(2_654_435_761);
            let mut seller = ((g_sell >> 16) & (ACCOUNTS as u64 - 1)) as usize;
            g_sell = g_sell.wrapping_add(2_246_822_519);
            seller = (seller + (buyer == seller) as usize) & (ACCOUNTS - 1);
            let amount = (1 + ((g_amt >> 16) % 1_000_000)) as i64;
            g_amt = g_amt.wrapping_add(1_103_515_245);
            pending[buyer] -= amount;
            pending[seller] += amount;
        }

        post_batch(
            balances.iter_mut().zip(pending.iter_mut()),
            &mut settled_postings,
            &mut netted_volume,
        );
        start = end;
    }
    let h = balances
        .iter()
        .fold(H0, |h, &balance| mix(h, balance as u64));
    let ns = start_time.elapsed().as_nanos();
    println!(
        r#"{{"op":"settle","messages":{n},"postings":{settled_postings},"netted":{netted_volume},"checksum":{h},"work":{n},"kernel_ns":{ns}}}"#
    );
}

const S2_FEE: usize = ACCOUNTS - 1;
const S2_USERS: u64 = S2_FEE as u64;
const S2_INITIAL: i64 = 1_000_000;

#[derive(Clone, Copy)]
struct S2Account {
    bal: i64,
    pend: i64,
}

fn run_settle2(n: usize) {
    let start_time = Instant::now();
    let mut accts = [S2Account {
        bal: S2_INITIAL,
        pend: 0,
    }; ACCOUNTS];
    let mut seen: Vec<u8> = vec![0u8; n];
    let mut accepted: u64 = 0;
    let mut rejected: u64 = 0;
    let mut duplicates: u64 = 0;
    let mut insufficient: u64 = 0;
    let mut selfx: u64 = 0;
    let mut postings: u64 = 0;
    let mut netted: u64 = 0;

    let mut g_buy: u64 = 17;
    let mut g_sell: u64 = 37;
    let mut g_amt: u64 = 12_345;
    let mut r23: u32 = 0;

    let mut start = 0usize;
    while start < n {
        let end = (start + BATCH).min(n);
        for idx in start..end {
            let buyer_raw = g_buy;
            g_buy = g_buy.wrapping_add(2_654_435_761);
            let seller_raw = g_sell;
            g_sell = g_sell.wrapping_add(2_246_822_519);
            let amount_raw = g_amt;
            g_amt = g_amt.wrapping_add(1_103_515_245);

            let is_dup = r23 == 22;
            r23 = if is_dup { 0 } else { r23 + 1 };
            let txn_id = if is_dup { idx - 1 } else { idx };
            if seen[txn_id] != 0 {
                duplicates += 1;
                rejected += 1;
                continue;
            }
            seen[txn_id] = 1;
            let buyer = ((buyer_raw >> 16) % S2_USERS) as usize;
            let seller = ((seller_raw >> 16) % S2_USERS) as usize;
            let amount = (1 + ((amount_raw >> 16) % 1_000_000)) as i64;
            if buyer == seller {
                selfx += 1;
                rejected += 1;
                continue;
            }
            let fee = amount / 1000;
            let total = amount + fee;
            let available = accts[buyer].bal + accts[buyer].pend;
            let ok = available >= total;
            let mask = 0i64.wrapping_sub(ok as i64);
            accts[buyer].pend -= total & mask;
            accts[seller].pend += amount & mask;
            accts[S2_FEE].pend += fee & mask;
            accepted += ok as u64;
            let no = !ok as u64;
            insufficient += no;
            rejected += no;
        }
        post_batch(
            accts.iter_mut().map(|acct| (&mut acct.bal, &mut acct.pend)),
            &mut postings,
            &mut netted,
        );
        start = end;
    }
    let h = accts.iter().fold(H0, |h, acct| mix(h, acct.bal as u64));
    let ns = start_time.elapsed().as_nanos();
    println!(
        r#"{{"op":"settle2","messages":{n},"accepted":{accepted},"rejected":{rejected},"duplicates":{duplicates},"insufficient":{insufficient},"self":{selfx},"postings":{postings},"netted":{netted},"checksum":{h},"work":{n},"kernel_ns":{ns}}}"#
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
        "settle" => run_settle(n),
        "settle2" => run_settle2(n),
        _ => process::exit(2),
    }
}
