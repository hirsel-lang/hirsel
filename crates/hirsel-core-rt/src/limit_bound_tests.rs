use hirsel_rt_kernel::Joined;
use hirsel_rt_kernel::context;
use hirsel_rt_kernel::{Context, block::Block, funding::Payer, limit::Capacity, object_abi};
use std::{cell::Cell, ptr::NonNull};

fn snapshot(context: &Context) -> Vec<String> {
    context.current.snapshot(context.bound_depth)
}

fn exit(context: &mut Context, general: bool) {
    if general {
        context.bound_depth -= 1;
        context.current.exit_for_comparison();
    } else {
        context.limit_exit();
    }
}

#[test]
fn rank_zero_exit_matches_every_general_record_pin_rank_and_inbox() {
    fn run(general: bool, n: usize, zero: bool, nested: bool, foreign: bool) -> Vec<Vec<String>> {
        let mut ctx = context::new(8192);
        let outer = Block::new(&ctx, Some(16), 16, 8).unwrap();
        ctx.limit_enter(4096).unwrap();
        let mut blocks: Vec<_> = (0..n)
            .map(|_| Block::new(&ctx, Some(8), 8, 8).unwrap())
            .collect();
        let zero = zero.then(|| Block::new(&ctx, Some(0), 1, 8).unwrap());
        if nested {
            ctx.limit_enter(1024).unwrap();
            blocks.push(Block::new(&ctx, Some(8), 8, 8).unwrap());
            exit(&mut ctx, general);
        }
        if foreign {
            ctx.current.task_owner(7);
        }
        let mut states = vec![snapshot(&ctx)];
        exit(&mut ctx, general);
        states.push(snapshot(&ctx));
        // Grow while a different bound is current. Admission belongs to the survivor's live payer.
        ctx.limit_enter(512).unwrap();
        if let Some(block) = blocks.first() {
            let replacement = block.replacement(&ctx, Some(24), 24, 8).unwrap();
            states.push(snapshot(&ctx));
            drop(replacement);
        }
        exit(&mut ctx, general);
        states.push(snapshot(&ctx));
        drop(blocks);
        drop(zero);
        ctx.current.drain();
        states.push(snapshot(&ctx));
        drop(outer);
        states.push(snapshot(&ctx));
        states
    }
    for n in [0, 1, 2, 8, 128] {
        for zero in [false, true] {
            for nested in [false, true] {
                for foreign in [false, true] {
                    assert_eq!(
                        run(false, n, zero, nested, foreign),
                        run(true, n, zero, nested, foreign),
                        "n={n} zero={zero} nested={nested} foreign={foreign}"
                    );
                }
            }
        }
    }
}

#[test]
fn charged_parent_boundary_and_outward_growth_keep_exact_room() {
    let mut ctx = context::new(128);
    let outer = Block::new(&ctx, Some(16), 16, 8).unwrap();
    ctx.limit_enter(64).unwrap();
    let survivor = Block::new(&ctx, Some(8), 8, 8).unwrap();
    assert_eq!(ctx.available(), 56);
    ctx.limit_exit();
    assert_eq!(ctx.available(), 104);
    drop(survivor);
    assert_eq!(ctx.available(), 112);
    drop(outer);
    assert_eq!(ctx.available(), 128);
}

struct Foreign(Block);
// SAFETY: exclusive block custody transfers to a thread that only enqueues its refund.
unsafe impl Send for Foreign {}
impl Foreign {
    fn release(self) {
        drop(self.0);
    }
}

#[test]
fn settlement_resolves_again_after_owner_event_and_outer_rank_handover() {
    fn run(general: bool, publish_before_exit: bool) -> Vec<Vec<String>> {
        let mut ctx = context::new(1024);
        ctx.limit_enter(768).unwrap();
        ctx.limit_enter(512).unwrap();
        ctx.limit_enter(256).unwrap();
        let kept = Block::new(&ctx, Some(8), 8, 8).unwrap();
        let sent = Foreign(Block::new(&ctx, Some(16), 16, 8).unwrap());
        // First lookup resolves to the inner scope. It cannot be retained across the next events.
        let _ = unsafe { kept.payer() }.canonical();
        if publish_before_exit {
            std::thread::spawn(move || sent.release()).joined();
        } else {
            exit(&mut ctx, general);
            std::thread::spawn(move || sent.release()).joined();
        }
        let mut states = vec![snapshot(&ctx)];
        ctx.current.drain();
        states.push(snapshot(&ctx));
        if publish_before_exit {
            exit(&mut ctx, general);
        }
        exit(&mut ctx, general);
        exit(&mut ctx, general); // repeated outward handover keeps the rank winner
        states.push(snapshot(&ctx));
        let grown = kept.replacement(&ctx, Some(32), 32, 8).unwrap();
        states.push(snapshot(&ctx));
        drop(kept);
        drop(grown);
        states.push(snapshot(&ctx));
        assert_eq!(ctx.available(), 1024);
        states
    }
    for before in [false, true] {
        assert_eq!(run(false, before), run(true, before));
    }
}

#[test]
fn forwarded_lexical_parent_uses_the_unchanged_general_union() {
    fn run(general: bool) -> Vec<Vec<String>> {
        let root = hirsel_rt_kernel::limit::Scheduler::root(1024);
        let outer = root.reserve(512).unwrap();
        let child = outer.reserve(256).unwrap();
        // SAFETY: this owner is closing its live reservation.
        unsafe { outer.end() };
        let mut ctx = context::with_funding(child, context::default_keys());
        ctx.bound_depth = 1;
        let kept = Block::new(&ctx, Some(8), 8, 8).unwrap();
        let mut states = vec![snapshot(&ctx)];
        exit(&mut ctx, general);
        states.push(snapshot(&ctx));
        drop(kept);
        states.push(snapshot(&ctx));
        assert_eq!(root.available(), 1024);
        states
    }
    assert_eq!(run(false), run(true));
}

#[test]
fn a_join_result_grows_from_the_joiners_bound_while_its_funder_is_live() {
    use crate::tasks_tests::{layout, run, value};
    use hirsel_rt_kernel::{
        abi::*,
        channel::*,
        tasks::{
            REFUND, SPAWN, checkpoint, hirsel_core_check_cancel, hirsel_core_join,
            hirsel_core_spawn,
        },
    };
    use std::mem::MaybeUninit;

    #[repr(C)]
    struct List {
        data: NonNull<u8>,
        len: u64,
        capacity: u64,
    }

    struct Send {
        sender: *mut Channel,
        check: *const Cell<bool>,
    }

    unsafe extern "C" fn sibling(context: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: S owns the list until the channel takes it and keeps its limit live.
        unsafe {
            let Send { sender, check } = input.cast::<Send>().read();
            let data = Block::new(&*context, Some(32), 32, 8).unwrap().into_raw();
            data.cast::<[u64; 4]>().write([0, 1, 2, 3]);
            let mut list = List {
                data,
                len: 4,
                capacity: 4,
            };
            assert!(hirsel_core_send(context, sender, (&raw mut list).cast(), 1).transferred);
            hirsel_core_sender_drop(sender);
            while !(*check).get() {
                checkpoint();
            }
            let before = (*context).available();
            hirsel_core_check_cancel(context, 2);
            let credited = (*context).available() - before;
            out.cast::<(u64, u64)>().write((before, credited));
        }
        0
    }

    unsafe extern "C" fn relay(context: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: C owns the receiver and returns the received owning carrier.
        unsafe {
            let receiver = input.cast::<*mut Channel>().read();
            assert!(hirsel_core_receive(context, receiver, out, 3).transferred);
            assert_eq!(hirsel_core_receiver_drop(context, receiver), 0);
        }
        0
    }

    unsafe extern "C" fn parent(context: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: P moves endpoints once and joins both handles before returning.
        unsafe {
            let bytes = input.cast::<u64>().read();
            let checked = Cell::new(false);
            let q = hirsel_core_channel_new(context, 1, value::<List>(24), 0);
            let mut send = Send {
                sender: q.sender,
                check: &checked,
            };
            let s = hirsel_core_spawn(
                context,
                0,
                128,
                (&raw mut send).cast(),
                sibling,
                layout::<Send, (u64, u64)>(16),
                0,
            );
            let mut receiver = q.receiver;
            let c = hirsel_core_spawn(
                context,
                0,
                0,
                (&raw mut receiver).cast(),
                relay,
                layout::<*mut Channel, List>(24),
                0,
            );
            let mut joined = MaybeUninit::<List>::uninit();
            assert_eq!(
                hirsel_core_join(context, c.task, joined.as_mut_ptr().cast(), 4).kind,
                0
            );
            let mut list = joined.assume_init();
            let old = list.data;
            assert!(!hirsel_core_limit_enter(context, bytes).pointer.is_null());
            let grew = hirsel_rt_kernel::growth::replace(
                &*context,
                (&raw mut list).cast(),
                64,
                8,
                64,
                8,
                32,
                32,
                false,
                hirsel_rt_kernel::block::PLAIN,
                true,
            );
            let paid = match grew {
                Ok(data) => {
                    let keeps_prefix = data.cast::<[u64; 4]>().read() == [0, 1, 2, 3];
                    data.cast::<u64>().as_ptr().add(4).write(4);
                    bytes == 64 && list.capacity == 8 && keeps_prefix && (*context).available() == 0
                }
                Err(cap) => {
                    bytes == 32
                        && cap
                            == Capacity {
                                requested: 64,
                                available: 32,
                            }
                        && list.data == old
                        && list.capacity == 4
                        && old.cast::<[u64; 4]>().read() == [0, 1, 2, 3]
                }
            };
            object_abi::hirsel_core_limit_exit(context);
            checked.set(true);
            let mut balance = (0u64, 0u64);
            assert_eq!(
                hirsel_core_join(context, s.task, (&raw mut balance).cast(), 5).kind,
                0
            );
            drop(Block::from_raw(list.data, list.capacity * 8));
            out.cast::<u64>().write(u64::from(
                paid && balance == (96, if bytes == 64 { 32 } else { 0 }),
            ));
        }
        0
    }

    for bytes in [32u64, 64] {
        let (paid, events) = run(parent, bytes);
        assert_eq!(paid, 1, "P's bound has {bytes} bytes");
        let sibling = events.iter().find(|e| e.kind == SPAWN).unwrap().object;
        let refunds = events
            .iter()
            .filter(|e| e.kind == REFUND && e.task == 0 && e.object == sibling && e.value == 32);
        assert_eq!(refunds.count(), usize::from(bytes == 64));
    }
}
#[test]
fn flow_stage_refuses_an_item_that_cannot_enter_the_copied_bound() {
    use crate::flow::{Failure, Halt, Pull, Reference, StageCharge};

    let mut context = context::new(10_000);
    let mut flow = Reference::<u64>::default();
    let sink = flow.sink().unwrap();
    let mut bound = hirsel_rt_kernel::steps::Slot::new();
    // SAFETY: the fixture owns the context and closes the bound after wiring.
    assert!(unsafe {
        hirsel_rt_kernel::steps::hirsel_core_step_enter(&mut context, bound.get(), 2500)
    });
    let stage = flow
        .stage(
            &context,
            sink,
            4,
            StageCharge {
                output: 8,
                working: 0,
                state: 8,
                item_steps: 1000,
            },
            |private, _, value| {
                private.steps -= 900;
                Ok(Some(*value))
            },
        )
        .unwrap();
    // SAFETY: no parent steps elapsed inside the fixture's wiring bound.
    unsafe { hirsel_rt_kernel::steps::hirsel_core_step_leave(&mut context) };
    let input = flow.port(&context, stage, 4, 8).unwrap();
    for x in 1..=3 {
        flow.push(input, x, x).unwrap();
    }
    flow.end(input).unwrap();
    assert_eq!(flow.next(sink), Ok(Pull::Item(1, 0, 1)));
    assert_eq!(flow.next(sink), Ok(Pull::Item(2, 0, 2)));
    assert_eq!(flow.next(sink), Ok(Pull::Dropped(0, 3)));
    assert_eq!(
        flow.finish(),
        Err(Failure {
            stage: 0,
            key: 3,
            halt: Halt::OutOfTime
        })
    );
}

#[test]
fn a_frame_charge_returns_to_its_limit_after_a_scope_outranks_the_body_record() {
    // A body admits frame bytes, then a nested scope whose block survives it
    // merges into a bound scope (rank 1) whose result survives it, so that scope's exit makes its
    // record lead the body's limit (MEM-20, union by rank). Frame bytes have no block naming a
    // record, so the refund goes to that limit and no record keeps or owes
    // any of them: each record holds exactly what its live blocks hold.
    let mut ctx = context::new(8192);
    let full = ctx.available();
    let body = unsafe { ctx.current.payer() };
    let held = unsafe { (*body.record_pointer()).outstanding };
    // SAFETY: the fixture owns its live context.
    let admitted = unsafe { object_abi::hirsel_core_frame_admit(&ctx, 48, false) };
    assert!(!admitted.pointer.is_null());
    ctx.limit_enter(4096).unwrap();
    let scope = unsafe { ctx.current.payer() };
    let result = Block::new(&ctx, Some(16), 16, 8).unwrap();
    ctx.limit_enter(64).unwrap();
    let inner = Block::new(&ctx, Some(16), 16, 8).unwrap();
    ctx.limit_exit();
    drop(inner);
    ctx.limit_exit();
    assert!(
        unsafe { ctx.current.payer() } == scope,
        "the scope's record leads"
    );
    // SAFETY: the same body returns the 48 bytes it admitted.
    unsafe { object_abi::hirsel_core_frame_refund(&ctx, 48) };
    drop(result);
    assert_eq!(ctx.available(), full);
    for (is_body, outstanding) in body.outstanding_by_slot() {
        let expected = if is_body { held } else { 0 };
        assert_eq!(outstanding, expected);
    }
}

#[test]
fn payer_record_pointer_preserves_full_slot_provenance() {
    let ctx = context::new(4096);
    let payer = unsafe { ctx.current.payer() };
    // Round-trip through `record_pointer` -> `from_current` (the path used by
    // `Region::refund` and C-ABI limit record callers) and dereference fields
    // beyond `LimitRecord` (`slot.domain`, `slot.links`) under Stacked Borrows.
    let round_tripped = unsafe { Payer::from_current(payer.record_pointer()) };
    round_tripped.admit(Some(64)).unwrap();
    assert_eq!(round_tripped.usage(), (64, 4096));
    round_tripped.refund(64);
    assert_eq!(round_tripped.usage(), (0, 4096));
}

/// MEM-20 / MEM-24 law for multi-level `Payer::settle` resolution and path
/// compression: settling across deep nested scope chains (both same-task and
/// cross-task) resolves the exact root once, compresses safely, and settles
/// every byte and zero-pin with zero charge drift.
#[test]
fn nested_multi_level_payer_settle_compresses_and_preserves_exact_balances() {
    use crate::tasks_tests::{layout, run, value};
    use hirsel_rt_kernel::{
        block,
        channel::*,
        tasks::{hirsel_core_join, hirsel_core_spawn},
    };
    use std::mem::MaybeUninit;

    // 1. Same-task 6-level nested scope chain with survivors at every level.
    const CAPACITY: u64 = 4096;
    let mut ctx = context::new(CAPACITY);
    let mut blocks: Vec<(NonNull<u8>, u64)> = Vec::new();
    let mut total_charged = 0u64;
    for level in 1..=6u64 {
        ctx.limit_enter(ctx.available() - 32).unwrap();
        let c1 = level * 8;
        let c2 = level * 16;
        blocks.push((
            Block::new(&ctx, Some(c1), c1 as usize, 8)
                .unwrap()
                .into_raw(),
            c1,
        ));
        blocks.push((
            Block::new(&ctx, Some(c2), c2 as usize, 8)
                .unwrap()
                .into_raw(),
            c2,
        ));
        blocks.push((Block::new(&ctx, Some(0), 8, 8).unwrap().into_raw(), 0));
        total_charged += c1 + c2;
    }
    for _ in 0..6 {
        ctx.limit_exit();
    }
    assert_eq!(ctx.available(), CAPACITY - total_charged);

    let mut remaining = total_charged;
    // Free from deepest to shallowest, mixing context and detached free paths.
    for (index, (ptr, charge)) in blocks.into_iter().rev().enumerate() {
        // SAFETY: exclusive ownership and exact charge from allocation above.
        unsafe {
            match index % 4 {
                0 => block::free_in(&ctx, ptr, charge),
                1 => object_abi::hirsel_core_free_value(&ctx, ptr, charge),
                2 => object_abi::hirsel_core_free_box(&ctx, ptr, charge),
                _ => block::free(ptr, charge),
            }
        }
        remaining -= charge;
        assert_eq!(ctx.available(), CAPACITY - remaining);
    }
    assert_eq!(ctx.available(), CAPACITY);
    assert_eq!(ctx.current.zero_pins(), 0);

    // 2. Cross-task multi-level nested scope chain under MEM-20.
    struct Channels {
        to_parent: *mut Channel,
        ack: *mut Channel,
    }
    #[derive(Clone, Copy)]
    struct DeepBlocks {
        items: [(NonNull<u8>, u64); 5],
    }

    unsafe extern "C" fn child_nested(context: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: child owns its context and channel endpoints.
        unsafe {
            let ch = input.cast::<Channels>().read();
            let start = (*context).available();
            // Build a 4-level forwarded chain with survivors at every level.
            (*context).limit_enter(1024).unwrap();
            let s1 = Block::new(&*context, Some(8), 8, 8).unwrap().into_raw();
            (*context).limit_enter(512).unwrap();
            let s2 = Block::new(&*context, Some(8), 8, 8).unwrap().into_raw();
            (*context).limit_enter(256).unwrap();
            let s3 = Block::new(&*context, Some(8), 8, 8).unwrap().into_raw();
            (*context).limit_enter(128).unwrap();
            let leaf_a = Block::new(&*context, Some(16), 16, 8).unwrap().into_raw();
            let leaf_b = Block::new(&*context, Some(24), 24, 8).unwrap().into_raw();
            for _ in 0..4 {
                (*context).limit_exit();
            }
            assert_eq!((*context).available(), start - 64);

            let mut msg = DeepBlocks {
                items: [(leaf_a, 16), (leaf_b, 24), (s3, 8), (s2, 8), (s1, 8)],
            };
            assert!(hirsel_core_send(context, ch.to_parent, (&raw mut msg).cast(), 1).transferred);
            let mut done = MaybeUninit::<u64>::uninit();
            assert!(hirsel_core_receive(context, ch.ack, done.as_mut_ptr().cast(), 2).transferred);
            // Waking from receive drained child's inbox: all 64 bytes returned.
            assert_eq!((*context).available(), start);
            hirsel_core_sender_drop(ch.to_parent);
            assert_eq!(hirsel_core_receiver_drop(context, ch.ack), 0);
            out.cast::<u64>().write(1);
        }
        0
    }

    unsafe extern "C" fn parent_nested(context: *mut Context, out: *mut u8, _: *mut u8) -> u8 {
        // SAFETY: parent owns its context and spawns child_nested.
        unsafe {
            let start = (*context).available();
            let q_blocks = hirsel_core_channel_new(context, 1, value::<DeepBlocks>(64), 0);
            let q_ack = hirsel_core_channel_new(context, 1, value::<u64>(0), 0);
            let mut ch = Channels {
                to_parent: q_blocks.sender,
                ack: q_ack.receiver,
            };
            let child = hirsel_core_spawn(
                context,
                0,
                4096,
                (&raw mut ch).cast(),
                child_nested,
                layout::<Channels, u64>(8),
                0,
            );
            let mut msg = MaybeUninit::<DeepBlocks>::uninit();
            assert!(
                hirsel_core_receive(context, q_blocks.receiver, msg.as_mut_ptr().cast(), 1)
                    .transferred
            );
            let msg = msg.assume_init();
            let before = (*context).available();
            // Free deepest blocks first (compressing child's 4-level chain while
            // routing refunds to child's inbox), then intermediate levels.
            for (index, (ptr, charge)) in msg.items.into_iter().enumerate() {
                if index % 2 == 0 {
                    block::free_in(&*context, ptr, charge);
                } else {
                    object_abi::hirsel_core_free_value(context, ptr, charge);
                }
                assert_eq!((*context).available(), before);
            }
            let mut signal = 1u64;
            assert!(
                hirsel_core_send(context, q_ack.sender, (&raw mut signal).cast(), 2).transferred
            );
            let mut child_ok = 0u64;
            assert_eq!(
                hirsel_core_join(context, child.task, (&raw mut child_ok).cast(), 3).kind,
                0
            );
            assert_eq!(child_ok, 1);
            hirsel_core_sender_drop(q_ack.sender);
            assert_eq!(hirsel_core_receiver_drop(context, q_blocks.receiver), 0);
            (*context).current.drain();
            assert_eq!((*context).available(), start);
            out.cast::<u64>().write(start);
        }
        0
    }

    let (start, _) = run(parent_nested, ());
    assert!(start >= 4096);
}
