use super::*;
use hirsel_core_layout::event::STEP_SLICE;
use hirsel_rt_kernel::{
    steps::{SLICE, Slot, hirsel_core_step_catch, hirsel_core_step_enter, hirsel_core_step_leave},
    tasks::{
        self, Event, SchedulerProvider,
        layout::{TaskLayout, ValueLayout},
    },
};

const BUDGET: u64 = 2 * SLICE + 11;
const SPARE: u64 = 17;
thread_local! {
    static FIBER_CALLS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    static SLICES: Cell<usize> = const { Cell::new(0) };
    static PEER: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn note(alloc: u64, free: u64) {
    let (a, f) = FIBER_CALLS.get();
    FIBER_CALLS.set((a + alloc, f + free));
}

unsafe extern "C" fn event(_: *mut u8, event: Event) {
    if event.kind == STEP_SLICE {
        assert!(!lock_count::on_watched_stack());
        assert_eq!((event.task, event.value), (1, 65_536));
        assert_eq!(SLICES.get(), PEER.get());
        SLICES.set(SLICES.get() + 1);
        // Positive control: an allocating observer on this very thread.
        drop(std::hint::black_box(Box::new(event)));
    }
}

fn slots(ctx: &Context) -> [(usize, u64); 3] {
    let mut bounds = ctx.step_bounds.iter();
    let ids = std::array::from_fn(|_| {
        let bound = bounds.next().unwrap();
        (std::ptr::from_ref(bound).addr(), bound.id())
    });
    assert!(bounds.next().is_none());
    ids
}

unsafe fn turn(ctx: *mut Context, number: usize) {
    // SAFETY: the active child owns the native window and its three live scopes.
    unsafe {
        let before = slots(&*ctx);
        let passes = tasks::WAKE_PASSES.get();
        let calls = CALLS.get();
        #[cfg(feature = "record")]
        let locks = lock_count::taken();
        assert_eq!((*ctx).steps, 65_536);
        for _ in 1..SLICE {
            (*ctx).steps -= 1;
        }
        assert_eq!(SLICES.get(), number - 1);
        (*ctx).steps -= 1;
        assert_eq!(steps::hirsel_core_step_out(ctx, 19), 0);
        assert_eq!((SLICES.get(), PEER.get()), (number, number));
        assert_eq!(tasks::WAKE_PASSES.get() - passes, 2);
        assert_eq!(slots(&*ctx), before);
        assert_eq!(
            steps::remaining(&*ctx),
            Some((2 - number as u64) * SLICE + 5)
        );
        assert!(CALLS.get().0 > calls.0 && CALLS.get().1 > calls.1);
        #[cfg(feature = "record")]
        if tasks::provider_group().is_some() {
            assert!(lock_count::taken() > locks, "tape lock outside fiber");
        }
    }
}

unsafe extern "C" fn child(ctx: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: spawn moved the body here. Both frame slots stay live until popped.
    unsafe {
        let body = input.cast::<Body>().read();
        let room = (*ctx).available();
        let (_, low, high) = hirsel_rt_kernel::fiber::guarded();
        lock_count::watch(low, high);
        let reserve = prepared(&mut *ctx);
        assert!(lock_count::on_watched_stack() && FIBER_CALLS.get().0 > 0);
        assert_eq!((*ctx).available(), room - 32);
        if body == Body::Returns {
            let other = prepared(&mut *ctx);
            std::thread::spawn(move || drop_reserve(&mut started(4096), other))
                .join()
                .unwrap();
            assert!((*ctx).current.pending());
            assert_eq!((*ctx).available(), room - 64);
        }
        let mut step = Slot::new();
        let mut nested = Slot::new();
        let calls = FIBER_CALLS.get();
        let locks = lock_count::on_stack();
        assert_eq!(
            hirsel_core_contain_enter(ctx, step.get(), 2, reserve, BUDGET, 0).layers,
            2
        );
        assert!(hirsel_core_step_enter(ctx, nested.get(), 2 * SLICE + 5));
        if body == Body::Returns {
            assert_eq!((*ctx).available(), room - 64);
        }
        turn(ctx, 1);
        assert_eq!((*ctx).available(), room - 32);
        assert!((*ctx).causes.is_empty());
        match body {
            Body::Faults => causes::record(&mut *ctx, Cause::new(cause::UNWRAP, 31)),
            Body::Cancelled => assert!(!steps::contained_checkpoint(ctx, 37)),
            _ => {}
        }
        turn(ctx, 2);
        match body {
            Body::Returns | Body::TimesOut => {
                hirsel_core_step_leave(ctx);
                assert_eq!(steps::remaining(&*ctx), Some(11));
                if body == Body::TimesOut {
                    assert!(!steps::take_many(ctx, 12, 41));
                    let caught = hirsel_core_step_catch(ctx);
                    assert!(caught.caught && caught.site == 41);
                    hirsel_core_reserve_leave(ctx, reserve);
                } else {
                    hirsel_core_contain_leave(ctx, 0x42);
                }
            }
            Body::Faults | Body::Cancelled => {
                for _ in 0..2 {
                    assert!(!hirsel_core_step_catch(ctx).caught);
                }
                let caught = hirsel_core_reserve_catch(ctx, reserve);
                if body == Body::Faults {
                    assert_eq!(caught.status, 0);
                    assert_eq!(held(caught.causes), Outcome::Failed(cause::UNWRAP));
                    assert!(!hirsel_core_reserve_enter(ctx, reserve).entered);
                } else {
                    assert_eq!(caught.status, 1);
                    assert!(caught.causes.is_null());
                }
            }
        }
        assert!(!(*ctx).has_isolates());
        assert_eq!(FIBER_CALLS.get(), calls, "fiber allocations and frees");
        assert_eq!(lock_count::on_stack(), locks, "fiber locks");
        lock_count::watch(0, 0);
        release_held();
        drop_reserve(&mut *ctx, reserve);
        if body == Body::Cancelled {
            return 1;
        }
        out.write(23);
        0
    }
}

#[derive(Clone, Copy)]
struct Case {
    body: Body,
    #[cfg(feature = "record")]
    tape: Option<(
        hirsel_rt_kernel::provider::Provider,
        u64,
        hirsel_core_rt::tape::Mode,
    )>,
}

unsafe extern "C" fn root(ctx: *mut Context, out: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: the caller pins the case through join and the bound through leave.
    unsafe {
        let mut case = input.cast::<Case>().read();
        #[cfg(feature = "record")]
        let tape = case
            .tape
            .map(|(provider, dir, mode)| open(provider, dir, mode));
        let mut outer = Slot::new();
        assert!(hirsel_core_step_enter(ctx, outer.get(), BUDGET + SPARE));
        let layout = TaskLayout {
            input: ValueLayout {
                bytes: size_of::<Body>(),
                align: align_of::<Body>(),
                logical: 0,
                clean: None,
            },
            result: ValueLayout {
                bytes: 1,
                align: 1,
                logical: 1,
                clean: None,
            },
        };
        let handle =
            tasks::hirsel_core_spawn(ctx, 0, 4096, (&raw mut case.body).cast(), child, layout, 0)
                .task;
        assert!(!handle.is_null());
        for n in 1..=2 {
            tasks::checkpoint();
            assert_eq!(SLICES.get(), n);
            assert_eq!(steps::remaining(&*ctx), Some(SPARE));
            PEER.set(n);
            if n == 1 && case.body == Body::Cancelled {
                tasks::hirsel_core_cancel(ctx, handle);
            }
        }
        let mut answer = 0u8;
        let result = tasks::hirsel_core_join(ctx, handle, &raw mut answer, 43);
        assert_eq!(result.status, 0);
        if case.body == Body::Cancelled {
            assert_eq!((result.kind, answer), (2, 0));
            let chain = Causes::from_raw(result.causes);
            assert!(
                chain
                    .iter()
                    .map(|c| (c.kind(), c.site))
                    .eq([(cause::CANCELLED, 37)])
            );
        } else {
            assert_eq!((result.kind, answer), (0, 23));
            assert!(result.causes.is_null());
        }
        let refund = if case.body == Body::TimesOut { 0 } else { 11 };
        assert_eq!(steps::remaining(&*ctx), Some(SPARE + refund));
        hirsel_core_step_leave(ctx);
        assert!((*ctx).step_bounds.is_empty());
        #[cfg(feature = "record")]
        if let Some(tape) = tape {
            tape.end(&hirsel_core_rt::tape::format::Ending::returned(&[23]))
                .unwrap();
        }
        out.write(23);
    }
    0
}

fn run(mut case: Case) {
    SLICES.set(0);
    PEER.set(0);
    FIBER_CALLS.set((0, 0));
    let mut ctx = started(1 << 20);
    let room = ctx.available();
    let mut result = 0u8;
    let provider = SchedulerProvider {
        event: Some(event),
        ..Default::default()
    };
    // SAFETY: the tied scheduler copies Case and returns one byte.
    let status = unsafe {
        tasks::run_root(
            &mut ctx,
            root,
            (&raw mut case).cast(),
            &raw mut result,
            size_of::<Case>(),
            1,
            provider,
        )
    };
    assert_eq!((status, result, SLICES.get(), PEER.get()), (0, 23, 2, 2));
    assert_eq!(ctx.available(), room);
}

#[test]
fn prepared_fiber_turns_with_nested_bounds_and_pending_cleanup() {
    for body in [Body::Returns, Body::TimesOut, Body::Faults, Body::Cancelled] {
        run(Case {
            body,
            #[cfg(feature = "record")]
            tape: None,
        });
    }
}

#[cfg(feature = "record")]
use hirsel_core_rt::tape::{
    Expect, Mode, Tape,
    format::{Blocks, Chooser, Decoder, END, Frame, Header, TapeKind},
};

#[cfg(feature = "record")]
unsafe fn open(provider: hirsel_rt_kernel::provider::Provider, dir: u64, mode: Mode) -> Tape {
    let header = Header {
        kind: TapeKind::Call,
        tape_id: [3; 16],
        identity: b"turn".to_vec(),
        revision: [4; 32],
        charge_policy: 0,
        limit: 1 << 20,
        bound: 0,
        chooser: Chooser::Fifo,
        arg: Vec::new(),
    };
    let expect = Expect {
        identity: &header.identity,
        charge_policy: 0,
        limit: header.limit,
        arg: None,
        across: false,
    };
    // SAFETY: the tied root holds the directory and provider through tape.end.
    unsafe {
        Tape::open(
            header.revision,
            (provider, dir),
            b"turn",
            mode,
            &header,
            &expect,
        )
    }
    .unwrap()
    .0
}

#[cfg(feature = "record")]
#[test]
fn prepared_fiber_records_and_replays_both_cleanup_turns() {
    use std::{fs::File, io::Read};
    let temp = tempfile::tempdir().unwrap();
    let sink = || File::create("/dev/null").unwrap().into();
    let mut host = Box::new(hirsel_rt_host::os::OsProvider::new(sink(), sink()));
    let dir = host.grant(temp.path()).unwrap();
    for mode in [Mode::Record, Mode::Replay] {
        run(Case {
            body: Body::Faults,
            tape: Some((host.provider(), dir, mode)),
        });
    }
    let mut file = File::open(temp.path().join("turn")).unwrap();
    let (mut blocks, _) = Blocks::open(|buf| file.read(buf)).unwrap();
    let mut decoder = Decoder::default();
    let mut sliced = Vec::new();
    while let Some((flags, payload)) = blocks.next(|buf| file.read(buf)).unwrap() {
        for frame in decoder.block(payload, flags & END != 0).unwrap() {
            if let Frame::Turn {
                task, slice: true, ..
            } = frame
            {
                sliced.push(task);
            }
        }
    }
    assert_eq!(sliced, [0, 0]);
}
