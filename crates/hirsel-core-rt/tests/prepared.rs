//! Prepared steps (1B): a step entered through its reserve makes no allocator
//! call, free or mutex acquisition on its own thread, on success, failure,
//! timeout, cancellation and refusal, and its cell's charge stays exact.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use hirsel_rt_kernel::{
    Context,
    cause::{self, Cause},
    causes::{self, Causes},
    context,
    isolate::*,
    lock_count,
    reserve::*,
    steps,
};

struct Counting;

thread_local! {
    /// Allocator entries (alloc, alloc_zeroed, realloc) and frees on this thread.
    static CALLS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

fn note(alloc: u64, free: u64) {
    let _ = CALLS.try_with(|c| {
        let (a, f) = c.get();
        c.set((a + alloc, f + free));
    });
}

// SAFETY: forwards every call to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(1, 0);
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(1, 0);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(1, 0);
        unsafe { System.realloc(p, layout, size) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        note(0, 1);
        unsafe { System.dealloc(p, layout) }
    }
}

hirsel_guard::install!(Counting: Counting);

/// Run `f` and require that it made no allocator call, free or lock on this thread.
#[track_caller]
fn quiet<R>(what: &str, f: impl FnOnce() -> R) -> R {
    let (a, f0) = CALLS.with(Cell::get);
    let locks = lock_count::taken();
    let out = f();
    let (a1, f1) = CALLS.with(Cell::get);
    let taken = lock_count::taken() - locks;
    assert_eq!(
        (a1 - a, f1 - f0, taken),
        (0, 0, 0),
        "{what}: allocs, frees, locks"
    );
    out
}

const LIMIT: u64 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    Returns,
    Faults,
    TimesOut,
    Cancelled,
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Refused,
    Returned,
    TimedOut,
    /// The caught chain's single cause kind.
    Failed(u8),
    Cancelled,
}

/// One prepared step as the lowering drives it: the reserve's isolate around
/// the step's own bound around the entry's body.
fn step(context: &mut Context, reserve: u64, body: Body) -> Outcome {
    // SAFETY: the fixture owns the context and reserve exclusively and pairs rows.
    unsafe {
        let enter = hirsel_core_reserve_enter(context, reserve);
        if !enter.entered {
            // The lowering reads every refusal as the spent variant.
            assert_eq!(enter.available, 0);
            return Outcome::Refused;
        }
        assert!(steps::hirsel_core_step_enter(context, LIMIT));
        match body {
            Body::Returns => {
                steps::hirsel_core_step_leave(context);
                hirsel_core_reserve_leave(context, reserve);
                Outcome::Returned
            }
            Body::TimesOut => {
                context.steps -= LIMIT as i64 + 1;
                assert_eq!(steps::hirsel_core_step_out(context, 9), 1);
                assert!(steps::hirsel_core_step_catch(context).caught);
                hirsel_core_reserve_leave(context, reserve);
                Outcome::TimedOut
            }
            Body::Faults | Body::Cancelled => {
                let kind = if body == Body::Faults {
                    cause::UNWRAP
                } else {
                    cause::CANCELLED
                };
                causes::record(context, Cause::new(kind, 7));
                steps::hirsel_core_step_leave(context);
                let caught = hirsel_core_reserve_catch(context, reserve);
                if caught.status == 1 {
                    assert!(caught.causes.is_null());
                    return Outcome::Cancelled;
                }
                held(caught.causes)
            }
        }
    }
}

thread_local! {
    /// Caught chains the owner holds until it releases them outside service.
    static HELD: std::cell::RefCell<Vec<Causes>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn held(raw: *mut causes::Cell) -> Outcome {
    // SAFETY: a status-0 catch transfers the complete owned chain once.
    let chain = unsafe { Causes::from_raw(raw) };
    let kind = {
        let mut kinds = chain.iter().map(|c| c.kind());
        let kind = kinds.next().expect("a caught cause");
        assert!(kinds.next().is_none(), "one caught cause");
        kind
    };
    // The fixture's own bookkeeping is preallocated; holding is not a release.
    HELD.with(|h| h.borrow_mut().push(chain));
    Outcome::Failed(kind)
}

fn release_held() {
    HELD.with(|h| h.borrow_mut().clear());
}

fn started(limit: u64) -> Context {
    let mut context = context::new(limit);
    causes::task_start(&mut context).unwrap();
    HELD.with(|h| h.borrow_mut().reserve(16));
    context
}

fn prepared(context: &mut Context) -> u64 {
    // SAFETY: the fixture owns its context.
    unsafe {
        let reserve = hirsel_core_reserve_new(context);
        assert!(hirsel_core_reserve_refill(context, reserve).entered);
        reserve
    }
}

fn refill(context: &mut Context, reserve: u64) -> IsolateEnter {
    // SAFETY: the fixture owns its context and reserve.
    unsafe { hirsel_core_reserve_refill(context, reserve) }
}

fn drop_reserve(context: &mut Context, reserve: u64) {
    // SAFETY: the fixture owns its reserve and uses it no more.
    unsafe { hirsel_core_reserve_drop(context, reserve) }
}

#[test]
fn prepared_steps_make_no_allocator_call_free_or_lock() {
    let mut context = started(1 << 20);
    let reserve = prepared(&mut context);
    let ctx = &mut context;
    let first = quiet("first step", || step(ctx, reserve, Body::Returns));
    assert_eq!(first, Outcome::Returned);
    for _ in 0..64 {
        assert_eq!(
            quiet("warm step", || step(ctx, reserve, Body::Returns)),
            Outcome::Returned
        );
    }
    assert_eq!(
        quiet("timeout", || step(ctx, reserve, Body::TimesOut)),
        Outcome::TimedOut
    );
    assert_eq!(
        quiet("after timeout", || step(ctx, reserve, Body::Returns)),
        Outcome::Returned
    );
    assert_eq!(
        quiet("caught failure", || step(ctx, reserve, Body::Faults)),
        Outcome::Failed(cause::UNWRAP)
    );
    // A held error spent the reserve: the next step is refused before entry.
    let causes_before = ctx.causes.iter().count();
    assert_eq!(
        quiet("held error", || step(ctx, reserve, Body::Returns)),
        Outcome::Refused
    );
    assert_eq!(ctx.causes.iter().count(), causes_before);
    assert!(refill(ctx, reserve).entered);
    assert_eq!(
        quiet("after refill", || step(ctx, reserve, Body::Returns)),
        Outcome::Returned
    );
    for _ in 0..8 {
        assert_eq!(
            quiet("repeated failure", || step(ctx, reserve, Body::Faults)),
            Outcome::Failed(cause::UNWRAP)
        );
        assert!(refill(ctx, reserve).entered);
    }
    // Cancellation passes through with the task's cell: the task is now unwinding.
    assert_eq!(
        quiet("cancellation", || step(ctx, reserve, Body::Cancelled)),
        Outcome::Cancelled
    );
    let passed = std::mem::take(&mut ctx.causes);
    assert_eq!(
        passed.iter().map(|c| c.kind()).collect::<Vec<_>>(),
        [cause::CANCELLED]
    );
    drop(passed);
    release_held();
    drop_reserve(ctx, reserve);
}

#[test]
fn a_step_nested_in_outer_scopes_stays_quiet() {
    let mut context = started(1 << 20);
    let ctx = &mut context;
    // SAFETY: the fixture pairs every ordinary row it opens.
    unsafe {
        assert!(hirsel_core_isolate_enter(ctx).entered);
        assert!(steps::hirsel_core_step_enter(ctx, 10_000));
        assert!(steps::hirsel_core_step_enter(ctx, 5_000));
    }
    // Prepared at this depth: the step's own bound is the third and fits in place.
    let reserve = prepared(ctx);
    for body in [Body::Returns, Body::TimesOut, Body::Faults] {
        let outcome = quiet("nested step", || step(ctx, reserve, body));
        assert_ne!(outcome, Outcome::Refused, "{body:?}");
        assert!(refill(ctx, reserve).entered);
    }
    // SAFETY: closes the ordinary rows opened above.
    unsafe {
        steps::hirsel_core_step_leave(ctx);
        steps::hirsel_core_step_leave(ctx);
        hirsel_core_isolate_leave(ctx);
    }
    release_held();
    drop_reserve(ctx, reserve);
}

#[test]
fn a_deeper_step_than_prepared_is_refused_until_refilled() {
    let mut context = started(1 << 20);
    let ctx = &mut context;
    let reserve = prepared(ctx);
    // SAFETY: the fixture pairs the outer bound.
    unsafe { assert!(steps::hirsel_core_step_enter(ctx, 10_000)) };
    // One outer bound is inline; the step's bound would spill it into a vector.
    let available = ctx.available();
    assert_eq!(
        quiet("unprepared depth", || step(ctx, reserve, Body::Returns)),
        Outcome::Refused
    );
    assert_eq!(ctx.available(), available);
    assert!(refill(ctx, reserve).entered);
    assert_eq!(
        ctx.available(),
        available,
        "a full reserve is charged nothing"
    );
    assert_eq!(
        quiet("prepared depth", || step(ctx, reserve, Body::Returns)),
        Outcome::Returned
    );
    // SAFETY: closes the outer bound.
    unsafe { steps::hirsel_core_step_leave(ctx) };
    drop_reserve(ctx, reserve);
}

#[test]
fn the_cell_charge_moves_exactly_once() {
    let mut context = started(4096);
    let ctx = &mut context;
    let before = ctx.available();
    // SAFETY: the fixture owns its context.
    let reserve = unsafe { hirsel_core_reserve_new(ctx) };
    assert_eq!(
        ctx.available(),
        before,
        "a new reserve is spent and uncharged"
    );
    assert_eq!(step(ctx, reserve, Body::Returns), Outcome::Refused);
    assert!(refill(ctx, reserve).entered);
    assert_eq!(ctx.available(), before - 32);
    assert!(refill(ctx, reserve).entered);
    assert_eq!(ctx.available(), before - 32, "refilling a full reserve");
    assert_eq!(step(ctx, reserve, Body::Returns), Outcome::Returned);
    assert_eq!(step(ctx, reserve, Body::TimesOut), Outcome::TimedOut);
    assert_eq!(ctx.available(), before - 32);
    // The failure hands the reserve's cell to the task; the old primary is in the chain.
    assert_eq!(
        step(ctx, reserve, Body::Faults),
        Outcome::Failed(cause::UNWRAP)
    );
    assert_eq!(ctx.available(), before - 32);
    // The held diagnostic survives dropping the spent reserve, which refunds nothing.
    drop_reserve(ctx, reserve);
    assert_eq!(ctx.available(), before - 32);
    HELD.with(|h| {
        let h = h.borrow();
        assert_eq!(h.len(), 1);
        assert_eq!(
            h[0].iter().map(|c| (c.kind(), c.site)).collect::<Vec<_>>(),
            [(cause::UNWRAP, 7)]
        );
    });
    release_held();
    assert_eq!(
        ctx.available(),
        before,
        "the caught chain's cell refunds once"
    );

    // A full reserve's cell refunds on drop.
    let reserve = prepared(ctx);
    assert_eq!(ctx.available(), before - 32);
    drop_reserve(ctx, reserve);
    assert_eq!(ctx.available(), before);
}

#[test]
fn a_refused_refill_charges_nothing_and_keeps_the_reserve_spent() {
    for limit in [31_u64, 32, 33] {
        let mut context = context::new(limit);
        let ctx = &mut context;
        // SAFETY: the fixture owns its context.
        let reserve = unsafe { hirsel_core_reserve_new(ctx) };
        let refilled = refill(ctx, reserve);
        assert_eq!(refilled.entered, limit >= 32, "limit {limit}");
        if refilled.entered {
            assert_eq!(ctx.available(), limit - 32);
        } else {
            assert_eq!((refilled.available, ctx.available()), (limit, limit));
            assert_eq!(step(ctx, reserve, Body::Returns), Outcome::Refused);
        }
        drop_reserve(ctx, reserve);
        assert_eq!(ctx.available(), limit);
    }
}

#[test]
fn reserves_and_ordinary_isolates_on_one_context_stay_independent() {
    let mut context = started(1 << 20);
    let ctx = &mut context;
    let before = ctx.available();
    let a = prepared(ctx);
    let b = prepared(ctx);
    // SAFETY: the fixture pairs the ordinary isolate around the steps.
    unsafe { assert!(hirsel_core_isolate_enter(ctx).entered) };
    assert_eq!(
        quiet("a fails", || step(ctx, a, Body::Faults)),
        Outcome::Failed(cause::UNWRAP)
    );
    assert_eq!(
        quiet("b after a's failure", || step(ctx, b, Body::Returns)),
        Outcome::Returned
    );
    assert_eq!(
        quiet("a spent", || step(ctx, a, Body::Returns)),
        Outcome::Refused
    );
    assert_eq!(
        quiet("b fails", || step(ctx, b, Body::Faults)),
        Outcome::Failed(cause::UNWRAP)
    );
    // The ordinary isolate still catches its own failure after both steps.
    // SAFETY: the ordinary isolate opened above is the top frame.
    unsafe {
        causes::record(ctx, Cause::new(cause::BOUNDS, 3));
        let caught = hirsel_core_isolate_catch(ctx);
        assert_eq!(caught.status, 0);
        let chain = Causes::from_raw(caught.causes);
        assert_eq!(
            chain.iter().map(|c| c.kind()).collect::<Vec<_>>(),
            [cause::BOUNDS]
        );
    }
    release_held();
    drop_reserve(ctx, a);
    drop_reserve(ctx, b);
    assert_eq!(ctx.available(), before);
}

#[test]
fn a_reserve_released_with_its_frame_open_leaves_the_stack_intact() {
    let mut context = started(1 << 20);
    let ctx = &mut context;
    let before = ctx.available();
    let reserve = prepared(ctx);
    // SAFETY: models a run stop: the reserve's frame is open under an ordinary isolate.
    unsafe {
        assert!(hirsel_core_isolate_enter(ctx).entered);
        assert!(hirsel_core_reserve_enter(ctx, reserve).entered);
        hirsel_core_reserve_drop(ctx, reserve);
        hirsel_core_isolate_leave(ctx);
        assert!(hirsel_core_isolate_enter(ctx).entered);
        hirsel_core_isolate_leave(ctx);
    }
    assert_eq!(ctx.available(), before);

    // A context torn down with a frame open leaves the reserve droppable.
    let reserve = prepared(ctx);
    // SAFETY: the reserve outlives the context that had its frame open.
    unsafe { assert!(hirsel_core_reserve_enter(ctx, reserve).entered) };
    let mut other = started(1 << 20);
    drop(context);
    drop_reserve(&mut other, reserve);
}
