use itertools::Itertools;
use std::cmp::Ordering;
use std::convert::TryInto;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

const SEED: u64 = 0x4c49_5354;
const N: usize = 262_144;
const Q: usize = 131_072;
const SKEW_BATCH_LEN: usize = 524_288;
const SKEW_BATCHES: usize = 4;
const BOUNDARY_COUNT: usize = 256;

const DEFAULT_THRESHOLD: i32 = -25_000;
const DEFAULT_MASK: u32 = 3;
const DEFAULT_DELTA: u64 = 17;
const WEIGHT_STEP: i32 = 1;
const FLAG_TOGGLE: u32 = 0x4000_0000;
const BUCKET_MASK: u32 = 0xffff_ffff;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Rec {
    key: u64,
    bucket: u32,
    weight: i32,
    flags: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Query {
    key: u64,
    bucket: u32,
    weight: i32,
}

struct BoundaryCase {
    threshold: i32,
    mask: u32,
    delta: u64,
    target: Query,
    recs: Vec<Rec>,
}

#[derive(Clone)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

#[inline(always)]
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline(always)]
fn put_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline(always)]
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[inline(always)]
fn put_rec(out: &mut Vec<u8>, r: Rec) {
    put_u64(out, r.key);
    put_u32(out, r.bucket);
    put_i32(out, r.weight);
    put_u32(out, r.flags);
}

#[inline(always)]
fn put_query(out: &mut Vec<u8>, q: Query) {
    put_u64(out, q.key);
    put_u32(out, q.bucket);
    put_i32(out, q.weight);
}

fn read_u32(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(raw[at..at + 4].try_into().unwrap())
}

fn read_i32(raw: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(raw[at..at + 4].try_into().unwrap())
}

fn read_u64(raw: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(raw[at..at + 8].try_into().unwrap())
}

fn decode_records(raw: &[u8]) -> Vec<Rec> {
    assert_eq!(raw.len() % 20, 0);
    let mut out = Vec::with_capacity(raw.len() / 20);
    let mut at = 0;
    while at < raw.len() {
        out.push(Rec {
            key: read_u64(raw, at),
            bucket: read_u32(raw, at + 8),
            weight: read_i32(raw, at + 12),
            flags: read_u32(raw, at + 16),
        });
        at += 20;
    }
    out
}

fn decode_queries(raw: &[u8]) -> Vec<Query> {
    assert_eq!(raw.len() % 16, 0);
    let mut out = Vec::with_capacity(raw.len() / 16);
    let mut at = 0;
    while at < raw.len() {
        out.push(Query {
            key: read_u64(raw, at),
            bucket: read_u32(raw, at + 8),
            weight: read_i32(raw, at + 12),
        });
        at += 16;
    }
    out
}

fn decode_skew(raw: &[u8]) -> Vec<Vec<Rec>> {
    assert_eq!(raw.len(), SKEW_BATCHES * SKEW_BATCH_LEN * 20);
    let batch_bytes = SKEW_BATCH_LEN * 20;
    (0..SKEW_BATCHES)
        .map(|b| decode_records(&raw[b * batch_bytes..(b + 1) * batch_bytes]))
        .collect()
}

fn decode_boundary(raw: &[u8]) -> Vec<BoundaryCase> {
    let count = read_u32(raw, 0) as usize;
    assert_eq!(count, BOUNDARY_COUNT);
    let mut at = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let rec_count = read_u32(raw, at) as usize;
        let threshold = read_i32(raw, at + 4);
        let mask = read_u32(raw, at + 8);
        let delta = read_u64(raw, at + 12);
        let target = Query {
            key: read_u64(raw, at + 20),
            bucket: read_u32(raw, at + 28),
            weight: read_i32(raw, at + 32),
        };
        at += 36;
        let mut recs = Vec::with_capacity(rec_count);
        for _ in 0..rec_count {
            recs.push(Rec {
                key: read_u64(raw, at),
                bucket: read_u32(raw, at + 8),
                weight: read_i32(raw, at + 12),
                flags: read_u32(raw, at + 16),
            });
            at += 20;
        }
        out.push(BoundaryCase {
            threshold,
            mask,
            delta,
            target,
            recs,
        });
    }
    assert_eq!(at, raw.len());
    out
}

#[inline(always)]
fn compare_rec(a: Rec, b: Rec, weight_shift: i32) -> Ordering {
    let aw = a.weight.wrapping_sub(weight_shift);
    let bw = b.weight.wrapping_sub(weight_shift);
    bw.cmp(&aw)
        .then_with(|| a.key.cmp(&b.key))
        .then_with(|| a.bucket.cmp(&b.bucket))
        .then_with(|| a.flags.cmp(&b.flags))
}

#[inline(always)]
fn same_rec(a: Rec, b: Rec, bucket_mask: u32) -> bool {
    (a.bucket & bucket_mask) == (b.bucket & bucket_mask) && a.key == b.key
}

#[inline(always)]
fn compare_rec_query(r: Rec, q: Query) -> Ordering {
    q.weight
        .cmp(&r.weight)
        .then_with(|| r.key.cmp(&q.key))
        .then_with(|| r.bucket.cmp(&q.bucket))
}

#[inline(always)]
fn rec_before_query(r: Rec, q: Query) -> bool {
    compare_rec_query(r, q) == Ordering::Less
}

#[inline(always)]
fn rec_mix(r: Rec) -> u64 {
    let sign = if r.weight < 0 { 1u64 << 63 } else { 0u64 };
    r.key
        .wrapping_add((r.bucket as u64) << 17)
        ^ (r.flags as u64)
        ^ ((r.weight.unsigned_abs() as u64) << 33)
        ^ sign
}

fn project_into(
    out: &mut Vec<Rec>,
    xs: &[Rec],
    threshold: i32,
    mask: u32,
    delta: u64,
    weight_step: i32,
    flag_toggle: u32,
) {
    out.clear();
    out.extend(
        xs.iter()
            .filter_map(|&r| {
                if r.weight > threshold && (r.flags & mask) != 0 {
                    Some(Rec {
                        key: r.key.wrapping_add(delta),
                        bucket: r.bucket,
                        weight: r.weight,
                        flags: r.flags,
                    })
                } else {
                    None
                }
            })
            .map(|r| Rec {
                key: r.key,
                bucket: r.bucket,
                weight: r.weight.wrapping_add(weight_step),
                flags: r.flags ^ flag_toggle,
            }),
    );
}

fn compact_into(out: &mut Vec<Rec>, projected: &[Rec], weight_shift: i32, bucket_mask: u32) {
    out.clear();
    out.extend(
        projected
            .iter()
            .copied()
            .sorted_by(|a, b| compare_rec(*a, *b, weight_shift))
            .dedup_by(|a, b| same_rec(*a, *b, bucket_mask)),
    );
}

fn query_one(table: &[Rec], q: Query) -> (u64, u64, u64, u64, u64) {
    let bs_word = match table.binary_search_by(|&item| compare_rec_query(item, q)) {
        Ok(i) => i as u64,
        Err(i) => !(i as u64),
    };
    let pp = table.partition_point(|&item| rec_before_query(item, q));
    let lo = pp.saturating_sub(16);
    let hi = (lo + 32).min(table.len());
    let win = &table[lo..hi];
    let pos_word = win
        .iter()
        .find_position(|r| r.key == q.key && r.bucket == q.bucket)
        .map(|(i, _)| i as u64)
        .unwrap_or(u64::MAX);
    let found_word = win
        .iter()
        .find(|r| r.weight == q.weight && r.bucket == q.bucket)
        .map(|r| r.key)
        .unwrap_or(u64::MAX);
    let alt_bucket = (q.bucket + 1) & 0x3ff;
    let has_alt = win.iter().any(|r| r.bucket == alt_bucket);
    let floor_weight = q.weight.wrapping_sub(5_000);
    let all_above = win.iter().all(|r| r.weight >= floor_weight);
    let flags_word = (if has_alt { 1u64 } else { 0u64 }) | (if all_above { 2u64 } else { 0u64 });
    (bs_word, pp as u64, pos_word, found_word, flags_word)
}

fn table_mix(xs: &[Rec]) -> u64 {
    let n = xs.len();
    if n == 0 {
        return 0;
    }
    (n as u64)
        .wrapping_add(rec_mix(xs[0]))
        .wrapping_add(rec_mix(xs[n / 2]).rotate_left(7))
        .wrapping_add(rec_mix(xs[n - 1]).rotate_left(13))
}

fn generate(root: &Path) {
    fs::create_dir_all(root).unwrap();
    let mut rng = SplitMix64(SEED);

    let mut rs: Vec<Rec> = Vec::with_capacity(N);
    for i in 0..N {
        if i > 16 && (rng.next() & 7) == 0 {
            let src = (rng.next() as usize) % i;
            let base = rs[src];
            rs.push(Rec {
                key: base.key,
                bucket: base.bucket,
                weight: base.weight,
                flags: (rng.next() as u32) | 1,
            });
        } else {
            let key = rng.next();
            let bucket = (rng.next() as u32) & 0x3ff;
            let weight = ((rng.next() % 200_001) as i32) - 100_000;
            let flags = rng.next() as u32;
            rs.push(Rec {
                key,
                bucket,
                weight,
                flags,
            });
        }
    }

    let mut projected = Vec::with_capacity(N);
    project_into(
        &mut projected,
        &rs,
        DEFAULT_THRESHOLD,
        DEFAULT_MASK,
        DEFAULT_DELTA,
        WEIGHT_STEP,
        FLAG_TOGGLE,
    );
    let mut table = Vec::with_capacity(projected.len());
    compact_into(&mut table, &projected, 0, BUCKET_MASK);

    let mut qs = Vec::with_capacity(Q);
    for i in 0..Q {
        let mode = i % 20;
        let q = if mode < 10 {
            let r = table[(rng.next() as usize) % table.len()];
            Query {
                key: r.key,
                bucket: r.bucket,
                weight: r.weight,
            }
        } else if mode < 15 {
            let r = table[(rng.next() as usize) % table.len()];
            Query {
                key: r.key ^ 1,
                bucket: r.bucket,
                weight: r.weight,
            }
        } else if mode < 18 {
            Query {
                key: rng.next(),
                bucket: (rng.next() as u32) & 0x3ff,
                weight: ((rng.next() % 200_001) as i32) - 100_000,
            }
        } else {
            Query {
                key: rng.next(),
                bucket: (rng.next() as u32) & 0x3ff,
                weight: if mode == 18 { 200_000 } else { -200_000 },
            }
        };
        qs.push(q);
    }

    let mut rec_bytes = Vec::with_capacity(N * 20);
    for &r in &rs {
        put_rec(&mut rec_bytes, r);
    }
    let mut query_bytes = Vec::with_capacity(Q * 16);
    for &q in &qs {
        put_query(&mut query_bytes, q);
    }

    let mut skew_bytes = Vec::with_capacity(SKEW_BATCHES * SKEW_BATCH_LEN * 20);
    // Batch 0: all-equal keys with varied weights and buckets
    for _ in 0..SKEW_BATCH_LEN {
        let r = Rec {
            key: 0x1122_3344_5566_7788,
            bucket: (rng.next() as u32) & 63,
            weight: ((rng.next() % 100_001) as i32) - 50_000,
            flags: (rng.next() as u32) | 1,
        };
        put_rec(&mut skew_bytes, r);
    }
    // Batch 1: reverse-sorted runs
    for i in 0..SKEW_BATCH_LEN {
        let r = Rec {
            key: (SKEW_BATCH_LEN - i) as u64,
            bucket: (i as u32) & 255,
            weight: -10_000 + ((i / 8) as i32),
            flags: 1,
        };
        put_rec(&mut skew_bytes, r);
    }
    // Batch 2: pipe-organ runs
    let half = SKEW_BATCH_LEN / 2;
    for i in 0..SKEW_BATCH_LEN {
        let ramp = if i < half { i } else { SKEW_BATCH_LEN - i };
        let r = Rec {
            key: rng.next() & 0xffff,
            bucket: (rng.next() as u32) & 511,
            weight: -10_000 + ((ramp / 4) as i32),
            flags: 1 | ((rng.next() as u32) << 2),
        };
        put_rec(&mut skew_bytes, r);
    }
    // Batch 3: 95%-filtered sparse predicates
    for _ in 0..SKEW_BATCH_LEN {
        let keep = (rng.next() % 20) == 0;
        let r = Rec {
            key: rng.next(),
            bucket: (rng.next() as u32) & 0x3ff,
            weight: if keep {
                (rng.next() % 50_000) as i32
            } else {
                -50_000
            },
            flags: 1 | ((rng.next() as u32) << 2),
        };
        put_rec(&mut skew_bytes, r);
    }

    let mut boundary_bytes = Vec::with_capacity(96 * 1024);
    put_u32(&mut boundary_bytes, BOUNDARY_COUNT as u32);
    for case in 0..BOUNDARY_COUNT {
        let kind = case % 8;
        let mut recs: Vec<Rec> = Vec::new();
        let threshold = DEFAULT_THRESHOLD;
        let mask = DEFAULT_MASK;
        let delta = DEFAULT_DELTA + (case as u64);
        let target: Query;
        match kind {
            0 => {
                target = Query {
                    key: 42,
                    bucket: 0,
                    weight: 100,
                };
            }
            1 => {
                let r = Rec {
                    key: 1000 + case as u64,
                    bucket: (case as u32) & 15,
                    weight: 500,
                    flags: 1,
                };
                recs.push(r);
                target = Query {
                    key: r.key.wrapping_add(delta),
                    bucket: r.bucket,
                    weight: r.weight.wrapping_add(WEIGHT_STEP),
                };
            }
            2 => {
                let r = Rec {
                    key: 2000 + case as u64,
                    bucket: 3,
                    weight: 250,
                    flags: 2,
                };
                recs.push(r);
                target = Query {
                    key: r.key.wrapping_add(delta),
                    bucket: 3,
                    weight: if case % 16 == 2 { 10_000 } else { -10_000 },
                };
            }
            3 => {
                let len = 8 + (case % 17);
                for j in 0..len {
                    recs.push(Rec {
                        key: rng.next(),
                        bucket: (j as u32) & 7,
                        weight: if j % 2 == 0 { -40_000 } else { 100 },
                        flags: if j % 2 == 0 { 1 } else { 4 },
                    });
                }
                target = Query {
                    key: 0,
                    bucket: 0,
                    weight: 0,
                };
            }
            4 => {
                let len = 10 + (case % 15);
                for j in 0..len {
                    recs.push(Rec {
                        key: (j as u64) * 37 + 11,
                        bucket: (j as u32) & 7,
                        weight: 1000 - (j as i32) * 10,
                        flags: 1,
                    });
                }
                // Introduce an inversion so is_sorted_by returns false before sort.
                let inv = (case / 8) % (len - 1);
                recs.swap(inv, inv + 1);
                let pick = recs[len / 2];
                target = Query {
                    key: pick.key.wrapping_add(delta),
                    bucket: pick.bucket,
                    weight: pick.weight.wrapping_add(WEIGHT_STEP),
                };
            }
            5 => {
                let len = 8 + (case % 13);
                for j in 0..len {
                    let g = j / 2;
                    recs.push(Rec {
                        key: 500 + g as u64,
                        bucket: (g as u32) & 3,
                        weight: 2000 - (g as i32) * 5,
                        flags: 1 + (j as u32),
                    });
                }
                target = Query {
                    key: (500 + (len / 4) as u64).wrapping_add(delta),
                    bucket: ((len / 4) as u32) & 3,
                    weight: (2000 - ((len / 4) as i32) * 5).wrapping_add(WEIGHT_STEP),
                };
            }
            6 => {
                let len = 4 + (case % 15);
                for j in 0..len {
                    recs.push(Rec {
                        key: 7777,
                        bucket: 9,
                        weight: 333,
                        flags: 1 + ((j as u32) << 2),
                    });
                }
                target = Query {
                    key: 7777u64.wrapping_add(delta),
                    bucket: 9,
                    weight: 333 + WEIGHT_STEP,
                };
            }
            _ => {
                let len = 15 + ((case / 8) % 4);
                for j in 0..len {
                    recs.push(Rec {
                        key: rng.next() & 0xfff,
                        bucket: (j as u32) & 15,
                        weight: -100 + (j as i32) * 13,
                        flags: 3,
                    });
                }
                target = Query {
                    key: 0xffff_ffff,
                    bucket: 99,
                    weight: if (case / 8) % 2 == 0 { 999_999 } else { -999_999 },
                };
            }
        }
        put_u32(&mut boundary_bytes, recs.len() as u32);
        put_i32(&mut boundary_bytes, threshold);
        put_u32(&mut boundary_bytes, mask);
        put_u64(&mut boundary_bytes, delta);
        put_query(&mut boundary_bytes, target);
        for &r in &recs {
            put_rec(&mut boundary_bytes, r);
        }
    }

    fs::write(root.join("records.bin"), &rec_bytes).unwrap();
    fs::write(root.join("queries.bin"), &query_bytes).unwrap();
    fs::write(root.join("skew.bin"), &skew_bytes).unwrap();
    fs::write(root.join("boundary.bin"), &boundary_bytes).unwrap();
}

fn check(root: &Path) {
    let rs = decode_records(&fs::read(root.join("records.bin")).unwrap());
    let qs = decode_queries(&fs::read(root.join("queries.bin")).unwrap());
    let skew = decode_skew(&fs::read(root.join("skew.bin")).unwrap());
    let cases = decode_boundary(&fs::read(root.join("boundary.bin")).unwrap());
    assert_eq!(rs.len(), N);
    assert_eq!(qs.len(), Q);
    assert_eq!(skew.len(), SKEW_BATCHES);
    assert_eq!(cases.len(), BOUNDARY_COUNT);

    let mut projected = Vec::with_capacity(N);
    project_into(
        &mut projected,
        &rs,
        DEFAULT_THRESHOLD,
        DEFAULT_MASK,
        DEFAULT_DELTA,
        WEIGHT_STEP,
        FLAG_TOGGLE,
    );
    let mut table = Vec::with_capacity(projected.len());
    compact_into(&mut table, &projected, 0, BUCKET_MASK);
    assert!(table
        .is_sorted_by(|a, b| compare_rec(*a, *b, 0) != Ordering::Greater));

    let mut pipeline_out = Vec::with_capacity(table.len() * 20);
    for &r in &table {
        put_rec(&mut pipeline_out, r);
    }

    let mut query_out = Vec::with_capacity(Q * 40);
    for &q in &qs {
        let (bs, pp, pos, found, flags) = query_one(&table, q);
        put_u64(&mut query_out, bs);
        put_u64(&mut query_out, pp);
        put_u64(&mut query_out, pos);
        put_u64(&mut query_out, found);
        put_u64(&mut query_out, flags);
    }

    let mut skew_out = Vec::with_capacity(16 * 1024 * 1024);
    let mut s_proj = Vec::with_capacity(SKEW_BATCH_LEN);
    let mut s_comp = Vec::with_capacity(SKEW_BATCH_LEN);
    for batch in &skew {
        project_into(
            &mut s_proj,
            batch,
            DEFAULT_THRESHOLD,
            DEFAULT_MASK,
            DEFAULT_DELTA,
            WEIGHT_STEP,
            FLAG_TOGGLE,
        );
        compact_into(&mut s_comp, &s_proj, 0, BUCKET_MASK);
        let sorted = s_comp.is_sorted_by(|a, b| compare_rec(*a, *b, 0) != Ordering::Greater);
        skew_out.push(u8::from(sorted));
        put_u32(&mut skew_out, s_comp.len() as u32);
        for &r in &s_comp {
            put_rec(&mut skew_out, r);
        }
    }

    let mut boundary_out = Vec::with_capacity(128 * 1024);
    let mut b_proj = Vec::with_capacity(32);
    let mut b_comp = Vec::with_capacity(32);
    for c in &cases {
        let before_sorted = c
            .recs
            .is_sorted_by(|a, b| compare_rec(*a, *b, 0) != Ordering::Greater);
        project_into(
            &mut b_proj,
            &c.recs,
            c.threshold,
            c.mask,
            c.delta,
            WEIGHT_STEP,
            FLAG_TOGGLE,
        );
        compact_into(&mut b_comp, &b_proj, 0, BUCKET_MASK);
        let after_sorted = b_comp
            .is_sorted_by(|a, b| compare_rec(*a, *b, 0) != Ordering::Greater);
        let (bs, pp, pos, found, flags) = query_one(&b_comp, c.target);
        boundary_out.push(u8::from(before_sorted));
        boundary_out.push(u8::from(after_sorted));
        put_u32(&mut boundary_out, b_comp.len() as u32);
        for &r in &b_comp {
            put_rec(&mut boundary_out, r);
        }
        put_u64(&mut boundary_out, bs);
        put_u64(&mut boundary_out, pp);
        put_u64(&mut boundary_out, pos);
        put_u64(&mut boundary_out, found);
        put_u64(&mut boundary_out, flags);
    }

    fs::write(root.join("peer.pipeline"), &pipeline_out).unwrap();
    fs::write(root.join("peer.queries"), &query_out).unwrap();
    fs::write(root.join("peer.skew"), &skew_out).unwrap();
    fs::write(root.join("peer.boundary"), &boundary_out).unwrap();
}

fn perf_ctl(dir: Option<&Path>, command: &[u8]) {
    let Some(dir) = dir else { return };
    fs::write(dir.join("perf.ctl"), command).unwrap();
    let mut got = [0u8; 5];
    fs::File::open(dir.join("perf.ack"))
        .unwrap()
        .read_exact(&mut got)
        .unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn run(root: &Path, row: &str, dir: Option<&Path>) {
    let (units, checksum, ns) = match row {
        "projection" => {
            let rs = decode_records(&fs::read(root.join("records.bin")).unwrap());
            let mut out = Vec::with_capacity(rs.len());
            let rounds = 16u64;
            let mut checksum = 0u64;
            perf_ctl(dir, b"enable\n");
            let start = Instant::now();
            for r in 0..rounds {
                project_into(
                    &mut out,
                    &rs,
                    DEFAULT_THRESHOLD,
                    DEFAULT_MASK,
                    DEFAULT_DELTA.wrapping_add(r),
                    WEIGHT_STEP,
                    FLAG_TOGGLE,
                );
                checksum = checksum.wrapping_add(table_mix(&out));
            }
            let ns = start.elapsed().as_nanos() as u64;
            perf_ctl(dir, b"disable\n");
            ((rs.len() as u64) * rounds, checksum, ns)
        }
        "compact" => {
            let rs = decode_records(&fs::read(root.join("records.bin")).unwrap());
            let mut projected = Vec::with_capacity(rs.len());
            project_into(
                &mut projected,
                &rs,
                DEFAULT_THRESHOLD,
                DEFAULT_MASK,
                DEFAULT_DELTA,
                WEIGHT_STEP,
                FLAG_TOGGLE,
            );
            let mut out = Vec::with_capacity(projected.len());
            let rounds = 4u64;
            let mut checksum = 0u64;
            perf_ctl(dir, b"enable\n");
            let start = Instant::now();
            for r in 0..rounds {
                compact_into(&mut out, &projected, r as i32, BUCKET_MASK);
                checksum = checksum.wrapping_add(table_mix(&out));
            }
            let ns = start.elapsed().as_nanos() as u64;
            perf_ctl(dir, b"disable\n");
            ((projected.len() as u64) * rounds, checksum, ns)
        }
        "skew" => {
            let batches = decode_skew(&fs::read(root.join("skew.bin")).unwrap());
            let mut proj = Vec::with_capacity(SKEW_BATCH_LEN);
            let mut comp = Vec::with_capacity(SKEW_BATCH_LEN);
            let mut checksum = 0u64;
            let mut units = 0u64;
            perf_ctl(dir, b"enable\n");
            let start = Instant::now();
            for (idx, batch) in batches.iter().enumerate() {
                project_into(
                    &mut proj,
                    batch,
                    DEFAULT_THRESHOLD,
                    DEFAULT_MASK,
                    DEFAULT_DELTA.wrapping_add(idx as u64),
                    WEIGHT_STEP,
                    FLAG_TOGGLE,
                );
                compact_into(&mut comp, &proj, idx as i32, BUCKET_MASK);
                let sorted =
                    comp.is_sorted_by(|a, b| compare_rec(*a, *b, idx as i32) != Ordering::Greater);
                units += batch.len() as u64;
                checksum = checksum
                    .wrapping_add(table_mix(&comp))
                    .wrapping_add(u64::from(sorted));
            }
            let ns = start.elapsed().as_nanos() as u64;
            perf_ctl(dir, b"disable\n");
            (units, checksum, ns)
        }
        "queries" => {
            let rs = decode_records(&fs::read(root.join("records.bin")).unwrap());
            let qs = decode_queries(&fs::read(root.join("queries.bin")).unwrap());
            let mut projected = Vec::with_capacity(rs.len());
            project_into(
                &mut projected,
                &rs,
                DEFAULT_THRESHOLD,
                DEFAULT_MASK,
                DEFAULT_DELTA,
                WEIGHT_STEP,
                FLAG_TOGGLE,
            );
            let mut table = Vec::with_capacity(projected.len());
            compact_into(&mut table, &projected, 0, BUCKET_MASK);
            let rounds = 2u64;
            let mut checksum = 0u64;
            perf_ctl(dir, b"enable\n");
            let start = Instant::now();
            for _ in 0..rounds {
                for &q in &qs {
                    let (bs, pp, pos, found, flags) = query_one(&table, q);
                    let mix = bs ^ (pp << 3) ^ (pos << 7) ^ found ^ (flags << 11);
                    checksum = checksum.wrapping_add(mix);
                }
            }
            let ns = start.elapsed().as_nanos() as u64;
            perf_ctl(dir, b"disable\n");
            ((qs.len() as u64) * rounds, checksum, ns)
        }
        _ => panic!("unknown row {}", row),
    };
    println!(
        "{{\"op\":\"{row}\",\"units\":{units},\"checksum\":{checksum},\"kernel_ns\":{ns}}}"
    );
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().unwrap());
    let op = args.next().unwrap();
    match op.as_str() {
        "generate" => generate(&root),
        "check" => check(&root),
        row => {
            let dir = args.next().map(PathBuf::from);
            let active = dir.filter(|d| d.join("perf.ctl").exists());
            run(&root, row, active.as_deref());
        }
    }
}
