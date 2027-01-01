// Adapted from mazshakibaii/modern-systems-benchmark, tradebench/rust/src/main_atomic.rs.
// Copyright (c) 2026 mazshakibaii. MIT license in LICENSE.
#![forbid(unsafe_code)]

use std::env;
use std::process;
use std::time::Instant;

const P: u64 = 1_099_511_628_211;
const H0: u64 = 14_695_981_039_346_656_037;

const SYMBOLS: usize = 8;
const LEVELS: usize = 256;
const USERS: usize = 255;
const ACCOUNTS: usize = 256;
const FEE: usize = 255;
const MAX_QTY: u64 = 1000;
const FEE_DIV: u64 = 1000;
const TOTAL_LEVELS: usize = SYMBOLS * LEVELS;
const INITIAL_CASH: i64 = 1_000_000_000;
const INITIAL_POS: i64 = 1_000_000;

#[inline(always)]
fn mix(h: u64, x: u64) -> u64 {
    (h ^ x).wrapping_mul(P)
}

#[inline(always)]
fn price_of(sym: usize, level: usize) -> u64 {
    100_000 + sym as u64 * 10_000 + level as u64
}

#[inline(always)]
fn encode_meta(sym: usize, side: u8, level: usize, acct: usize) -> u32 {
    sym as u32 | ((side as u32) << 3) | ((level as u32) << 4) | ((acct as u32) << 12)
}

#[inline(always)]
fn set_bit(bits: &mut [u64; 32], sym: usize, level: usize) {
    bits[sym * 4 + (level >> 6)] |= 1u64 << (level & 63);
}

#[inline(always)]
fn clear_bit(bits: &mut [u64; 32], sym: usize, level: usize) {
    bits[sym * 4 + (level >> 6)] &= !(1u64 << (level & 63));
}

#[inline(always)]
fn next_ask_level(bits: &[u64; 32], sym: usize, level: i32) -> i32 {
    let base = sym * 4;
    let start = level + 1;
    if start >= LEVELS as i32 {
        return LEVELS as i32;
    }
    let start = start as usize;
    let mut wi = start >> 6;
    let mask = !((1u64 << (start & 63)) - 1);
    let mut word = bits[base + wi] & mask;
    loop {
        if word != 0 {
            return ((wi << 6) + word.trailing_zeros() as usize) as i32;
        }
        wi += 1;
        if wi >= 4 {
            return LEVELS as i32;
        }
        word = bits[base + wi];
    }
}

#[inline(always)]
fn next_bid_level(bits: &[u64; 32], sym: usize, level: i32) -> i32 {
    let base = sym * 4;
    let start = level - 1;
    if start < 0 {
        return -1;
    }
    let start = start as usize;
    let mut wi = (start >> 6) as isize;
    let nbits = (start & 63) + 1;
    let mask = if nbits == 64 {
        u64::MAX
    } else {
        (1u64 << nbits) - 1
    };
    let mut word = bits[base + wi as usize] & mask;
    loop {
        if word != 0 {
            let hi = 63 - word.leading_zeros() as usize;
            return ((wi as usize) << 6) as i32 + hi as i32;
        }
        wi -= 1;
        if wi < 0 {
            return -1;
        }
        word = bits[base + wi as usize];
    }
}

struct AtomicVenue {
    ometa: Vec<u32>,
    oqty: Vec<u32>,
    ohold: Vec<u64>,
    oprev: Vec<i32>,
    onext: Vec<i32>,
    oactive: Vec<u8>,

    bid_head: [i32; TOTAL_LEVELS],
    bid_tail: [i32; TOTAL_LEVELS],
    ask_head: [i32; TOTAL_LEVELS],
    ask_tail: [i32; TOTAL_LEVELS],
    bid_bits: [u64; 32],
    ask_bits: [u64; 32],
    best_bid: [i32; SYMBOLS],
    best_ask: [i32; SYMBOLS],

    cash: [i64; ACCOUNTS],
    cash_hold: [i64; ACCOUNTS],
    pos: [i64; ACCOUNTS * SYMBOLS],
    pos_hold: [i64; ACCOUNTS * SYMBOLS],

    accepted: u64,
    rejected: u64,
    fills: u64,
    cancelled: u64,
    replaced: u64,
    stp: u64,
    volume: u64,
    notional: u64,
    fees: u64,
    h: u64,
    md: u64,
}

impl AtomicVenue {
    #[inline(always)]
    fn remove_book(&mut self, j: usize) {
        let meta = self.ometa[j];
        let sym = (meta & 7) as usize;
        let side = ((meta >> 3) & 1) as u8;
        let level = ((meta >> 4) & 255) as usize;
        let idx = sym * LEVELS + level;
        let p = self.oprev[j];
        let q = self.onext[j];
        if side == 0 {
            if p == -1 {
                self.bid_head[idx] = q;
            } else {
                self.onext[p as usize] = q;
            }
            if q == -1 {
                self.bid_tail[idx] = p;
            } else {
                self.oprev[q as usize] = p;
            }
            if self.bid_head[idx] == -1 {
                clear_bit(&mut self.bid_bits, sym, level);
                if self.best_bid[sym] == level as i32 {
                    self.best_bid[sym] = next_bid_level(&self.bid_bits, sym, level as i32);
                }
            }
        } else {
            if p == -1 {
                self.ask_head[idx] = q;
            } else {
                self.onext[p as usize] = q;
            }
            if q == -1 {
                self.ask_tail[idx] = p;
            } else {
                self.oprev[q as usize] = p;
            }
            if self.ask_head[idx] == -1 {
                clear_bit(&mut self.ask_bits, sym, level);
                if self.best_ask[sym] == level as i32 {
                    self.best_ask[sym] = next_ask_level(&self.ask_bits, sym, level as i32);
                }
            }
        }
        self.oactive[j] = 0;
    }

    #[inline(always)]
    fn rest_order(&mut self, j: usize, sym: usize, side: u8, level: usize, qty: u32) {
        let idx = sym * LEVELS + level;
        self.oqty[j] = qty;
        self.oactive[j] = 1;
        if side == 0 {
            let prev = self.bid_tail[idx];
            self.oprev[j] = prev;
            self.onext[j] = -1;
            if prev == -1 {
                self.bid_head[idx] = j as i32;
            } else {
                self.onext[prev as usize] = j as i32;
            }
            self.bid_tail[idx] = j as i32;
            set_bit(&mut self.bid_bits, sym, level);
            if level as i32 > self.best_bid[sym] {
                self.best_bid[sym] = level as i32;
            }
        } else {
            let prev = self.ask_tail[idx];
            self.oprev[j] = prev;
            self.onext[j] = -1;
            if prev == -1 {
                self.ask_head[idx] = j as i32;
            } else {
                self.onext[prev as usize] = j as i32;
            }
            self.ask_tail[idx] = j as i32;
            set_bit(&mut self.ask_bits, sym, level);
            if (level as i32) < self.best_ask[sym] {
                self.best_ask[sym] = level as i32;
            }
        }
    }

    #[inline(always)]
    fn release_hold(&mut self, j: usize) {
        let meta = self.ometa[j];
        let sym = (meta & 7) as usize;
        let side = ((meta >> 3) & 1) as u8;
        let acct = (meta >> 12) as usize;
        let q = self.oqty[j];
        if side == 0 {
            let hd = self.ohold[j];
            if hd != 0 {
                self.cash[acct] = self.cash[acct].wrapping_add(hd as i64);
                self.cash_hold[acct] = self.cash_hold[acct].wrapping_sub(hd as i64);
                self.ohold[j] = 0;
            }
        } else if q != 0 {
            let k = acct * SYMBOLS + sym;
            self.pos[k] = self.pos[k].wrapping_add(q as i64);
            self.pos_hold[k] = self.pos_hold[k].wrapping_sub(q as i64);
        }
        self.oqty[j] = 0;
    }

    #[inline(always)]
    fn reject(&mut self, reason: u64) {
        self.rejected += 1;
        self.h = mix(self.h, 1);
        self.h = mix(self.h, reason);
    }

    #[inline(always)]
    fn match_order(
        &mut self,
        in_id: usize,
        sym: usize,
        side: u8,
        acct: usize,
        limit_level: i32,
        mut qty: u32,
    ) -> u32 {
        while qty > 0 {
            let lvl: i32;
            let k: usize;
            if side == 0 {
                lvl = self.best_ask[sym];
                if lvl >= LEVELS as i32 || lvl > limit_level {
                    break;
                }
                let idx = sym * LEVELS + lvl as usize;
                k = self.ask_head[idx] as usize;
            } else {
                lvl = self.best_bid[sym];
                if lvl < 0 || lvl < limit_level {
                    break;
                }
                let idx = sym * LEVELS + lvl as usize;
                k = self.bid_head[idx] as usize;
            }
            let kmeta = self.ometa[k];
            let kside = ((kmeta >> 3) & 1) as u8;
            let kacct = (kmeta >> 12) as usize;
            if kacct == acct {
                let remk = self.oqty[k];
                self.release_hold(k);
                self.remove_book(k);
                self.stp += 1;
                self.h = mix(self.h, 7);
                self.h = mix(self.h, k as u64);
                self.h = mix(self.h, remk as u64);
                continue;
            }
            let kq = self.oqty[k];
            let fill = qty.min(kq);
            let tp = price_of(sym, lvl as usize);
            let nt = (fill as u64).wrapping_mul(tp);
            let fee = nt / FEE_DIV;
            let total = nt.wrapping_add(fee);
            let buyer: usize;
            let seller: usize;
            if side == 0 {
                buyer = acct;
                seller = kacct;
                self.ohold[in_id] = self.ohold[in_id].wrapping_sub(total);
            } else {
                buyer = kacct;
                seller = acct;
                self.ohold[k] = self.ohold[k].wrapping_sub(total);
            }
            self.cash_hold[buyer] = self.cash_hold[buyer].wrapping_sub(total as i64);
            self.cash[seller] = self.cash[seller].wrapping_add(nt as i64);
            self.cash[FEE] = self.cash[FEE].wrapping_add(fee as i64);
            self.fees = self.fees.wrapping_add(fee);
            let pidx_seller = seller * SYMBOLS + sym;
            let pidx_buyer = buyer * SYMBOLS + sym;
            self.pos_hold[pidx_seller] = self.pos_hold[pidx_seller].wrapping_sub(fill as i64);
            self.pos[pidx_buyer] = self.pos[pidx_buyer].wrapping_add(fill as i64);
            self.fills += 1;
            self.volume = self.volume.wrapping_add(fill as u64);
            self.notional = self.notional.wrapping_add(nt);
            self.h = mix(self.h, 8);
            self.h = mix(self.h, k as u64);
            self.h = mix(self.h, tp);
            self.h = mix(self.h, fill as u64);
            self.h = mix(self.h, nt);
            self.h = mix(self.h, fee);
            self.h = mix(self.h, buyer as u64);
            self.h = mix(self.h, seller as u64);
            qty -= fill;
            let newkq = kq - fill;
            self.oqty[k] = newkq;
            if newkq == 0 {
                if kside == 0 && self.ohold[k] != 0 {
                    let hd = self.ohold[k];
                    self.cash[kacct] = self.cash[kacct].wrapping_add(hd as i64);
                    self.cash_hold[kacct] = self.cash_hold[kacct].wrapping_sub(hd as i64);
                    self.ohold[k] = 0;
                }
                self.remove_book(k);
            }
        }
        self.oqty[in_id] = qty;
        qty
    }
}

fn run_atomic(n: usize) {
    let start_time = Instant::now();
    let mut v = AtomicVenue {
        ometa: vec![0u32; n],
        oqty: vec![0u32; n],
        ohold: vec![0u64; n],
        oprev: vec![-1i32; n],
        onext: vec![-1i32; n],
        oactive: vec![0u8; n],

        bid_head: [-1; TOTAL_LEVELS],
        bid_tail: [-1; TOTAL_LEVELS],
        ask_head: [-1; TOTAL_LEVELS],
        ask_tail: [-1; TOTAL_LEVELS],
        bid_bits: [0; 32],
        ask_bits: [0; 32],
        best_bid: [-1; SYMBOLS],
        best_ask: [LEVELS as i32; SYMBOLS],

        cash: [0; ACCOUNTS],
        cash_hold: [0; ACCOUNTS],
        pos: [0; ACCOUNTS * SYMBOLS],
        pos_hold: [0; ACCOUNTS * SYMBOLS],

        accepted: 0,
        rejected: 0,
        fills: 0,
        cancelled: 0,
        replaced: 0,
        stp: 0,
        volume: 0,
        notional: 0,
        fees: 0,
        h: H0,
        md: H0,
    };

    for a in 0..USERS {
        v.cash[a] = INITIAL_CASH;
        let base = a * SYMBOLS;
        for s in 0..SYMBOLS {
            v.pos[base + s] = INITIAL_POS;
        }
    }

    let mut g_h0: u64 = 1_013_904_223;
    let mut g_sym: u64 = 37;
    let mut g_level: u64 = 12_345;
    let mut g_acct: u64 = 17;
    let mut g_target: u64 = 1_013_904_223;

    for idx in 0..n {
        let i = idx as u64;
        let h0 = g_h0;
        g_h0 = g_h0.wrapping_add(2_654_435_761);
        let kind = (h0 >> 16) % 100;
        let sym = ((g_sym >> 16) & 7) as usize;
        g_sym = g_sym.wrapping_add(2_246_822_519);
        let side = (idx & 1) as u8;
        let qty = (1 + (h0 % MAX_QTY)) as u32;
        let level = ((g_level >> 16) & 255) as usize;
        g_level = g_level.wrapping_add(1_103_515_245);
        let acct = ((g_acct >> 16) % USERS as u64) as usize;
        g_acct = g_acct.wrapping_add(3_266_489_917);
        let target_hi = g_target >> 16;
        g_target = g_target.wrapping_add(1_664_525);

        if kind < 55 {
            // NEW_LIMIT
            let price = price_of(sym, level);
            if side == 0 {
                let qp = (qty as u64).wrapping_mul(price);
                let req = qp.wrapping_add(qp / FEE_DIV);
                if v.cash[acct] < req as i64 {
                    v.reject(5);
                } else {
                    v.cash[acct] = v.cash[acct].wrapping_sub(req as i64);
                    v.cash_hold[acct] = v.cash_hold[acct].wrapping_add(req as i64);
                    v.ohold[idx] = req;
                    v.ometa[idx] = encode_meta(sym, side, level, acct);
                    v.oqty[idx] = qty;
                    v.accepted += 1;
                    v.h = mix(v.h, 2);
                    v.h = mix(v.h, i);
                    v.h = mix(v.h, price);
                    v.h = mix(v.h, qty as u64);
                    v.h = mix(v.h, acct as u64);
                    v.h = mix(v.h, (sym * 2 + side as usize) as u64);
                    let rem = v.match_order(idx, sym, side, acct, level as i32, qty);
                    if rem > 0 {
                        v.rest_order(idx, sym, side, level, rem);
                    } else {
                        v.release_hold(idx);
                    }
                }
            } else {
                let pidx = acct * SYMBOLS + sym;
                if v.pos[pidx] < qty as i64 {
                    v.reject(5);
                } else {
                    v.pos[pidx] = v.pos[pidx].wrapping_sub(qty as i64);
                    v.pos_hold[pidx] = v.pos_hold[pidx].wrapping_add(qty as i64);
                    v.ohold[idx] = 0;
                    v.ometa[idx] = encode_meta(sym, side, level, acct);
                    v.oqty[idx] = qty;
                    v.accepted += 1;
                    v.h = mix(v.h, 2);
                    v.h = mix(v.h, i);
                    v.h = mix(v.h, price);
                    v.h = mix(v.h, qty as u64);
                    v.h = mix(v.h, acct as u64);
                    v.h = mix(v.h, (sym * 2 + side as usize) as u64);
                    let rem = v.match_order(idx, sym, side, acct, level as i32, qty);
                    if rem > 0 {
                        v.rest_order(idx, sym, side, level, rem);
                    } else {
                        v.release_hold(idx);
                    }
                }
            }
        } else if kind < 65 {
            // MARKET
            if side == 0 {
                let maxp = price_of(sym, LEVELS - 1);
                let qp = (qty as u64).wrapping_mul(maxp);
                let req = qp.wrapping_add(qp / FEE_DIV);
                if v.cash[acct] < req as i64 {
                    v.reject(5);
                } else {
                    v.cash[acct] = v.cash[acct].wrapping_sub(req as i64);
                    v.cash_hold[acct] = v.cash_hold[acct].wrapping_add(req as i64);
                    v.ohold[idx] = req;
                    v.ometa[idx] = encode_meta(sym, side, level, acct);
                    v.oqty[idx] = qty;
                    v.accepted += 1;
                    v.h = mix(v.h, 3);
                    v.h = mix(v.h, i);
                    v.h = mix(v.h, qty as u64);
                    v.h = mix(v.h, (sym * 2 + side as usize) as u64);
                    let rem = v.match_order(idx, sym, side, acct, LEVELS as i32, qty);
                    if rem > 0 {
                        v.h = mix(v.h, 9);
                        v.h = mix(v.h, i);
                        v.h = mix(v.h, rem as u64);
                    }
                    v.release_hold(idx);
                }
            } else {
                let pidx = acct * SYMBOLS + sym;
                if v.pos[pidx] < qty as i64 {
                    v.reject(5);
                } else {
                    v.pos[pidx] = v.pos[pidx].wrapping_sub(qty as i64);
                    v.pos_hold[pidx] = v.pos_hold[pidx].wrapping_add(qty as i64);
                    v.ohold[idx] = 0;
                    v.ometa[idx] = encode_meta(sym, side, level, acct);
                    v.oqty[idx] = qty;
                    v.accepted += 1;
                    v.h = mix(v.h, 3);
                    v.h = mix(v.h, i);
                    v.h = mix(v.h, qty as u64);
                    v.h = mix(v.h, (sym * 2 + side as usize) as u64);
                    let rem = v.match_order(idx, sym, side, acct, -1, qty);
                    if rem > 0 {
                        v.h = mix(v.h, 9);
                        v.h = mix(v.h, i);
                        v.h = mix(v.h, rem as u64);
                    }
                    v.release_hold(idx);
                }
            }
        } else if kind < 80 {
            // CANCEL
            let target: i64 = if idx > 0 { (target_hi % i) as i64 } else { -1 };
            if target < 0 || v.oactive[target as usize] == 0 {
                v.reject(2);
            } else {
                let k = target as usize;
                let oldq = v.oqty[k];
                let tmeta = v.ometa[k];
                let tsym = (tmeta & 7) as usize;
                let tlevel = ((tmeta >> 4) & 255) as usize;
                let olp = price_of(tsym, tlevel);
                v.release_hold(k);
                v.remove_book(k);
                v.cancelled += 1;
                v.h = mix(v.h, 6);
                v.h = mix(v.h, k as u64);
                v.h = mix(v.h, oldq as u64);
                v.h = mix(v.h, olp);
            }
        } else if kind < 90 {
            // REPLACE
            let target: i64 = if idx > 0 { (target_hi % i) as i64 } else { -1 };
            if target < 0 || v.oactive[target as usize] == 0 {
                v.reject(3);
            } else {
                let k = target as usize;
                let tmeta = v.ometa[k];
                let tsym = (tmeta & 7) as usize;
                let tside = ((tmeta >> 3) & 1) as u8;
                let tacct = (tmeta >> 12) as usize;
                let oldq = v.oqty[k];
                let oldhold = if tside == 0 { v.ohold[k] } else { 0 };
                let newp = price_of(tsym, level);
                let mut ok = true;
                let mut req = 0u64;
                if tside == 0 {
                    let qp = (qty as u64).wrapping_mul(newp);
                    req = qp.wrapping_add(qp / FEE_DIV);
                    if (v.cash[tacct] as u64).wrapping_add(oldhold) < req {
                        ok = false;
                    }
                } else {
                    let pidx = tacct * SYMBOLS + tsym;
                    if v.pos[pidx].wrapping_add(oldq as i64) < qty as i64 {
                        ok = false;
                    }
                }
                if !ok {
                    v.reject(4);
                } else {
                    v.release_hold(k);
                    v.remove_book(k);
                    if tside == 0 {
                        v.cash[tacct] = v.cash[tacct].wrapping_sub(req as i64);
                        v.cash_hold[tacct] = v.cash_hold[tacct].wrapping_add(req as i64);
                        v.ohold[k] = req;
                    } else {
                        let pidx = tacct * SYMBOLS + tsym;
                        v.pos[pidx] = v.pos[pidx].wrapping_sub(qty as i64);
                        v.pos_hold[pidx] = v.pos_hold[pidx].wrapping_add(qty as i64);
                        v.ohold[k] = 0;
                    }
                    v.ometa[k] = encode_meta(tsym, tside, level, tacct);
                    v.oqty[k] = qty;
                    v.replaced += 1;
                    v.h = mix(v.h, 5);
                    v.h = mix(v.h, k as u64);
                    v.h = mix(v.h, newp);
                    v.h = mix(v.h, qty as u64);
                    let rem = v.match_order(k, tsym, tside, tacct, level as i32, qty);
                    if rem > 0 {
                        v.rest_order(k, tsym, tside, level, rem);
                    } else {
                        v.release_hold(k);
                    }
                }
            }
        } else if kind < 95 {
            // IOC_LIMIT
            let price = price_of(sym, level);
            if side == 0 {
                let qp = (qty as u64).wrapping_mul(price);
                let req = qp.wrapping_add(qp / FEE_DIV);
                if v.cash[acct] < req as i64 {
                    v.reject(5);
                } else {
                    v.cash[acct] = v.cash[acct].wrapping_sub(req as i64);
                    v.cash_hold[acct] = v.cash_hold[acct].wrapping_add(req as i64);
                    v.ohold[idx] = req;
                    v.ometa[idx] = encode_meta(sym, side, level, acct);
                    v.oqty[idx] = qty;
                    v.accepted += 1;
                    v.h = mix(v.h, 4);
                    v.h = mix(v.h, i);
                    v.h = mix(v.h, price);
                    v.h = mix(v.h, qty as u64);
                    v.h = mix(v.h, acct as u64);
                    v.h = mix(v.h, (sym * 2 + side as usize) as u64);
                    let rem = v.match_order(idx, sym, side, acct, level as i32, qty);
                    if rem > 0 {
                        v.h = mix(v.h, 9);
                        v.h = mix(v.h, i);
                        v.h = mix(v.h, rem as u64);
                    }
                    v.release_hold(idx);
                }
            } else {
                let pidx = acct * SYMBOLS + sym;
                if v.pos[pidx] < qty as i64 {
                    v.reject(5);
                } else {
                    v.pos[pidx] = v.pos[pidx].wrapping_sub(qty as i64);
                    v.pos_hold[pidx] = v.pos_hold[pidx].wrapping_add(qty as i64);
                    v.ohold[idx] = 0;
                    v.ometa[idx] = encode_meta(sym, side, level, acct);
                    v.oqty[idx] = qty;
                    v.accepted += 1;
                    v.h = mix(v.h, 4);
                    v.h = mix(v.h, i);
                    v.h = mix(v.h, price);
                    v.h = mix(v.h, qty as u64);
                    v.h = mix(v.h, acct as u64);
                    v.h = mix(v.h, (sym * 2 + side as usize) as u64);
                    let rem = v.match_order(idx, sym, side, acct, level as i32, qty);
                    if rem > 0 {
                        v.h = mix(v.h, 9);
                        v.h = mix(v.h, i);
                        v.h = mix(v.h, rem as u64);
                    }
                    v.release_hold(idx);
                }
            }
        } else {
            // INVALID_NEW
            v.reject(1);
        }

        v.md = mix(v.md, sym as u64 + 1);
        v.md = mix(v.md, (v.best_bid[sym] + 1) as u64);
        v.md = mix(v.md, v.best_ask[sym] as u64);
    }

    let mut ledger = H0;
    for a in 0..ACCOUNTS {
        ledger = mix(ledger, v.cash[a] as u64);
        ledger = mix(ledger, v.cash_hold[a] as u64);
        let base = a * SYMBOLS;
        for s in 0..SYMBOLS {
            ledger = mix(ledger, v.pos[base + s] as u64);
            ledger = mix(ledger, v.pos_hold[base + s] as u64);
        }
    }

    let mut book = H0;
    for j in 0..n {
        if v.oactive[j] != 0 {
            book = mix(book, j as u64);
            book = mix(book, v.ometa[j] as u64);
            book = mix(book, v.oqty[j] as u64);
            book = mix(book, v.ohold[j]);
        }
    }

    let ns = start_time.elapsed().as_nanos();
    println!(
        concat!(
            r#"{{"op":"atomic","messages":{},"accepted":{},"rejected":{},"fills":{},"#,
            r#""cancelled":{},"replaced":{},"stp":{},"volume":{},"notional":{},"#,
            r#""fees":{},"md":{},"ledger":{},"book":{},"checksum":{},"work":{},"kernel_ns":{}}}"#,
        ),
        n,
        v.accepted,
        v.rejected,
        v.fills,
        v.cancelled,
        v.replaced,
        v.stp,
        v.volume,
        v.notional,
        v.fees,
        v.md,
        ledger,
        book,
        v.h,
        n,
        ns,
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
        "atomic" => run_atomic(n),
        _ => process::exit(2),
    }
}
