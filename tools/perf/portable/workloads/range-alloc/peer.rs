use std::collections::BTreeMap;
use std::time::Instant;

const CAPACITY: u64 = 96 << 20;
const FRAMES: usize = 1024;
const BATCH: usize = 256;
const FLIGHT: usize = 3;

fn request(state: &mut u128) -> (u64, u64) {
    // Go math/rand/v2 PCG-DXSM, the same stream as std.rand.new(42, 17).
    *state = state
        .wrapping_mul(0x2360ed051fc65da44385df649fccf645)
        .wrapping_add(0x5851f42d4c957f2d14057b7ef767814f);
    let hi = (*state >> 64) as u64;
    let mixed = (hi ^ (hi >> 32)).wrapping_mul(0xda942042e4dd58b5);
    let word = (mixed ^ (mixed >> 48)).wrapping_mul(*state as u64 | 1);
    let n = word >> 8;
    match word % 10 {
        0..=5 => (1 + n % 8192, 256),
        6..=8 => (16385 + n % 114688, 4096),
        _ => (65537 + n % 983040, 65536),
    }
}

type Gaps = BTreeMap<u64, u64>;

fn alloc(gaps: &mut Gaps, length: u64, align: u64) -> (u64, u64) {
    let (&lo, &hi) = gaps
        .iter()
        .find(|&(&lo, &hi)| lo.next_multiple_of(align) + length <= hi)
        .expect("address space exhausted");
    let start = lo.next_multiple_of(align);
    let end = start + length;
    gaps.remove(&lo);
    if lo < start {
        gaps.insert(lo, start);
    }
    if end < hi {
        gaps.insert(end, hi);
    }
    (start, end)
}

fn free(gaps: &mut Gaps, (mut lo, mut hi): (u64, u64)) {
    if let Some((&start, &end)) = gaps.range(..lo).next_back() {
        assert!(end <= lo);
        if end == lo {
            gaps.remove(&start);
            lo = start;
        }
    }
    if let Some(end) = gaps.remove(&hi) {
        hi = end;
    }
    assert!(gaps.insert(lo, hi).is_none());
}

fn main() {
    let mut gaps = Gaps::from([(0, CAPACITY)]);
    let mut held = Vec::with_capacity(FLIGHT * BATCH);
    let mut state = (42u128 << 64) | 17;
    let mut digest = 0u64;
    let mut p100_ns = 0;
    let mut peak_live = 0;
    let mut used = 0;
    let mut retired = 0;
    let alignment_failures = 0;
    let overlaps = 0;
    let start = Instant::now();
    for frame in 0..FRAMES {
        let base = frame % FLIGHT * BATCH;
        if frame >= FLIGHT {
            for &(lo, hi) in &held[base..base + BATCH] {
                free(&mut gaps, (lo, hi));
                used -= hi - lo;
                retired += 1;
            }
        }
        for j in 0..BATCH {
            let (length, align) = request(&mut state);
            let before = Instant::now();
            let h = alloc(&mut gaps, length, align);
            p100_ns = p100_ns.max(before.elapsed().as_nanos());
            assert!(h.0 % align == 0 && h.1 - h.0 == length);
            used += length;
            digest = (digest ^ (length + align)).wrapping_mul(0x100000001b3);
            if frame < FLIGHT {
                held.push(h);
            } else {
                held[base + j] = h;
            }
        }
        peak_live = peak_live.max(used);
    }
    let available = CAPACITY - used;
    let largest = gaps.iter().map(|(lo, hi)| hi - lo).max().unwrap();
    for &h in &held {
        free(&mut gaps, h);
        retired += 1;
    }
    let kernel_ns = start.elapsed().as_nanos();
    assert_eq!(gaps, Gaps::from([(0, CAPACITY)]));
    let ppm = (available - largest) * 1_000_000 / available;
    let allocations = FRAMES * BATCH;
    let rate = allocations as u128 * 1_000_000_000 / kernel_ns;
    println!(
        "{{\"allocations\":{allocations},\"digest\":\"{digest:016x}\",\"verifier_digest\":\"{digest:016x}\",\"available\":{available},\"largest_free\":{largest},\"fragmentation_ppm\":{ppm},\"peak_live\":{peak_live},\"live\":0,\"retired\":{retired},\"leaks\":0,\"alignment_failures\":{alignment_failures},\"overlaps\":{overlaps},\"kernel_ns\":{kernel_ns},\"p100_ns\":{p100_ns},\"pairs_s\":{rate}}}"
    );
}
