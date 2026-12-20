use super::*;
use crate::{block, context};
use std::sync::Mutex;
use std::time::Duration;

static DEFERRED_TEST_LOCK: Mutex<()> = Mutex::new(());

fn make_pending_spread_slab(ctx: &crate::Context) -> NonNull<u8> {
    const SLOT_BYTES: usize = 512;
    let allocate = || {
        let b = block::Block::new(ctx, Some(SLOT_BYTES as u64), SLOT_BYTES, 8).unwrap();
        // SAFETY: freshly allocated writable block of `SLOT_BYTES`.
        unsafe { b.pointer().as_ptr().write_bytes(0x5a, SLOT_BYTES) };
        b
    };
    // The cap fixture counts whole slabs, independent of the slot stride.
    let mut blocks = vec![allocate()];
    // SAFETY: the first block pins this slab under exclusive context custody.
    let limit = unsafe { (*release::page_of(blocks[0].pointer()).as_ref().slots.get()).limit };
    blocks.resize_with(limit, allocate);
    let probe_addr = (blocks[0].pointer().addr().get() & !(SLAB - 1)) + page_bytes();
    let probe = NonNull::new(ptr::with_exposed_provenance_mut(probe_addr)).unwrap();
    for b in blocks {
        // SAFETY: owning context frees each block once with its exact charge.
        unsafe { block::free_in(ctx, b.into_raw(), SLOT_BYTES as u64) };
    }
    probe
}

fn non_header_resident_pages(probe: NonNull<u8>) -> usize {
    let native = page_bytes();
    // SAFETY: `probe` starts at `slab_base + native` inside a live slab mapping.
    unsafe { crate::host::resident_pages(probe.addr().get(), SLAB - native) }
}

#[test]
fn quick_rewake_skips_madv_dontneed_and_decrements_global_counter() {
    let _guard = DEFERRED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(deferred_trim_bytes(), 0);

    let ctx = context::new(1 << 20);
    let probe = make_pending_spread_slab(&ctx);
    let heap = ctx.existing_heap().unwrap();
    assert!(non_header_resident_pages(probe) >= 2);

    // SAFETY: sole custodian of this test context's open heap.
    let due = unsafe { heap.park_trim() };
    assert!(
        due.is_some(),
        "under-cap park must defer trim with deadline"
    );
    let reserved = deferred_trim_bytes();
    assert!(reserved > 0 && reserved <= DEFERRED_TRIM_CAP_BYTES);
    assert!(
        non_header_resident_pages(probe) >= 2,
        "deferred park must not discard pages immediately"
    );

    // SAFETY: sole custodian of this test context's open heap.
    unsafe { heap.finish_park_trim() };
    assert_eq!(deferred_trim_bytes(), 0);
    assert!(heap.deferred_trim_due().is_none());
    assert!(
        non_header_resident_pages(probe) >= 2,
        "quick re-wake must skip MADV_DONTNEED and retain hot pages"
    );

    drop(ctx);
    assert_eq!(deferred_trim_bytes(), 0);
}

#[test]
fn staying_parked_past_release_delay_trims_once_and_zeroes_counter() {
    let _guard = DEFERRED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(deferred_trim_bytes(), 0);

    let ctx = context::new(1 << 20);
    let probe = make_pending_spread_slab(&ctx);
    let heap = ctx.existing_heap().unwrap();
    assert!(non_header_resident_pages(probe) >= 2);

    // SAFETY: sole custodian of this test context's open heap.
    let due = unsafe { heap.park_trim() };
    assert!(due.is_some());
    assert!(deferred_trim_bytes() > 0);

    std::thread::sleep(Duration::from_millis(RELEASE_DELAY_MS as u64 + 25));

    // SAFETY: sole custodian of this test context's open heap.
    unsafe { heap.finish_park_trim() };
    assert_eq!(deferred_trim_bytes(), 0);
    assert!(heap.deferred_trim_due().is_none());
    assert!(
        !unsafe { heap.pending() },
        "trimmed heap must clear pending state"
    );
    assert_eq!(
        non_header_resident_pages(probe),
        0,
        "staying parked past RELEASE_DELAY_MS must discard non-header slab pages"
    );

    assert!(unsafe { heap.park_trim() }.is_none());
    assert_eq!(deferred_trim_bytes(), 0);

    drop(ctx);
    assert_eq!(deferred_trim_bytes(), 0);
}

#[test]
fn cap_overflow_trims_immediately_and_never_exceeds_cap() {
    let _guard = DEFERRED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(deferred_trim_bytes(), 0);

    let per_slab = SLAB - page_bytes();
    let count = DEFERRED_TRIM_CAP_BYTES / per_slab + 12;
    let mut contexts = Vec::with_capacity(count);
    let mut deferred_count = 0usize;
    let mut immediate_count = 0usize;
    let mut peak = 0usize;

    for _ in 0..count {
        let ctx = context::new(1 << 20);
        let probe = make_pending_spread_slab(&ctx);
        let heap = ctx.existing_heap().unwrap();
        // SAFETY: sole custodian of this test context's open heap.
        let before = deferred_trim_bytes();
        let expected = unsafe { heap.check_trim_bytes() };
        assert_eq!(expected, per_slab);
        let due = unsafe { heap.park_trim() };
        assert_eq!(due.is_some(), before + expected <= DEFERRED_TRIM_CAP_BYTES);
        assert_eq!(
            unsafe { heap.check_trim_bytes() },
            if due.is_some() { expected } else { 0 }
        );
        let used = deferred_trim_bytes();
        assert!(
            used <= DEFERRED_TRIM_CAP_BYTES,
            "deferred bytes {used} exceeded cap {DEFERRED_TRIM_CAP_BYTES}"
        );
        peak = peak.max(used);
        if due.is_some() {
            deferred_count += 1;
            assert!(non_header_resident_pages(probe) >= 2);
        } else {
            immediate_count += 1;
            assert_eq!(
                non_header_resident_pages(probe),
                0,
                "over-cap park must trim immediately"
            );
        }
        contexts.push(ctx);
    }

    assert!(deferred_count > 0);
    assert!(
        immediate_count >= 10,
        "expected cap overflow to trigger immediate trims, got {immediate_count}"
    );
    assert!(peak > DEFERRED_TRIM_CAP_BYTES - SLAB);
    assert!(peak <= DEFERRED_TRIM_CAP_BYTES);

    drop(contexts);
    assert_eq!(deferred_trim_bytes(), 0);
}

#[test]
fn unit_exit_cancel_and_helper_heaps_release_reservation_cleanly() {
    let _guard = DEFERRED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(deferred_trim_bytes(), 0);

    {
        let ctx = context::new(1 << 20);
        let _probe = make_pending_spread_slab(&ctx);
        let heap = ctx.existing_heap().unwrap();
        assert!(unsafe { heap.park_trim() }.is_some());
        assert!(deferred_trim_bytes() > 0);
    }
    assert_eq!(deferred_trim_bytes(), 0);

    let stock = executing::HelperHeaps::new();
    let probe = unsafe {
        stock.with_heap(2, |heap| {
            let mut ctx = context::new(1 << 20);
            ctx.share_heap(Arc::clone(heap));
            let probe = make_pending_spread_slab(&ctx);
            assert!(heap.park_trim().is_some());
            ctx.detach_shared_heap();
            probe
        })
    };
    assert!(deferred_trim_bytes() > 0);
    assert!(non_header_resident_pages(probe) >= 2);

    unsafe {
        stock.with_heap(2, |heap| {
            assert_eq!(deferred_trim_bytes(), 0);
            assert!(non_header_resident_pages(probe) >= 2);
            assert!(heap.park_trim().is_some());
        });
    }
    assert!(deferred_trim_bytes() > 0);

    std::thread::sleep(Duration::from_millis(RELEASE_DELAY_MS as u64 + 25));

    unsafe {
        stock.with_heap(2, |heap| {
            assert_eq!(deferred_trim_bytes(), 0);
            assert_eq!(non_header_resident_pages(probe), 0);
            assert!(!heap.pending());
            let mut ctx = context::new(1 << 20);
            ctx.share_heap(Arc::clone(heap));
            let _ = make_pending_spread_slab(&ctx);
            assert!(heap.park_trim().is_some());
            ctx.detach_shared_heap();
        });
    }
    assert!(deferred_trim_bytes() > 0);
    drop(stock);
    assert_eq!(deferred_trim_bytes(), 0);
}

#[test]
fn repeated_parks_reserve_the_scan_total_without_accessing_page_lists() {
    let _guard = DEFERRED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = context::new(4 << 20);
    let mut blocks = Vec::new();
    for _ in 0..2048 {
        blocks.push(block::Block::new(&ctx, Some(512), 512, 8).unwrap());
    }
    let heap = ctx.existing_heap().unwrap();
    // SAFETY: sole custodian, returning exactly the odd slots before parking.
    unsafe {
        let mut live = Vec::new();
        for (i, b) in blocks.into_iter().enumerate() {
            if i % 2 == 0 {
                live.push(b);
            } else {
                block::free_in(&ctx, b.into_raw(), 512);
            }
        }
        let expected = heap.check_trim_bytes();
        assert!(expected > 8 * SLAB && expected < DEFERRED_TRIM_CAP_BYTES);
        // A parked heap must not consult even a populated extent cache.
        let payer = ctx.current.payer();
        let extents: Vec<_> = (0..24)
            .map(|_| {
                block::allocate(&ctx, payer, Some(SLAB as u64), SLAB, 8, block::PLAIN).unwrap()
            })
            .collect();
        for ptr in extents {
            block::free_in(&ctx, ptr, SLAB as u64);
        }
        let cache = heap
            .cache()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(cache.dedicated.retained_bytes, 24 * SLAB);
        let visits = heap.page_accesses.get();
        for _ in 0..64 {
            let due = heap.park_trim().unwrap();
            assert_eq!(heap.deferred_trim.get(), expected);
            heap.finish_park_trim_with(|| due - 1);
            assert_eq!(heap.deferred_trim.get(), 0);
        }
        assert_eq!(heap.page_accesses.get(), visits);
        drop(cache);
        let due = heap.park_trim().unwrap();
        heap.finish_park_trim_with(|| due);
        assert!(heap.page_accesses.get() > visits);
        assert_eq!(heap.check_trim_bytes(), 0);
        for b in live {
            block::free_in(&ctx, b.into_raw(), 512);
        }
        heap.check_trim_bytes();
    }
}

#[test]
fn scattered_slot_refill_preserves_live_words_and_refunds_the_new_payer() {
    use crate::{object_abi::hirsel_core_free_value, steps};

    const COUNT: u64 = 4096;
    let mut slot = steps::Slot::new();
    let mut ctx = context::new(COUNT * 8);
    // SAFETY: the test owns this context and keeps the bound slot through leave.
    unsafe {
        assert!(steps::hirsel_core_step_enter(&mut ctx, slot.get(), 37));
        assert!(steps::take_charge(&mut ctx, 6, 0));
    }
    let check = |ctx: &crate::Context, available| {
        assert_eq!(ctx.available(), available);
        assert_eq!(steps::remaining(ctx), Some(31));
    };
    let allocate = |ctx: &crate::Context, value: u64| {
        let b = block::Block::new(ctx, Some(8), 8, 8).unwrap();
        // SAFETY: the newly allocated payload holds one aligned word.
        unsafe { b.pointer().cast::<u64>().write(value) };
        (b, value)
    };
    let mut live = Vec::new();
    for i in 0..COUNT {
        live.push(allocate(&ctx, i));
        check(&ctx, (COUNT - i - 1) * 8);
    }
    let mut kept = Vec::new();
    let mut holes = 0;
    for (b, i) in live.drain(..) {
        if i % 5 == 0 && !(1024..2048).contains(&i) {
            kept.push((b, i));
        } else {
            // SAFETY: the custodian returns each removed slot with its exact charge.
            unsafe { block::free_in(&ctx, b.into_raw(), 8) };
            holes += 1;
            check(&ctx, holes * 8);
        }
    }
    // SAFETY: the context owns its open heap exclusively.
    unsafe { ctx.existing_heap().unwrap().trim() };
    check(&ctx, holes * 8);
    ctx.limit_enter(holes * 8).unwrap();
    check(&ctx, holes * 8);
    for i in 0..holes {
        live.push(allocate(&ctx, !i));
        check(&ctx, (holes - i - 1) * 8);
    }
    assert_eq!(
        block::Block::new(&ctx, Some(1), 1, 8).err(),
        Some(crate::limit::Capacity {
            requested: 1,
            available: 0
        })
    );
    check(&ctx, 0);
    for (b, value) in kept.iter().chain(&live) {
        // SAFETY: every surviving and refilled block still owns its initialized word.
        assert_eq!(unsafe { b.pointer().cast::<u64>().read() }, *value);
    }
    for (i, (b, _)) in live.into_iter().enumerate() {
        drop(b);
        check(&ctx, (i as u64 + 1) * 8);
    }
    ctx.limit_exit();
    check(&ctx, holes * 8);
    for (i, (b, _)) in kept.into_iter().enumerate() {
        // SAFETY: each surviving word transfers once with its original charge.
        unsafe { hirsel_core_free_value(&ctx, b.into_raw(), 8) };
        check(&ctx, (holes + i as u64 + 1) * 8);
    }
    let full = COUNT * 8;
    for kind in [block::PLAIN, block::GRAPH] {
        let round_trip = || {
            let ptr = block::allocate(&ctx, ctx.payer(), Some(8), 8, 8, kind).unwrap();
            check(&ctx, full - 8);
            // SAFETY: these blocks have no live fields and carry exactly eight bytes.
            unsafe { hirsel_core_free_value(&ctx, ptr, 8) };
            check(&ctx, full);
            ptr.addr()
        };
        assert_eq!(round_trip(), round_trip());
    }
    // SAFETY: the key stays live through the tail claim. Each range transfers once.
    unsafe {
        let key = crate::split_bytes::key(&ctx, 8, Some(8)).unwrap();
        check(&ctx, full - 8);
        let tail = crate::split_bytes::tail(&ctx, Some(key), 24, Some(24)).unwrap();
        check(&ctx, full - 32);
        hirsel_core_free_value(&ctx, key, 8);
        check(&ctx, full - 24);
        hirsel_core_free_value(&ctx, tail, 24);
        check(&ctx, full);
    }
    // SAFETY: no fields or finalizer have run. Return storage, cell and unused grant.
    unsafe {
        let resource = crate::causes::resource_new(&ctx, 8, 17, 8, 8).unwrap();
        check(&ctx, full - 8 - 32 - 17);
        hirsel_core_free_value(&ctx, resource, 8 + 32 + 17);
        check(&ctx, full);
    }
    // SAFETY: the context owns the idle heap exclusively.
    unsafe {
        let heap = ctx.existing_heap().unwrap();
        heap.trim();
        heap.release_spares();
        assert_eq!(heap.check_trim_bytes(), 0);
        assert_eq!(heap.spare_bytes.get(), 0);
    }
    check(&ctx, full);
    steps::leave(&mut ctx);
    assert_eq!(steps::remaining(&ctx), None);
    assert_eq!(ctx.available(), full);
}

#[test]
fn trim_totals_follow_holes_refill_spare_rebinding_and_detachment() {
    let _guard = DEFERRED_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = context::new(4 << 20);
    let alloc = |align| {
        let b = block::Block::new(&ctx, Some(512), 512, align).unwrap();
        assert!(b.pointer().addr().get().is_multiple_of(align));
        // SAFETY: this test is the sole custodian.
        unsafe { ctx.existing_heap().unwrap().check_trim_bytes() };
        b
    };
    let free = |b: block::Block| {
        // SAFETY: sole custodian of the admitted slot and heap.
        unsafe {
            block::free_in(&ctx, b.into_raw(), 512);
            ctx.existing_heap().unwrap().check_trim_bytes();
        }
    };
    for count in [1, 2, 1] {
        let blocks: Vec<_> = (0..count).map(|_| alloc(8)).collect();
        let heap = ctx.existing_heap().unwrap();
        assert_eq!(heap.spare_bytes.get(), 0);
        for b in blocks {
            free(b);
        }
        assert!((page_bytes()..=2 * page_bytes()).contains(&heap.spare_bytes.get()));
    }
    let first = alloc(8);
    let heap = ctx.existing_heap().unwrap();
    // SAFETY: the first block pins this slab and the test holds exclusive custody.
    unsafe {
        let page = release::page_of(first.pointer());
        let limit = (*page.as_ref().slots.get()).limit;
        let mut blocks = vec![first];
        blocks.extend((1..limit).map(|_| alloc(8)));
        let holes = limit / 2;
        for b in blocks.drain(1..=holes) {
            free(b);
        }
        assert_ne!(heap.check_trim_bytes(), 0);
        heap.trim();
        assert_ne!((*page.as_ref().slots.get()).discarded, 0);
        assert_eq!(heap.check_trim_bytes(), 0);
        blocks.extend((0..holes).map(|_| alloc(8)));
        assert_eq!((*page.as_ref().slots.get()).discarded, 0);
        assert_eq!(heap.check_trim_bytes(), 0);
        assert!(heap.park_trim().is_none());
        blocks.extend((0..2 * limit).map(|_| alloc(8)));
        for b in blocks {
            free(b);
        }
        assert_ne!(heap.check_trim_bytes(), 0);
        for align in [16, 8, 32, 8] {
            let blocks: Vec<_> = (0..limit + 1).map(|_| alloc(align)).collect();
            for b in blocks.into_iter().rev() {
                free(b);
            }
        }
        heap.trim();
        assert_eq!(heap.check_trim_bytes(), 0);
        heap.release_spares();
        assert_eq!(heap.check_trim_bytes(), 0);
        assert_eq!(heap.spare_bytes.get(), 0);
    }
}
