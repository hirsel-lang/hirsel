use super::*;

#[test]
fn repeated_catches_refund_before_refill_and_abandon_returns_the_last_cell() {
    let mut ctx = started(4096);
    let account = ctx.current.clone();
    let before = ctx.available();
    let reserve = prepared(&mut ctx);
    for round in 0..64 {
        assert_eq!(ctx.available(), before - 32);
        assert_eq!(
            quiet("catch", || step(&mut ctx, reserve, Body::Faults)),
            Outcome::Failed(cause::UNWRAP)
        );
        assert_eq!(ctx.available(), before - 32);
        assert_eq!(step(&mut ctx, reserve, Body::Returns), Outcome::Refused);
        quiet("release", release_held);
        assert_eq!(ctx.available(), before);
        assert_eq!(account.records(), 2, "root and replacement primary");
        assert!(refill(&mut ctx, reserve).entered);
        assert_eq!(ctx.available(), before - 32);
        assert_eq!(
            account.scope_debug().0,
            3,
            "round {round}: reuse vacant slots"
        );
    }

    let mut bound = steps::Slot::new();
    quiet("abandon", || {
        // SAFETY: the live slot stays pinned until abandon unlinks it.
        unsafe {
            assert!(hirsel_core_reserve_enter(&mut ctx, reserve).entered);
            assert!(steps::hirsel_core_step_enter(&mut ctx, bound.get(), LIMIT));
        }
        steps::abandon(&mut ctx);
    });
    assert!(ctx.step_bounds.is_empty());
    assert_eq!(ctx.available(), before - 32);
    drop_reserve(&mut ctx, reserve);
    assert!(!ctx.has_isolates());
    assert_eq!(ctx.available(), before);
    drop(ctx);
    assert_eq!(account.available(), 4096);
    assert_eq!(account.scope_debug(), (3, 1, 0, 0, 0));
}

#[test]
fn escaped_cells_outlive_the_reserve_and_refund_only_their_successor() {
    struct Escaped(Causes);
    // SAFETY: the single owned chain contains only an image-independent
    // diagnostic. Its funding posts to the original Unit on foreign release.
    unsafe impl Send for Escaped {}

    let root = context::new(4096);
    let mut owner =
        context::with_funding(root.current.reserve(2048).unwrap(), context::default_keys());
    causes::task_start(&mut owner).unwrap();
    let before = owner.available();
    let reserve = prepared(&mut owner);
    // P0 escapes first, then A, while B remains the current obligation.
    for index in 1..=2 {
        assert_eq!(
            step(&mut owner, reserve, Body::Faults),
            Outcome::Failed(cause::UNWRAP)
        );
        assert_eq!(owner.available(), before - 32 * index);
        if index == 1 {
            assert!(refill(&mut owner, reserve).entered);
        }
    }
    let (first, second) = HELD.with(|held| {
        let mut chains = held.borrow_mut();
        let second = chains.pop().unwrap();
        let first = chains.pop().unwrap();
        assert!(!std::ptr::eq(
            first.iter().next().unwrap(),
            second.iter().next().unwrap()
        ));
        (first, Escaped(second))
    });
    owner.limit_enter(31).unwrap();
    let refused = refill(&mut owner, reserve);
    assert_eq!(
        (refused.entered, refused.available, owner.available()),
        (false, 31, 31)
    );
    assert_eq!(step(&mut owner, reserve, Body::Returns), Outcome::Refused);
    owner.limit_exit();
    assert_eq!(owner.available(), before - 64);

    owner.limit_enter(32).unwrap();
    assert!(refill(&mut owner, reserve).entered);
    assert_eq!(owner.available(), 0);
    let attempts = owner.current.attempts();
    assert!(refill(&mut owner, reserve).entered);
    assert_eq!(owner.current.attempts(), attempts);
    assert_eq!(owner.available(), 0);
    drop_reserve(&mut owner, reserve);
    assert_eq!(owner.available(), 32);
    owner.limit_exit();
    assert_eq!(owner.available(), before - 64);
    drop(first);
    assert_eq!(owner.available(), before - 32);

    owner.current.task_owner(1);
    owner.current.handover(1);
    drop(owner);
    root.current.drain();
    assert_eq!(root.available(), 4096 - 32);
    std::thread::spawn(move || {
        let escaped = second;
        causes::fill_thread_cells();
        drop(escaped.0);
    })
    .join()
    .unwrap();
    assert_eq!(root.available(), 4096 - 32);
    assert!(root.current.pending());
    root.current.drain();
    assert_eq!(root.available(), 4096);
    root.current.drain();
    assert_eq!(root.available(), 4096);
    assert_eq!(root.current.records(), 1);
    assert!(!root.current.pending());
}

#[test]
fn a_local_unit_cannot_credit_another_tasks_limit_early() {
    let mut ctx = context::new(32);
    let reserve = prepared(&mut ctx);
    ctx.current.task_owner(7);
    drop_reserve(&mut ctx, reserve);
    assert_eq!(ctx.available(), 0);
    assert!(ctx.current.pending_for(7));
    ctx.current.task_owner(0);
    assert_eq!(ctx.available(), 0);
    ctx.current.drain();
    assert_eq!(ctx.available(), 32);
    assert_eq!(ctx.current.records(), 1);
}

#[test]
fn settlement_preserves_rank_ties_and_follows_a_forwarded_payer() {
    let mut ctx = context::new(128);
    ctx.limit_enter(64).unwrap();
    let inner = ctx.current.slot_id();
    let a = prepared(&mut ctx);
    let b = prepared(&mut ctx);
    assert_eq!(ctx.available(), 0);
    drop_reserve(&mut ctx, a);
    assert_eq!(ctx.available(), 32);
    // A tied leaf raised the inner rank, so this union must prefer it.
    ctx.limit_exit();
    assert_eq!(ctx.current.slot_id(), inner);
    assert_eq!(ctx.available(), 96);
    ctx.limit_enter(32).unwrap();
    let c = prepared(&mut ctx);
    assert_eq!(ctx.available(), 0);
    ctx.limit_exit();
    assert_eq!(ctx.current.slot_id(), inner);
    assert_eq!(ctx.current.scope_debug().2, 1);
    assert_eq!(ctx.available(), 64);
    drop_reserve(&mut ctx, c);
    assert_eq!(ctx.available(), 96);
    assert_eq!(ctx.current.scope_debug().2, 0);
    drop_reserve(&mut ctx, b);
    assert_eq!(ctx.available(), 128);
    assert_eq!(ctx.current.records(), 1);
}

#[cfg(all(feature = "prof", feature = "record"))]
#[test]
fn local_settlement_profiles_the_merge_without_a_refund_event() {
    use hirsel_rt_kernel::{
        funding::{Funding, Operations},
        limit::Capacity,
    };

    #[derive(Debug, PartialEq)]
    enum Event {
        Balance(usize, u64),
        Forward(usize, usize),
        Free(bool),
    }
    thread_local! {
        static EVENTS: std::cell::RefCell<Vec<Event>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    struct Observer;
    impl Operations for Observer {
        fn refused(&self, requested: u64, available: u64) -> Capacity {
            Capacity {
                requested,
                available,
            }
        }
        fn slot(&self, slot: usize, available: u64) {
            EVENTS.with(|log| log.borrow_mut().push(Event::Balance(slot, available)));
        }
        fn forward(&self, from: usize, to: usize) {
            EVENTS.with(|log| log.borrow_mut().push(Event::Forward(from, to)));
        }
        fn object_freed(&self, _: *const u8, _: usize, profiled: bool) {
            EVENTS.with(|log| log.borrow_mut().push(Event::Free(profiled)));
        }
        fn before_commit(&self) {
            panic!("unexpected commit")
        }
        fn record_refund(&self, _: u64, _: u64) {
            panic!("unexpected refund event")
        }
        fn poll_after_refund(&self) {
            panic!("unexpected refund poll")
        }
    }
    static OPERATIONS: &dyn Operations = &Observer;
    // SAFETY: this test owns and serializes the whole funding domain.
    let funding = unsafe { Funding::root(32, &OPERATIONS) };
    let mut ctx = context::with_funding(funding, context::default_keys());
    let slot = ctx.limit_record().addr();
    let reserve = prepared(&mut ctx);
    assert_eq!(ctx.available(), 0);
    drop_reserve(&mut ctx, reserve);
    assert_eq!(ctx.available(), 32);
    EVENTS.with(|log| {
        assert_eq!(
            *log.borrow(),
            [
                Event::Balance(slot, 0),
                Event::Balance(slot, 0),
                Event::Forward(slot, slot),
                Event::Free(false),
            ]
        )
    });
}
