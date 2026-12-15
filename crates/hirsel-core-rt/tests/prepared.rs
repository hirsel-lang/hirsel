//! Prepared steps (1B): a step entered through its reserve makes no allocator
//! call, free or mutex acquisition on its own thread, on success, failure,
//! timeout, cancellation and refusal, and its cell's charge stays exact.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::{
    OnceLock,
    atomic::{AtomicPtr, Ordering},
};

use hirsel_rt_kernel::{
    Context,
    cause::{self, Cause, StringMessage},
    cause_data::{CauseData, CauseDataRef},
    causes::{self, Causes},
    code::{self, LiteralOwner},
    context,
    isolate::*,
    lock_count,
    reserve::*,
    run_stop::{Execution, ExecutionScope, Stop},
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
fn a_step_deeper_than_its_last_refill_runs_quiet() {
    let mut context = started(1 << 20);
    let ctx = &mut context;
    let reserve = prepared(ctx);
    let available = ctx.available();
    // Each pass opens one more ordinary outer bound, through the inline scopes
    // and past every vector capacity on the way, with no refill in between.
    for depth in 1..=9 {
        // SAFETY: the fixture pairs every outer bound it opens.
        unsafe { assert!(steps::hirsel_core_step_enter(ctx, 1 << (40 - depth))) };
        for body in [Body::Returns, Body::TimesOut, Body::Returns] {
            assert_eq!(
                quiet("deeper than refill", || step(ctx, reserve, body)),
                if body == Body::Returns {
                    Outcome::Returned
                } else {
                    Outcome::TimedOut
                },
                "depth {depth}"
            );
        }
    }
    assert_eq!(ctx.available(), available, "an unspent reserve stays full");
    for _ in 1..=9 {
        // SAFETY: closes the outer bounds.
        unsafe { steps::hirsel_core_step_leave(ctx) };
    }
    drop_reserve(ctx, reserve);
}

#[test]
fn a_step_under_a_bound_shared_with_a_child_stays_quiet() {
    let mut context = started(1 << 20);
    let mut child = context::new(1 << 20);
    let ctx = &mut context;
    // SAFETY: the fixture pairs the outer bound.
    unsafe { assert!(steps::hirsel_core_step_enter(ctx, 1 << 30)) };
    // The child participates in the outer account, which is now shared.
    steps::share(&mut child, ctx);
    let reserve = prepared(ctx);
    for body in [Body::Returns, Body::TimesOut, Body::Faults, Body::Returns] {
        let outcome = quiet("under a shared bound", || step(ctx, reserve, body));
        assert_ne!(outcome, Outcome::Refused, "{body:?}");
        assert!(refill(ctx, reserve).entered);
    }
    // The outer account still settles exactly with its child.
    let left = steps::remaining(ctx).expect("the outer bound");
    steps::end(&mut child);
    // SAFETY: closes the outer bound.
    unsafe { steps::hirsel_core_step_leave(ctx) };
    assert!(left <= 1 << 30);
    release_held();
    drop_reserve(ctx, reserve);
}

/// A step takes and returns cells only through its reserve. A fresh thread's
/// cell cache, empty on entry, would take the shared pool's lock for any cell a
/// step reserved; full on release, it would take that lock for any cell a step
/// gave back.
#[test]
fn a_step_on_a_fresh_thread_with_an_empty_or_full_cell_cache_stays_quiet() {
    std::thread::spawn(|| {
        let mut context = started(1 << 20);
        let ctx = &mut context;
        let reserve = prepared(ctx);
        images();
        for round in 0..3 {
            for (cache, set) in [
                ("empty cell cache", causes::empty_thread_cells as fn()),
                ("full cell cache", causes::fill_thread_cells),
            ] {
                for body in [Body::Returns, Body::TimesOut, Body::Faults, Body::Returns] {
                    set();
                    let outcome = quiet(cache, || step(ctx, reserve, body));
                    assert_ne!(outcome, Outcome::Refused, "{cache} {body:?} round {round}");
                    if body == Body::Faults {
                        assert_eq!(
                            quiet(cache, || step(ctx, reserve, Body::Returns)),
                            Outcome::Refused
                        );
                        assert!(refill(ctx, reserve).entered);
                    }
                }
                set();
                assert_eq!(
                    quiet(cache, || literal_failure(ctx, reserve, 90)),
                    Outcome::Failed(cause::FAIL)
                );
                assert!(refill(ctx, reserve).entered);
                release_held();
            }
        }
        causes::empty_thread_cells();
        assert_eq!(
            quiet("empty cell cache", || step(ctx, reserve, Body::Cancelled)),
            Outcome::Cancelled
        );
        drop(std::mem::take(&mut ctx.causes));
        drop_reserve(ctx, reserve);
    })
    .join()
    .expect("the fresh thread's steps stay quiet");
}

/// Synthetic loaded images in a registered pool: each owns one copy of
/// `TEXT` in the pool's data band, and the loader's real lookup resolves it.
const IMAGES: usize = 96;
const STRIDE: usize = 64;
const TEXT: &[u8] = b"generic literal failure";

struct Images {
    data: Box<[u8]>,
    /// The count each loaded image holds on its literal owner; null once dropped.
    rows: Vec<AtomicPtr<CauseData>>,
    /// The fixture's own handles, to read each owner's count after its image goes.
    owners: Vec<CauseDataRef>,
}

impl Images {
    fn literal(&self, image: usize) -> (*const u8, usize) {
        (self.data[image * STRIDE..].as_ptr(), TEXT.len())
    }

    /// Drop a loaded image (`replace` retired it): the lookup no longer finds it.
    fn unload(&self, image: usize) {
        let row = self.rows[image].swap(std::ptr::null_mut(), Ordering::AcqRel);
        // SAFETY: the row held one count.
        unsafe { CauseData::release(row) };
    }
}

unsafe fn resolve_literal(loader: *const (), ptr: usize, len: usize) -> Option<LiteralOwner> {
    // SAFETY: the band was registered with the fixture's leaked images.
    let images = unsafe { &*loader.cast::<Images>() };
    let offset = ptr.checked_sub(images.data.as_ptr().addr())?;
    let (image, inside) = (offset / STRIDE, offset % STRIDE);
    let owner = images.rows.get(image)?.load(Ordering::Acquire);
    if owner.is_null() || inside + len > TEXT.len() {
        return None;
    }
    // SAFETY: the row's count keeps the owner live through the retain.
    unsafe { CauseData::retain(owner) };
    let (relocated, _) = images.owners[image].literals();
    Some(LiteralOwner {
        owner,
        // SAFETY: inside the owner's copy of TEXT.
        relocated: unsafe { relocated.add(inside) },
    })
}

fn images() -> &'static Images {
    static IMAGES_ONCE: OnceLock<&'static Images> = OnceLock::new();
    IMAGES_ONCE.get_or_init(|| {
        let mut data = vec![0; IMAGES * STRIDE].into_boxed_slice();
        let mut rows = Vec::new();
        let mut owners = Vec::new();
        for image in 0..IMAGES {
            data[image * STRIDE..][..TEXT.len()].copy_from_slice(TEXT);
            let owner = CauseData::new(TEXT, &[]).expect("a literal owner");
            rows.push(AtomicPtr::new(owner.clone().into_raw().cast_mut()));
            owners.push(owner);
        }
        let images: &'static Images = Box::leak(Box::new(Images { data, rows, owners }));
        let low = images.data.as_ptr().addr();
        let band = Box::leak(Box::new(code::Band {
            serving: false,
            low: 0,
            high: 0,
            data_low: low,
            data_high: low + images.data.len(),
            loader: std::ptr::from_ref(images).cast(),
            resolve: |_, _| None,
            resolve_literal,
            pin: |_, _| None,
            bind: |_, _, _| std::ptr::null_mut(),
            prelinked_bind: |_, _, _| None,
        }));
        code::register(band, || Ok::<(), ()>(())).expect("a test pool");
        images
    })
}

/// Fail a prepared step with `image`'s literal, materialized by the
/// `StaticString` row as the entry's loaded code runs it.
fn literal_failure(context: &mut Context, reserve: u64, image: usize) -> Outcome {
    let (data, len) = images().literal(image);
    // SAFETY: the fixture pairs the rows of one prepared step.
    unsafe {
        assert!(hirsel_core_reserve_enter(context, reserve).entered);
        assert!(steps::hirsel_core_step_enter(context, LIMIT));
        let literal = causes::static_string_in(context, data, len);
        let message = StringMessage {
            data: literal.data,
            len: len as u64,
            capacity: literal.meta,
        };
        causes::record(context, Cause::fail(message, 11));
        steps::hirsel_core_step_leave(context);
        held(hirsel_core_reserve_catch(context, reserve).causes)
    }
}

/// Each held diagnostic reads `TEXT` from the image it names.
fn held_literals() -> Vec<*const CauseData> {
    HELD.with(|h| {
        h.borrow()
            .iter()
            .map(|chain| {
                let cell = chain.iter_cells().next().expect("a held cause");
                assert_eq!(cell.detached_message_bytes().as_deref(), Some(TEXT));
                cell.literal_owner()
            })
            .collect()
    })
}

/// Bug class: a literal failing inside a prepared step reached a bounded
/// guest-custody table and, past it, a mutex map. Many other live literal
/// owners in the generation, then new and already-counted images fail inside
/// steps: every step is quiet, each diagnostic survives its reserve and its
/// image, and every count and charge returns exactly.
#[test]
fn a_literal_failure_past_many_live_literal_owners_stays_quiet() {
    const OTHERS: usize = 70;
    let images = images();
    let execution = Execution::new(false);
    // SAFETY: the execution outlives the scope on this thread.
    let scope = unsafe { ExecutionScope::enter(&execution) };
    let mut context = started(1 << 20);
    let ctx = &mut context;
    let before = ctx.available();
    // Guest words outside any step hold literals of OTHERS distinct images.
    let others: Vec<_> = (0..OTHERS)
        .map(|image| {
            let (data, len) = images.literal(image);
            // SAFETY: a valid literal range; the fixture drops each carrier below.
            unsafe { causes::hirsel_core_static_string(data, len) }
        })
        .collect();
    for image in 0..OTHERS {
        assert_eq!(images.owners[image].ref_count(), 3, "image {image}");
    }
    let reserve = prepared(ctx);
    let failing = [OTHERS, OTHERS + 1, OTHERS + 2, 0, OTHERS];
    for image in failing {
        let outcome = quiet("literal failure", || literal_failure(ctx, reserve, image));
        assert_eq!(outcome, Outcome::Failed(cause::FAIL), "image {image}");
        assert!(refill(ctx, reserve).entered);
    }
    drop_reserve(ctx, reserve);
    for image in OTHERS..OTHERS + 3 {
        images.unload(image);
    }
    let expect: Vec<_> = failing.iter().map(|i| images.owners[*i].as_ptr()).collect();
    assert_eq!(held_literals(), expect);
    assert_eq!(
        images.owners[OTHERS].ref_count(),
        1 + 2,
        "two held diagnostics"
    );
    release_held();
    assert_eq!(ctx.available(), before, "every cell refunds once");
    for (image, carrier) in others.into_iter().enumerate() {
        // SAFETY: each carrier owns the count its materialization took.
        unsafe { causes::hirsel_core_release_static_bytes(carrier.meta) };
        assert_eq!(images.owners[image].ref_count(), 2, "image {image}");
    }
    for image in OTHERS..OTHERS + 3 {
        assert_eq!(images.owners[image].ref_count(), 1, "image {image}");
    }
    drop(scope);
}

/// A run stop abandons a step after its literal was materialized: the
/// generation releases exactly what guest words outside steps held, and
/// nothing for the step.
#[test]
fn a_run_stop_inside_a_step_releases_each_literal_owner_exactly_once() {
    const IMAGE: usize = 80;
    let images = images();
    let owner = &images.owners[IMAGE];
    let base = owner.ref_count();
    let execution = Execution::new(true);
    {
        // SAFETY: the execution outlives the scope on this thread.
        let _scope = unsafe { ExecutionScope::enter(&execution) };
        let (data, len) = images.literal(IMAGE);
        // SAFETY: a guest word outside any step, abandoned by the stop.
        let _outside = unsafe { causes::hirsel_core_static_string(data, len) };
        assert_eq!(owner.ref_count(), base + 1);
        let mut context = started(1 << 20);
        let ctx = &mut context;
        let reserve = prepared(ctx);
        quiet("materialized inside the step", || {
            // SAFETY: the step is abandoned with its frame open, as by a run stop.
            unsafe {
                assert!(hirsel_core_reserve_enter(ctx, reserve).entered);
                assert!(steps::hirsel_core_step_enter(ctx, LIMIT));
                let _inside = causes::static_string_in(ctx, data, len);
            }
        });
        assert_eq!(owner.ref_count(), base + 1, "a step's literal is a borrow");
        assert!(execution.record_stop(Stop::from_static(b"Abort")));
        let mut other = started(1 << 20);
        drop(context);
        drop_reserve(&mut other, reserve);
    }
    drop(execution);
    assert_eq!(owner.ref_count(), base, "released once, by the generation");
}

/// Steps on several threads at once, each with its own context and reserve,
/// fail with one shared image's literal and with their own: each is quiet on
/// its thread and every count returns.
#[test]
fn concurrent_literal_failures_on_shared_and_distinct_images_stay_quiet() {
    const THREADS: usize = 4;
    const ROUNDS: usize = 32;
    const SHARED: usize = 85;
    let images = images();
    let execution = Execution::new(false);
    let start = std::sync::Barrier::new(THREADS);
    std::thread::scope(|threads| {
        for thread in 0..THREADS {
            let (execution, start) = (&execution, &start);
            threads.spawn(move || {
                // SAFETY: the execution outlives the scope on this thread.
                let _scope = unsafe { ExecutionScope::enter(execution) };
                let mut context = started(1 << 20);
                let ctx = &mut context;
                let before = ctx.available();
                let reserve = prepared(ctx);
                HELD.with(|h| h.borrow_mut().reserve(2 * ROUNDS));
                start.wait();
                for round in 0..ROUNDS {
                    for image in [SHARED, SHARED + 1 + thread] {
                        let outcome = quiet("concurrent literal failure", || {
                            literal_failure(ctx, reserve, image)
                        });
                        assert_eq!(outcome, Outcome::Failed(cause::FAIL), "round {round}");
                        assert!(refill(ctx, reserve).entered);
                    }
                }
                assert_eq!(held_literals().len(), 2 * ROUNDS);
                release_held();
                drop_reserve(ctx, reserve);
                assert_eq!(ctx.available(), before);
            });
        }
    });
    for image in SHARED..=SHARED + THREADS {
        assert_eq!(images.owners[image].ref_count(), 2, "image {image}");
    }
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
