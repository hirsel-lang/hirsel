use crate::extent::page_bytes;
use crate::heap::SLAB;
use crate::limit::Capacity;
use crate::task_heap::{DEDICATED_REUSE_MARGIN, deferred_trim_bytes, purge};
use crate::{block, context};
use std::ptr::NonNull;
use std::sync::Mutex;

static DEDICATED_TEST_LOCK: Mutex<()> = Mutex::new(());

fn retained_bytes(ctx: &crate::Context) -> usize {
    ctx.existing_heap().map_or(0, |heap| {
        heap.cache()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .dedicated
            .retained_bytes
    })
}

fn alloc_dedicated(ctx: &crate::Context, bytes: usize, kind: u8) -> NonNull<u8> {
    let payer = unsafe { ctx.current.payer() };
    block::admit_storage(payer, Some(bytes as u64)).expect("within test limit");
    let ptr = crate::task_heap::allocation::allocate(ctx, payer, bytes, 8, kind, true);
    // SAFETY: newly allocated dedicated payload of at least `bytes` writable bytes.
    unsafe { ptr.as_ptr().write_bytes(0x5a, page_bytes()) };
    ptr
}

fn free_dedicated(ctx: &crate::Context, ptr: NonNull<u8>, bytes: usize) {
    // SAFETY: caller owns the live dedicated block and its exact admitted charge.
    unsafe { block::free_in(ctx, ptr, bytes as u64) };
}

fn is_first_page_resident(ptr: NonNull<u8>) -> bool {
    // SAFETY: `ptr` points into a mapped dedicated extent (or unmapped after purge).
    unsafe { crate::host::resident_pages(ptr.addr().get(), page_bytes()) != 0 }
}

#[test]
fn doubling_growth_retains_within_margin_including_headers_and_alternating_classes() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    purge();

    const LIMIT: u64 = 64 << 20;
    let ctx = context::new(LIMIT);

    // 1. Plain power-of-two doubling: when N/2 is live and N is allocated,
    // N/4 competes directly with (N + N/2) / 6 and must stay resident.
    let s64 = alloc_dedicated(&ctx, 64 << 10, block::PLAIN);
    let s128 = alloc_dedicated(&ctx, 128 << 10, block::PLAIN);
    free_dedicated(&ctx, s64, 64 << 10);
    let s256 = alloc_dedicated(&ctx, 256 << 10, block::PLAIN);
    assert!(
        is_first_page_resident(s64),
        "N/4 plain extent must stay resident during initial doubling"
    );
    free_dedicated(&ctx, s128, 128 << 10);
    let s512 = alloc_dedicated(&ctx, 512 << 10, block::PLAIN);
    assert!(
        is_first_page_resident(s128),
        "N/4 plain extent must stay resident across subsequent doubling steps"
    );
    free_dedicated(&ctx, s256, 256 << 10);
    free_dedicated(&ctx, s512, 512 << 10);
    purge();
    assert_eq!(retained_bytes(&ctx), 0);

    // 2. Prefix-bearing (GRAPH) doubling: each extent carries a +page_bytes()
    // prefix. Page-rounded margin must still retain N/4 without off-by-one purge.
    let g64 = alloc_dedicated(&ctx, 64 << 10, block::GRAPH);
    let g128 = alloc_dedicated(&ctx, 128 << 10, block::GRAPH);
    free_dedicated(&ctx, g64, 64 << 10);
    let g256 = alloc_dedicated(&ctx, 256 << 10, block::GRAPH);
    assert!(
        is_first_page_resident(g64),
        "N/4 prefix-bearing extent must stay resident after page rounding"
    );
    free_dedicated(&ctx, g128, 128 << 10);
    let g512 = alloc_dedicated(&ctx, 512 << 10, block::GRAPH);
    assert!(
        is_first_page_resident(g128),
        "N/4 prefix-bearing extent must stay resident at next doubling step"
    );
    free_dedicated(&ctx, g256, 256 << 10);
    free_dedicated(&ctx, g512, 512 << 10);
    purge();
    assert_eq!(retained_bytes(&ctx), 0);

    // 3. Repeated doubling batches (64 KiB -> 8 MiB): after batch 0 sets the
    // 12 MiB peak (margin = 2 MiB), batch 1's intermediate extents (64K..1M,
    // total 1,984 KiB <= 2 MiB) survive the 4 MiB allocation and are reused
    // at identical addresses in batch 2.
    let sizes = [
        64 << 10,
        128 << 10,
        256 << 10,
        512 << 10,
        1 << 20,
        2 << 20,
        4 << 20,
        8 << 20,
    ];
    let mut batch_ptrs: Vec<Vec<NonNull<u8>>> = Vec::new();
    for _ in 0..3 {
        let mut ptrs = Vec::with_capacity(sizes.len());
        let mut prev: Option<(NonNull<u8>, usize)> = None;
        for &sz in &sizes {
            let cur = alloc_dedicated(&ctx, sz, block::PLAIN);
            ptrs.push(cur);
            if let Some((old, old_sz)) = prev.replace((cur, sz)) {
                free_dedicated(&ctx, old, old_sz);
            }
        }
        if let Some((last, last_sz)) = prev {
            free_dedicated(&ctx, last, last_sz);
        }
        batch_ptrs.push(ptrs);
    }
    for i in 0..5 {
        assert_eq!(
            batch_ptrs[2][i], batch_ptrs[1][i],
            "batch 2 size {} should reuse warm extent from batch 1 without purge thrash",
            sizes[i]
        );
    }

    // 4. Alternating size classes (PLAIN vs GRAPH): a larger retained GRAPH
    // extent that exceeds the bounded margin of a smaller PLAIN peak is purged.
    purge();
    let alt_ctx = context::new(LIMIT);
    let g256 = alloc_dedicated(&alt_ctx, 256 << 10, block::GRAPH);
    free_dedicated(&alt_ctx, g256, 256 << 10);
    let p512 = alloc_dedicated(&alt_ctx, 512 << 10, block::PLAIN);
    let p1024 = alloc_dedicated(&alt_ctx, 1024 << 10, block::PLAIN);
    // Demand = 1.5 MiB -> margin = 256 KiB; GRAPH 256 KiB backed is 324 KiB > 256 KiB.
    assert!(
        !is_first_page_resident(g256),
        "alternating-class extent exceeding bounded margin must be purged"
    );
    free_dedicated(&alt_ctx, p512, 512 << 10);
    free_dedicated(&alt_ctx, p1024, 1024 << 10);

    assert_eq!(ctx.available(), LIMIT);
    assert_eq!(alt_ctx.available(), LIMIT);
    drop(alt_ctx);
    drop(ctx);
    purge();
}

#[test]
fn extents_above_bounded_margin_are_purged_and_cap_is_enforced() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    purge();

    const LIMIT: u64 = 96 << 20;
    let ctx = context::new(LIMIT);

    // Retain two 3 MiB GRAPH extents (6 MiB+ total, exceeding the 4 MiB cap).
    let a = alloc_dedicated(&ctx, 3 << 20, block::GRAPH);
    let b = alloc_dedicated(&ctx, 3 << 20, block::GRAPH);
    free_dedicated(&ctx, a, 3 << 20);
    free_dedicated(&ctx, b, 3 << 20);
    assert!(retained_bytes(&ctx) > DEDICATED_REUSE_MARGIN);

    // Push peak_demand to 32 MiB (32 MiB / 6 > 4 MiB, so margin clamps to 4 MiB).
    let big = alloc_dedicated(&ctx, 32 << 20, block::PLAIN);
    assert!(
        retained_bytes(&ctx) <= DEDICATED_REUSE_MARGIN,
        "retained bytes {} exceeded DEDICATED_REUSE_MARGIN {}",
        retained_bytes(&ctx),
        DEDICATED_REUSE_MARGIN
    );
    assert!(
        !is_first_page_resident(a),
        "oldest extent above DEDICATED_REUSE_MARGIN cap must be purged"
    );

    free_dedicated(&ctx, big, 32 << 20);
    assert_eq!(ctx.available(), LIMIT);
    drop(ctx);
    purge();
}

#[test]
fn idle_park_and_close_purge_all_cached_dedicated_extents_to_zero() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    purge();
    assert_eq!(deferred_trim_bytes(), 0);

    const LIMIT: u64 = 16 << 20;

    // Idle purge clears retained dedicated extents back to 0.
    let ctx = context::new(LIMIT);
    let p1 = alloc_dedicated(&ctx, 1 << 20, block::PLAIN);
    let p2 = alloc_dedicated(&ctx, 2 << 20, block::PLAIN);
    free_dedicated(&ctx, p1, 1 << 20);
    free_dedicated(&ctx, p2, 2 << 20);
    assert!(retained_bytes(&ctx) >= (3 << 20));
    assert!(is_first_page_resident(p1));
    assert!(is_first_page_resident(p2));

    purge();
    assert_eq!(retained_bytes(&ctx), 0);
    assert!(!is_first_page_resident(p1));
    assert!(!is_first_page_resident(p2));

    // Park/trim leaves deferred_trim_bytes clean and refunds exact budget.
    let heap = ctx.existing_heap().expect("heap exists");
    // SAFETY: sole custodian of this test context's open heap.
    unsafe {
        let _ = heap.park_trim();
        heap.trim();
    }
    assert_eq!(deferred_trim_bytes(), 0);
    assert_eq!(ctx.available(), LIMIT);

    // Close (drop context) destroys all cached dedicated extents back to 0.
    let p3 = alloc_dedicated(&ctx, 1 << 20, block::PLAIN);
    free_dedicated(&ctx, p3, 1 << 20);
    assert!(retained_bytes(&ctx) >= (1 << 20));
    assert!(is_first_page_resident(p3));
    drop(ctx);
    assert!(
        !is_first_page_resident(p3),
        "closing heap must discard all cached dedicated extents"
    );
    assert_eq!(deferred_trim_bytes(), 0);
}

#[test]
fn constrained_memory_and_many_heaps_preserve_refusal_and_zero_idle_retention() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    purge();
    assert_eq!(deferred_trim_bytes(), 0);

    // Tight logical budget: physical retention never alters deterministic refusal.
    const TIGHT: u64 = 512 << 10;
    let tight = context::new(TIGHT);
    let a = alloc_dedicated(&tight, 128 << 10, block::PLAIN);
    let b = alloc_dedicated(&tight, 256 << 10, block::PLAIN);
    free_dedicated(&tight, a, 128 << 10);
    // Available is 256 KiB; requesting 256 KiB + 1 must fail deterministically.
    let payer = unsafe { tight.current.payer() };
    assert_eq!(
        block::admit_storage(payer, Some((256 << 10) + 1)),
        Err(Capacity {
            requested: (256 << 10) + 1,
            available: 256 << 10,
        })
    );
    free_dedicated(&tight, b, 256 << 10);
    assert_eq!(tight.available(), TIGHT);
    drop(tight);

    // Many independent heaps: each heap's margin scales with its own peak_demand
    // (never jumping to DEDICATED_REUSE_MARGIN), and idle purge zeroes all of them.
    const HEAPS: usize = 16;
    const PER_HEAP_LIMIT: u64 = 2 << 20;
    let mut contexts = Vec::with_capacity(HEAPS);
    let mut probes = Vec::with_capacity(HEAPS);
    for _ in 0..HEAPS {
        let ctx = context::new(PER_HEAP_LIMIT);
        let p64 = alloc_dedicated(&ctx, 64 << 10, block::PLAIN);
        let p128 = alloc_dedicated(&ctx, 128 << 10, block::PLAIN);
        free_dedicated(&ctx, p64, 64 << 10);
        let p256 = alloc_dedicated(&ctx, 256 << 10, block::PLAIN);
        // Peak is 384 KiB -> margin is 64 KiB, strictly proportional to peak.
        assert!(retained_bytes(&ctx) <= (64 << 10));
        free_dedicated(&ctx, p128, 128 << 10);
        free_dedicated(&ctx, p256, 256 << 10);
        assert_eq!(ctx.available(), PER_HEAP_LIMIT);
        probes.push(p256);
        contexts.push(ctx);
    }

    purge();
    for (ctx, probe) in contexts.iter().zip(probes.iter()) {
        assert_eq!(retained_bytes(ctx), 0);
        assert!(!is_first_page_resident(*probe));
    }
    drop(contexts);
    assert_eq!(deferred_trim_bytes(), 0);
}

#[test]
fn doubling_reclaims_unusable_slack_and_reuses_both_large_extents() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    purge();
    const LIMIT: u64 = 16 << 20;
    let ctx = context::new(LIMIT);
    let fill = || {
        let pages = [64, 128, 256, 512, 1024, 2048, 4096];
        let mut previous = None;
        let pointers = pages.map(|kib| {
            let bytes = kib << 10;
            let ptr = alloc_dedicated(&ctx, bytes, block::PLAIN);
            if let Some((old, size)) = previous.replace((ptr, bytes)) {
                free_dedicated(&ctx, old, size);
            }
            assert_eq!(ctx.available(), LIMIT - bytes as u64);
            // Dedicated growth and slack reclamation never charge the slab trim budget.
            assert_eq!(
                unsafe { ctx.existing_heap().unwrap().check_trim_bytes() },
                0
            );
            ptr
        });
        (pointers, previous.expect("nonempty growth sequence"))
    };
    let (first, (last, size)) = fill();
    assert_eq!(retained_bytes(&ctx), 2 << 20);
    assert!(!is_first_page_resident(first[4]));
    assert!(is_first_page_resident(first[5]));
    free_dedicated(&ctx, last, size);
    assert_eq!(ctx.available(), LIMIT);
    assert_eq!(retained_bytes(&ctx), 6 << 20);

    let (second, (last, size)) = fill();
    assert_eq!(&first[5..], &second[5..]);
    free_dedicated(&ctx, last, size);
    assert_eq!(ctx.available(), LIMIT);
    purge();
    assert_eq!(retained_bytes(&ctx), 0);
    for ptr in second {
        assert!(!is_first_page_resident(ptr));
    }
}

fn alloc_fixed(ctx: &crate::Context, bytes: usize) -> NonNull<u8> {
    let payer = unsafe { ctx.current.payer() };
    block::allocate(ctx, payer, Some(bytes as u64), bytes, 8, block::PLAIN).unwrap()
}

fn resident(ptr: NonNull<u8>, bytes: usize) -> usize {
    // SAFETY: mincore observes the aligned range without reading its contents.
    unsafe { crate::host::resident_pages(ptr.addr().get(), bytes) }
}

#[test]
fn first_large_drop_discards_one_granule_then_reuses_warm_pages() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    const LIMIT: u64 = 8 << 20;
    for bytes in [4 * SLAB, 16 * SLAB, 40 * SLAB] {
        let ctx = context::new(LIMIT);
        let first = alloc_fixed(&ctx, bytes);
        // SAFETY: this test owns the entire admitted block.
        unsafe { first.as_ptr().write_bytes(0x5a, bytes) };
        let pages = bytes / page_bytes();
        assert_eq!(resident(first, bytes), pages);
        free_dedicated(&ctx, first, bytes);
        assert_eq!(resident(first, bytes), pages - SLAB / page_bytes());
        assert_eq!(resident(first, bytes / 2), pages / 2);
        assert_eq!(retained_bytes(&ctx), bytes);
        for _ in 0..16 {
            let next = alloc_fixed(&ctx, bytes);
            assert_eq!(first, next);
            // SAFETY: the previous contents are dead and all bytes are writable.
            unsafe { next.as_ptr().write_bytes(0x6b, bytes) };
            free_dedicated(&ctx, next, bytes);
            assert_eq!(resident(first, bytes), pages);
            assert_eq!(ctx.available(), LIMIT);
        }
        purge();
        assert_eq!(resident(first, bytes), 0);
    }
}

#[test]
fn replacement_restarts_on_two_claims_without_refill_growth() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for first in [40 << 10, 64 << 10] {
        let sizes = [1, 2, 4, 8, 16, 32, 64].map(|n| n * first);
        let peak = sizes[5] + sizes[6];
        let ctx = context::new(peak as u64);
        let mut pair: Option<[NonNull<u8>; 2]> = None;
        for _ in 0..4 {
            let mut last = None;
            let ptrs = sizes.map(|size| {
                let ptr = alloc_fixed(&ctx, size);
                // SAFETY: the new block is writable and the previous one is
                // still live until its contents have been checked.
                unsafe { ptr.as_ptr().write_bytes(0x5a, size) };
                if let Some((old, n)) = last.replace((ptr, size)) {
                    assert_eq!(unsafe { old.as_ptr().add(n - 1).read() }, 0x5a);
                    free_dedicated(&ctx, old, n);
                }
                assert_eq!(ctx.available(), (peak - size) as u64);
                ptr
            });
            assert_eq!(retained_bytes(&ctx), sizes[5]);
            if let Some([a, b]) = pair {
                assert_eq!(ptrs, [a, b, a, b, a, b, a]);
            }
            pair = Some([ptrs[6], ptrs[5]]);
            free_dedicated(&ctx, ptrs[6], sizes[6]);
            assert_eq!(retained_bytes(&ctx), peak);
            assert_eq!(ctx.available(), peak as u64);
        }
    }
}

#[test]
fn purge_releases_both_tails_but_neither_live_head() {
    let _guard = DEDICATED_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    const LIMIT: u64 = 8 << 20;
    let ctx = context::new(LIMIT);
    let a = alloc_fixed(&ctx, 16 * SLAB);
    let b = alloc_fixed(&ctx, 32 * SLAB);
    // SAFETY: the test owns both full extents.
    unsafe {
        a.as_ptr().write_bytes(1, 16 * SLAB);
        b.as_ptr().write_bytes(2, 32 * SLAB);
    }
    free_dedicated(&ctx, a, 16 * SLAB);
    free_dedicated(&ctx, b, 32 * SLAB);
    assert_eq!(alloc_fixed(&ctx, SLAB), a);
    assert_eq!(alloc_fixed(&ctx, 2 * SLAB), b);
    assert_eq!(retained_bytes(&ctx), 45 * SLAB);
    // SAFETY: only the two smaller allocations are live.
    unsafe {
        a.as_ptr().write_bytes(3, SLAB);
        b.as_ptr().write_bytes(4, 2 * SLAB);
    }
    purge();
    assert_eq!(retained_bytes(&ctx), 0);
    for (ptr, len, byte, total) in [(a, SLAB, 3, 16 * SLAB), (b, 2 * SLAB, 4, 32 * SLAB)] {
        assert_eq!(resident(ptr, total), len / page_bytes());
        // SAFETY: the live head still owns len initialized bytes.
        assert!(
            unsafe { std::slice::from_raw_parts(ptr.as_ptr(), len) }
                .iter()
                .all(|&x| x == byte)
        );
        free_dedicated(&ctx, ptr, len);
    }
    assert_eq!(ctx.available(), LIMIT);
    assert_eq!(retained_bytes(&ctx), 3 * SLAB);
}
