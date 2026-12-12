use super::*;
use hirsel_rt_kernel::extent::HeapStock;
use hirsel_rt_kernel::fiber::stock::StackStock;
use hirsel_rt_kernel::units::memory::Memory;
use hirsel_rt_kernel::units::memory::Reclaim;
use hirsel_rt_kernel::{
    context,
    units::{
        here,
        launch::launch_planned,
        plan::{HostEnvelope, ReactorChoice, UntiedPlan},
    },
};

const MIB: usize = 1 << 20;

fn plan() -> UntiedPlan {
    UntiedPlan::derive(
        1,
        1,
        32 * MIB as u64,
        HostEnvelope::UNLIMITED,
        ReactorChoice::Readiness(hirsel_rt_reactor::Fallback::Planned),
    )
    .unwrap()
}

fn run(plan: UntiedPlan, body: impl Fn() + Sync) {
    let pollers = hirsel_rt_reactor::slot_readiness_pollers(1, here).unwrap();
    assert_eq!(
        launch_planned(
            plan,
            pollers,
            &|| {
                body();
                0
            },
            0
        )
        .unwrap(),
        0
    );
}

#[test]
fn shared_retention_cross_stock_eviction_and_idle_purge() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::shared_retention_cross_stock_eviction_and_idle_purge",
    ) {
        return;
    }
    let plan = plan();
    assert_eq!(plan.retained_bytes, 4 * MIB);
    run(plan, || {
        let memory = &super::super::pool().memory;
        let stack = memory.take_task_stack().unwrap();
        #[inline(never)]
        fn grow(frames: usize) {
            let mut frame = [0u8; 16 * 1024];
            std::hint::black_box(&mut frame);
            if frames > 1 {
                grow(frames - 1);
            }
            std::hint::black_box(&frame);
        }
        // SAFETY: the unused task stack is ours. No reference leaves grow.
        unsafe {
            stack.call(|| grow(128));
        }
        assert!(stack.committed_bytes() >= 2 * MIB);
        let mut fibers = hirsel_rt_kernel::units::Stock::default();
        fibers.recycle(stack);
        assert_eq!(
            memory.retention.lock().unwrap().used,
            hirsel_rt_kernel::fiber::COMMIT + hirsel_rt_kernel::extent::page_bytes()
        );

        for _ in 0..3 {
            memory.put_unit_stack(UnitStack::new(plan.unit_stack_bytes));
        }
        let slabs = (0..64)
            .map(|_| hirsel_rt_kernel::extent::allocate_slab(0).0)
            .collect::<Vec<_>>();
        for slab in slabs {
            memory.put_slab(slab);
        }
        assert_eq!(memory.retention.lock().unwrap().used, 4 * MIB);
        assert!(
            memory.cached_unit_stack().is_none(),
            "oldest unit stacks must give way to slabs"
        );
        assert_eq!(memory.retention.lock().unwrap().peak, 4 * MIB);

        // An emptied dedicated extent is shared stock as well.
        use hirsel_rt_kernel::block;
        let context = context::with_unit_heap(MIB as u64, context::default_keys());
        let bytes = 128 * 1024;
        let payer = unsafe { context.current.payer() };
        block::admit_storage(payer, Some(bytes as u64)).unwrap();
        let ptr = hirsel_rt_kernel::task_heap::allocation::allocate(
            &context,
            payer,
            bytes,
            8,
            block::PLAIN,
            true,
        );
        // SAFETY: this context owns the live allocation.
        unsafe { block::free_in(&context, ptr, bytes as u64) };
        assert!(memory.has_retained());

        // This is later than the pool's 100 ms idle release. The one worker
        // is asleep with no runnable unit until this timer fires.
        // Idle purge releases the slabs and the extent, and keeps at most the
        // warm floor: one unit stack for the plan's one worker and one task
        // stack. A wake that came while this unit ran (a map's reply that
        // finished before the unit left) ends one park early, so park until
        // the deadline.
        let deadline = super::super::now() + 200_000_000;
        while super::super::now() < deadline {
            super::super::park(Some(deadline));
        }
        assert!(!hirsel_rt_kernel::task_heap::has_retaining());
        let mut floor = 0;
        while memory.cached_unit_stack().is_some() {
            floor += 1;
        }
        assert!(floor <= 1, "{floor} unit stacks outlived idle purge");
        assert!(
            memory.retention.lock().unwrap().used
                <= hirsel_rt_kernel::fiber::COMMIT + hirsel_rt_kernel::extent::page_bytes()
        );
    });
}

#[test]
fn reclaim_queue_byte_bound_and_sync_fallback() {
    let mut plan = plan();
    plan.reclaim_bytes = 2 * MIB;
    plan.reclaim_slots = 128;
    let memory = Memory::new(plan);
    for _ in 0..4 {
        let stack = UnitStack::new(MIB - hirsel_rt_kernel::extent::page_bytes());
        assert_eq!(stack.len(), MIB);
        memory.release(stack.len(), Reclaim::UnitStack(stack));
    }
    let work = memory.work.lock().unwrap();
    assert_eq!(work.releases.len(), 2);
    assert_eq!(work.pending_bytes, 2 * MIB);
    assert_eq!(
        (work.sync_dispose_count, work.sync_dispose_bytes),
        (2, 2 * MIB)
    );
    drop(work);

    plan.reclaim_slots = 1;
    let memory = Memory::new(plan);
    for _ in 0..2 {
        let stack = UnitStack::new(MIB - hirsel_rt_kernel::extent::page_bytes());
        memory.release(stack.len(), Reclaim::UnitStack(stack));
    }
    let work = memory.work.lock().unwrap();
    assert_eq!((work.pending_slots, work.pending_bytes), (1, MIB));
    assert_eq!(work.sync_dispose_count, 1);
}

#[test]
fn ready_scratch_uses_byte_bounds() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::ready_scratch_uses_byte_bounds",
    ) {
        return;
    }
    use super::super::{Ready, poll::push_arrival, running, take_xready};
    let plan = plan();
    assert_eq!(plan.ready_scratch_bytes, 4096);
    run(plan, || {
        let unit = running().unwrap();
        let mut delivered = Vec::new();
        for token in 0..1_000 {
            push_arrival(&unit, token, Ready::READABLE);
        }
        take_xready(|token, _| delivered.push(token));
        assert_eq!(delivered, (0..1_000).collect::<Vec<_>>());
        push_arrival(&unit, 1_001, Ready::READABLE);
        take_xready(|token, _| assert_eq!(token, 1_001));
        let entry = size_of::<(u64, Ready)>();
        let arrivals = unit.extensions().arrivals.lock().unwrap();
        assert!(arrivals.spare.capacity() * entry <= 4096);
        assert!(arrivals.queued.capacity() * entry <= 4096);
        hirsel_rt_kernel::tasks::check_ready_scratch();
    });
}

/// PACK-18: a Unit whose turn ended `Parked` holds no stack, however many
/// wait, and a wake starts each one's next turn on its own job and state.
#[test]
fn parked_turns_hold_no_stack_and_resume_their_own_state() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::parked_turns_hold_no_stack_and_resume_their_own_state",
    ) {
        return;
    }
    const UNITS: usize = 50_000;
    static PARKED: AtomicUsize = AtomicUsize::new(0);
    static ENDED: AtomicUsize = AtomicUsize::new(0);
    static UNIT: [std::sync::atomic::AtomicPtr<hirsel_rt_kernel::units::Unit>; UNITS] =
        [const { std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()) }; UNITS];
    static SENT: [std::sync::atomic::AtomicU64; UNITS] =
        [const { std::sync::atomic::AtomicU64::new(0) }; UNITS];
    static ANSWER: [std::sync::atomic::AtomicU64; UNITS] =
        [const { std::sync::atomic::AtomicU64::new(0) }; UNITS];
    let until = |ready: &dyn Fn() -> bool| {
        let limit = hirsel_rt_kernel::units::now() + 60_000_000_000;
        while !ready() {
            assert!(hirsel_rt_kernel::units::now() < limit);
            hirsel_rt_kernel::units::park(Some(hirsel_rt_kernel::units::now() + 1_000_000));
        }
    };
    run(plan(), || {
        let memory = &super::super::pool().memory;
        for i in 0..UNITS {
            // Each Unit keeps 1 KiB of its own across the park.
            let mut live = Some(vec![(i % 251) as u8; 1024]);
            let job =
                hirsel_rt_kernel::units::directory::Job::Turns(Box::new(Box::new(move || {
                    let Some(kept) = live.take_if(|_| !UNIT[i].load(Ordering::Acquire).is_null())
                    else {
                        let me = std::ptr::from_ref(&*hirsel_rt_kernel::units::running().unwrap())
                            .cast_mut();
                        UNIT[i].store(me, Ordering::Release);
                        PARKED.fetch_add(1, Ordering::AcqRel);
                        return hirsel_rt_kernel::tasks::root_run::Turn::Parked(None);
                    };
                    let sum: u64 = kept.iter().map(|&b| u64::from(b)).sum();
                    ANSWER[i].store(SENT[i].load(Ordering::Acquire) + sum, Ordering::Release);
                    ENDED.fetch_add(1, Ordering::AcqRel);
                    hirsel_rt_kernel::tasks::root_run::Turn::Done(())
                })));
            assert!(hirsel_rt_kernel::units::spawn_job(job).is_ok());
        }
        // Only the root, which runs this body, is left on a stack.
        until(&|| {
            PARKED.load(Ordering::Acquire) == UNITS
                && memory.turn_stacks.load(Ordering::Acquire) == 1
        });
        for i in 0..UNITS {
            SENT[i].store(7 * i as u64 + 1, Ordering::Release);
            // SAFETY: Unit records are never freed.
            hirsel_rt_kernel::units::wake(unsafe { &*UNIT[i].load(Ordering::Acquire) });
        }
        until(&|| ENDED.load(Ordering::Acquire) == UNITS);
        for i in 0..UNITS {
            assert_eq!(
                ANSWER[i].load(Ordering::Acquire),
                7 * i as u64 + 1 + 1024 * (i % 251) as u64
            );
        }
    });
}

#[test]
fn reclamation_budget_prioritizes_maps_without_starvation() {
    let mut plan = plan();
    plan.reclaim_bytes = 4 * MIB;
    plan.reclaim_slots = 4;
    let memory = std::sync::Arc::new(Memory::new(plan));
    let order = std::sync::Arc::new(Mutex::new(Vec::<u8>::new()));
    // Pre-fill reclamation queue to full budget BEFORE starting memory thread.
    for _ in 0..4 {
        let stack = UnitStack::new(MIB - hirsel_rt_kernel::extent::page_bytes());
        memory.release(stack.len(), Reclaim::UnitStack(stack));
    }
    // Queue 4 urgent map jobs while releases are already pending.
    let done = std::sync::Arc::new((Mutex::new(0usize), Condvar::new()));
    for i in 0..4u8 {
        let order = order.clone();
        let done = done.clone();
        memory.post(move || {
            order.lock().unwrap().push(i);
            let mut n = done.0.lock().unwrap();
            *n += 1;
            done.1.notify_all();
        });
    }
    let thread = memory.start(plan.memory_stack_bytes).unwrap();
    {
        let mut n = done.0.lock().unwrap();
        while *n < 4 {
            n = done.1.wait(n).unwrap();
        }
    }
    assert_eq!(*order.lock().unwrap(), vec![0, 1, 2, 3]);
    // Shut down memory thread and verify all queued releases drained cleanly.
    drop(thread);
    let work = memory.work.lock().unwrap();
    assert_eq!((work.pending_slots, work.pending_bytes), (0, 0));
    assert_eq!(work.trace.releases_disposed, 4);
}

#[test]
fn parked_unit_deferred_trim_churn_stays_within_cap_and_releases_on_idle() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::parked_unit_deferred_trim_churn_stays_within_cap_and_releases_on_idle",
    ) {
        return;
    }
    use hirsel_rt_kernel::block;
    use hirsel_rt_kernel::extent::page_bytes;
    use hirsel_rt_kernel::heap::SLAB;
    use hirsel_rt_kernel::task_heap::{
        DEFERRED_TRIM_CAP_BYTES, RELEASE_DELAY_MS, deferred_trim_bytes,
    };

    const WORKERS: usize = 4;
    const UNITS: usize = 320;
    const ROUNDS: usize = 4;
    const SLOT_BYTES: usize = 512;
    const SLOTS_PER_ROUND: usize = 96;

    static PEAK_DEFERRED: AtomicUsize = AtomicUsize::new(0);
    static COMPLETED: AtomicUsize = AtomicUsize::new(0);

    let plan = UntiedPlan::derive(
        1,
        WORKERS,
        512 * MIB as u64,
        HostEnvelope {
            memory_limit: Some(2 * 1024 * MIB as u64),
            ..HostEnvelope::UNLIMITED
        },
        ReactorChoice::Readiness(hirsel_rt_reactor::Fallback::Planned),
    )
    .unwrap();

    let pollers = hirsel_rt_reactor::slot_readiness_pollers(WORKERS, here).unwrap();
    assert_eq!(
        launch_planned(
            plan,
            pollers,
            &|| {
                for _ in 0..UNITS {
                    let job = hirsel_rt_kernel::units::one_turn(|| {
                        let ctx = context::with_unit_heap(4 * MIB as u64, context::default_keys());
                        for round in 0..ROUNDS {
                            let blocks: Vec<_> = (0..SLOTS_PER_ROUND)
                                .map(|_| {
                                    let b = block::Block::new(
                                        &ctx,
                                        Some(SLOT_BYTES as u64),
                                        SLOT_BYTES,
                                        8,
                                    )
                                    .unwrap();
                                    // SAFETY: freshly allocated writable block.
                                    unsafe { b.pointer().as_ptr().write_bytes(0x3c, SLOT_BYTES) };
                                    b
                                })
                                .collect();
                            let probe = (blocks[0].pointer().addr().get() & !(SLAB - 1))
                                + page_bytes();
                            for b in blocks {
                                // SAFETY: owning context frees each block once.
                                unsafe { block::free_in(&ctx, b.into_raw(), SLOT_BYTES as u64) };
                            }
                            let heap = ctx.existing_heap().unwrap();
                            // SAFETY: this Unit exclusively owns its unit heap.
                            let due = unsafe { heap.park_trim() };
                            let used = deferred_trim_bytes();
                            assert!(
                                used <= DEFERRED_TRIM_CAP_BYTES,
                                "churn exceeded deferred trim cap: {used} > {DEFERRED_TRIM_CAP_BYTES}"
                            );
                            PEAK_DEFERRED.fetch_max(used, Ordering::Relaxed);
                            if round + 1 < ROUNDS {
                                // Short park (< RELEASE_DELAY_MS): wakes early and cancels.
                                let wake_at = hirsel_rt_kernel::units::now() + 1_000_000;
                                hirsel_rt_kernel::units::park(Some(wake_at));
                                unsafe { heap.finish_park_trim() };
                            } else if let Some(release) = due {
                                // Final round: stay parked past RELEASE_DELAY_MS and trim once.
                                while hirsel_rt_kernel::units::now() < release {
                                    hirsel_rt_kernel::units::park(Some(release));
                                }
                                unsafe { heap.finish_park_trim() };
                                // SAFETY: `probe` starts at `slab_base + page_bytes()`.
                                let res = unsafe {
                                    hirsel_rt_kernel::host::resident_pages(
                                        probe,
                                        SLAB - page_bytes(),
                                    )
                                };
                                assert_eq!(
                                    res, 0,
                                    "parked Unit kept {res} non-header pages past RELEASE_DELAY_MS"
                                );
                            }
                        }
                        drop(ctx);
                        COMPLETED.fetch_add(1, Ordering::AcqRel);
                    });
                    assert!(hirsel_rt_kernel::units::spawn_job(job).is_ok());
                }
                let deadline =
                    hirsel_rt_kernel::units::now() + (30_000 + RELEASE_DELAY_MS as u64) * 1_000_000;
                while COMPLETED.load(Ordering::Acquire) < UNITS {
                    assert!(hirsel_rt_kernel::units::now() < deadline);
                    hirsel_rt_kernel::units::park(Some(hirsel_rt_kernel::units::now() + 2_000_000));
                }
                0
            },
            0,
        )
        .unwrap(),
        0
    );
    assert_eq!(COMPLETED.load(Ordering::Acquire), UNITS);
    assert!(PEAK_DEFERRED.load(Ordering::Relaxed) <= DEFERRED_TRIM_CAP_BYTES);
    assert_eq!(
        deferred_trim_bytes(),
        0,
        "global deferred trim counter leaked after churn"
    );
}

/// A sequence buffer that starts at one size and doubles in place each time
/// (an agent's request body rebuilt every turn) must reuse its grown extent
/// from the shared page stock. An exact-size-only stock missed that extent
/// every time, so each rebuild claimed fresh granules and kept another
/// resident copy until the stock filled: 5538 W-compact's +61 MiB.
#[test]
fn repeated_growth_reuses_grown_stock_extent_and_keeps_peak_rss_flat() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::repeated_growth_reuses_grown_stock_extent_and_keeps_peak_rss_flat",
    ) {
        return;
    }
    use hirsel_rt_kernel::block;
    #[repr(C)]
    struct Carrier {
        data: *mut u8,
        len: u64,
        capacity: u64,
    }
    const START: usize = 64 * 1024;
    const END: usize = 512 * 1024;
    const DOCUMENTS: usize = 96;
    let peak_kib = || {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        // SAFETY: getrusage writes the self usage record on success.
        assert_eq!(
            unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) },
            0
        );
        // SAFETY: getrusage succeeded above.
        usize::try_from(hirsel_test_platform::process::peak_kib(&unsafe {
            usage.assume_init()
        }))
        .unwrap()
    };
    let plan = UntiedPlan::derive(
        1,
        1,
        512 * MIB as u64,
        HostEnvelope::UNLIMITED,
        ReactorChoice::Readiness(hirsel_rt_reactor::Fallback::Planned),
    )
    .unwrap();
    // Room for every document's copy: only reuse keeps the stock small.
    assert!(plan.retained_bytes >= DOCUMENTS * END);
    run(plan, || {
        let memory = &super::super::pool().memory;
        let context = context::with_unit_heap((2 * END) as u64, context::default_keys());
        let payer = unsafe { context.current.payer() };
        let document = |target_end: usize| {
            block::admit_storage(payer, Some(START as u64)).unwrap();
            let initial = hirsel_rt_kernel::task_heap::allocation::allocate(
                &context,
                payer,
                START,
                8,
                block::PLAIN,
                true,
            );
            let mut carrier = Carrier {
                data: initial.as_ptr(),
                len: 0,
                capacity: START as u64,
            };
            let mut cap = START;
            while cap < target_end {
                let next = cap * 2;
                // SAFETY: the fixture owns the carrier and passes exact charges.
                let grown = unsafe {
                    hirsel_rt_kernel::growth::replace(
                        &context,
                        (&raw mut carrier).cast(),
                        next,
                        8,
                        next as u64,
                        next as u64,
                        0,
                        cap as u64,
                        false,
                        block::PLAIN,
                        true,
                    )
                    .unwrap()
                };
                // SAFETY: the grown buffer owns `next` writable bytes.
                unsafe { grown.as_ptr().write_bytes(0x5a, next) };
                cap = next;
            }
            // SAFETY: the owning context frees the buffer once with its final charge.
            unsafe {
                block::free_in(
                    &context,
                    std::ptr::NonNull::new(carrier.data).unwrap(),
                    cap as u64,
                );
            }
            assert_eq!(context.available(), (2 * END) as u64);
        };
        document(END);
        // A short non-growing reuse must preserve the grown reservation in stock.
        document(START);
        document(END);
        let first = peak_kib();
        let warm = memory.retention.lock().unwrap().used;
        for i in 0..DOCUMENTS {
            document(if i % 8 == 0 { START } else { END });
        }
        let stocked = memory.retention.lock().unwrap().used.saturating_sub(warm);
        assert!(
            stocked <= END,
            "shared stock gained {stocked} bytes over {DOCUMENTS} {END}-byte growth sequences"
        );
        let repeated = peak_kib();
        assert!(
            repeated.saturating_sub(first) <= 4 * END / 1024,
            "peak RSS grew by {} KiB over {DOCUMENTS} repeated growth sequences",
            repeated.saturating_sub(first)
        );
    });
}

#[test]
fn native_metadata_digest_is_lazy_and_resolves_from_guest_fiber_on_memory_thread() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::native_metadata_digest_is_lazy_and_resolves_from_guest_fiber_on_memory_thread",
    ) {
        return;
    }
    use hirsel_rt_kernel::process::Config;
    use hirsel_rt_kernel::units::memory::SharedMemory;
    use std::io::Read as _;
    use std::ptr;

    unsafe extern "C" fn diagnostic(_: *mut u8, _: *const u8, _: usize) {
        panic!("unexpected diagnostic during launch digest law");
    }

    let mut image = Vec::new();
    hirsel_core_ids::launch::running_image()
        .unwrap()
        .read_to_end(&mut image)
        .unwrap();
    let expected = hirsel_rt_host::os_tls::sha256(&image);
    run(plan(), || {
        let memory = &super::super::pool().memory;
        let launch = memory.native_metadata("x86_64-unknown-linux-gnu", 419, false);
        assert_eq!(
            launch.digest_resolved(),
            !hirsel_core_ids::launch::DEFERRED_NATIVE_DIGEST,
            "Memory::native_metadata must not force MappedImage::digest eagerly"
        );
        let second = memory.native_metadata("x86_64-unknown-linux-gnu", 419, false);
        assert_eq!(
            second.digest_resolved(),
            !hirsel_core_ids::launch::DEFERRED_NATIVE_DIGEST
        );

        let config = Config {
            root_limit: 4096,
            args: ptr::null(),
            args_len: 0,
            grants: ptr::null(),
            grants_len: 0,
            provider: ptr::null(),
            state: ptr::null_mut(),
            diagnostic,
            describe: None,
            scheduler: hirsel_rt_kernel::tasks::SchedulerProvider::default(),
            stop_fd: 2,
            capabilities: ptr::null(),
            capabilities_len: 0,
            close_grants: None,
            launch: &launch,
            describe_output: None,
        };
        let mut ctx = context::new(4096);
        ctx.run = &config;

        // Non-digest launch words must leave the executable digest unhashed.
        // SAFETY: `config`, `ctx`, and `launch` remain pinned through the reads.
        unsafe {
            assert_eq!(
                hirsel_rt_host::entry::hirsel_core_launch_word(&ctx, 0, 0),
                419
            );
            assert_eq!(
                hirsel_rt_host::entry::hirsel_core_launch_word(&ctx, 5, 0),
                0
            );
        }
        assert_eq!(
            launch.digest_resolved(),
            !hirsel_core_ids::launch::DEFERRED_NATIVE_DIGEST
        );

        // Spawn a concurrent helper on the 1-worker pool to prove concurrent
        // digest readers serialize cleanly on `hirsel-memory` without deadlocking.
        let helper_done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let helper_digest = std::sync::Arc::new(Mutex::new(Vec::<u8>::new()));
        let helper_launch = second.clone();
        let done_flag = helper_done.clone();
        let digest_slot = helper_digest.clone();
        let job = hirsel_rt_kernel::units::one_turn(move || {
            *digest_slot.lock().unwrap() = helper_launch.digest().to_vec();
            done_flag.store(true, Ordering::Release);
        });
        assert!(hirsel_rt_kernel::units::spawn_job(job).is_ok());

        // First digest read runs from a guest fiber stack and offloads to `hirsel-memory`.
        let stack = memory.take_task_stack().unwrap();
        let mut from_fiber = Vec::new();
        // SAFETY: the freshly taken task stack is ours; `ctx` stays pinned until `call` returns.
        unsafe {
            stack.call(|| {
                let len = hirsel_rt_host::entry::hirsel_core_launch_word(&ctx, 1, 0);
                assert_eq!(len, 32);
                from_fiber.extend(
                    (0..len)
                        .map(|i| hirsel_rt_host::entry::hirsel_core_launch_word(&ctx, 2, i) as u8),
                );
            });
        }
        memory.put_task_stack(stack);

        assert_eq!(from_fiber.as_slice(), expected.as_ref());
        assert!(launch.digest_resolved());
        assert!(second.digest_resolved());
        assert_eq!(second.digest(), expected.as_ref());

        let deadline = super::super::now() + 5_000_000_000;
        while !helper_done.load(Ordering::Acquire) {
            assert!(super::super::now() < deadline, "helper unit timed out");
            super::super::park(Some(super::super::now() + 1_000_000));
        }
        assert_eq!(helper_digest.lock().unwrap().as_slice(), expected.as_ref());
    });
}

#[test]
fn untied_park_trim_disposes_empty_spare_slabs_and_retention_decays_cold_stocks() {
    if hirsel_test_platform::process::run_isolated(
        "units::memory::tests::untied_park_trim_disposes_empty_spare_slabs_and_retention_decays_cold_stocks",
    ) {
        return;
    }
    use hirsel_rt_kernel::block;
    use hirsel_rt_kernel::extent::page_bytes;
    use hirsel_rt_kernel::heap::SLAB;
    use hirsel_rt_kernel::task_heap::{RELEASE_DELAY_MS, deferred_trim_bytes};

    const WORKERS: usize = 2;
    let plan = UntiedPlan::derive(
        1,
        WORKERS,
        128 * MIB as u64,
        HostEnvelope {
            memory_limit: Some(1024 * MIB as u64),
            ..HostEnvelope::UNLIMITED
        },
        ReactorChoice::Readiness(hirsel_rt_reactor::Fallback::Planned),
    )
    .unwrap();
    let pollers = hirsel_rt_reactor::slot_readiness_pollers(WORKERS, here).unwrap();
    assert_eq!(
        launch_planned(
            plan,
            pollers,
            &|| {
                // 1. Unspread empty spare slabs across multiple size classes must be
                // detected by `park_trim` and disposed after `RELEASE_DELAY_MS`.
                let ctx = context::with_unit_heap(4 * MIB as u64, context::default_keys());
                let sizes = [24usize, 48, 96, 192, 384, 768];
                let mut slab_bases = Vec::new();
                for &sz in &sizes {
                    let b = block::Block::new(&ctx, Some(sz as u64), sz, 8).unwrap();
                    // SAFETY: freshly allocated writable block of `sz` bytes.
                    unsafe { b.pointer().as_ptr().write_bytes(0x55, sz) };
                    slab_bases.push(b.pointer().addr().get() & !(SLAB - 1));
                    // SAFETY: owning context frees each block once.
                    unsafe { block::free_in(&ctx, b.into_raw(), sz as u64) };
                }
                let heap = ctx.existing_heap().unwrap();
                assert!(
                    unsafe { heap.pending() },
                    "emptied unspread spare heads must arm untied park trim"
                );
                let due = unsafe { heap.park_trim() }
                    .expect("small spare set must defer under DEFERRED_TRIM_CAP_BYTES");
                assert!(deferred_trim_bytes() >= sizes.len() * page_bytes());
                while hirsel_rt_kernel::units::now() <= due {
                    hirsel_rt_kernel::units::park(Some(due + 1_000_000));
                }
                unsafe { heap.finish_park_trim() };
                assert_eq!(deferred_trim_bytes(), 0);
                assert!(
                    !unsafe { heap.pending() },
                    "trimmed untied heap must dispose all empty spare heads"
                );
                // Wait briefly for `hirsel-memory` to finish async `slab.dispose()`.
                let memory = &hirsel_rt_kernel::units::pool().memory;
                let wait_until = hirsel_rt_kernel::units::now() + 2_000_000_000;
                loop {
                    let any_res = slab_bases.iter().any(|&base| unsafe {
                        hirsel_rt_kernel::host::resident_pages(base, SLAB) != 0
                    });
                    if !any_res {
                        break;
                    }
                    assert!(
                        hirsel_rt_kernel::units::now() < wait_until,
                        "disposed empty spare slabs stayed resident"
                    );
                    hirsel_rt_kernel::units::park(Some(
                        hirsel_rt_kernel::units::now() + 10_000_000,
                    ));
                }
                drop(ctx);

                // 2. Cold surplus task stacks in `Memory::retention` must decay even while
                // this Unit stays active (preventing monotonic hold RSS growth).
                let base_retained = memory.retained_used.load(Ordering::Acquire);
                let mut stacks = Vec::new();
                for _ in 0..24 {
                    stacks.push(memory.take_task_stack().unwrap());
                }
                let stack_bytes = stacks[0].committed_bytes();
                for stack in stacks {
                    memory.put_task_stack(stack);
                }
                let peak_retained = memory.retained_used.load(Ordering::Acquire);
                assert!(
                    peak_retained >= base_retained + 20 * stack_bytes,
                    "expected retained stacks to raise retained_used"
                );
                let target_retained = base_retained + 2 * stack_bytes;
                let decay_deadline =
                    hirsel_rt_kernel::units::now() + (4_000 + RELEASE_DELAY_MS as u64) * 1_000_000;
                while memory.retained_used.load(Ordering::Acquire) > target_retained {
                    assert!(
                        hirsel_rt_kernel::units::now() < decay_deadline,
                        "cold retained task stacks did not decay"
                    );
                    // Wake periodically so the pool is not continuously idle, proving
                    // time-based cold decay reclaims surplus even under activity.
                    hirsel_rt_kernel::units::park(Some(
                        hirsel_rt_kernel::units::now() + 40_000_000,
                    ));
                }
                0
            },
            0,
        )
        .unwrap(),
        0,
    );
}
