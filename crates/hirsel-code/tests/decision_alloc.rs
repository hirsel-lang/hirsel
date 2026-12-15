//! Which steps of the decision path allocate, counted by the process allocator.
//!
//! This binary holds one test, so the process-wide count sees only its own threads:
//! the owner's and, for the queued arm, the decider's.

#[path = "../examples/decision/path.rs"]
mod path;

use path::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

struct Counting;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call forwards to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(block, layout, size) }
    }
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        unsafe { System.dealloc(block, layout) }
    }
}

hirsel_guard::install!(Counting: Counting);

/// Allocations `work` makes, on any thread.
fn allocations<R>(work: impl FnOnce() -> R) -> (u64, R) {
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    let result = std::hint::black_box(work());
    (ALLOCATIONS.load(Ordering::SeqCst) - before, result)
}

fn activate<D: Dispatch>(owner: &mut Owner<D>, generation: Generation) -> u64 {
    let bytes = generation.module();
    owner.admit(&bytes);
    owner.replace(generation, &bytes).unwrap()
}

/// Allocations of one full turn of `QUOTA` events of queued units, after a warm turn.
fn steady_turn<D: Dispatch>(mut owner: Owner<D>) -> u64 {
    activate(&mut owner, GEN_A);
    let mut stream = Stream(1);
    let units: Vec<Arc<[u64]>> = (0..8).map(|_| stream.unit(QUOTA / 4)).collect();
    let submit = |owner: &mut Owner<D>| {
        let tickets: Vec<Ticket> = units.iter().map(|u| owner.submit(0, u.clone())).collect();
        owner.neighbor(3);
        tickets
    };
    let warm = submit(&mut owner);
    owner.turn();
    let (count, turn) = allocations(|| owner.turn());
    assert_eq!(turn.events, QUOTA);
    assert!(
        warm.iter()
            .all(|t| matches!(t.outcome(), Some(Outcome::Done { .. })))
    );
    count
}

#[test]
fn loaded_calls_and_steady_turns_allocate_nothing() {
    let loader = loader();
    let mut owner = Owner::new(loader.clone(), [u64::MAX; TENANTS], Direct);
    activate(&mut owner, GEN_A);
    let code = owner.active().unwrap().code.clone();
    let slot = owner.active().unwrap().slot.clone();
    let mut worker = loader.worker();
    let event = 0x1234_5678;

    // SAFETY: `code` holds the generation's count through the call.
    let (direct, value) = allocations(|| code.with_entry(|f| unsafe { (f.0)(event) }));
    assert_eq!((direct, value), (0, GEN_A.decide(event)));

    let call = |worker: &mut hirsel_code::Worker| {
        // SAFETY: the worker pins the generation through `dispatch`.
        worker.dispatch(&slot, |f| unsafe { (f.0)(event) })
    };
    let (first, _) = allocations(|| call(&mut worker));
    let (hit, value) = allocations(|| call(&mut worker));
    assert_eq!((first, hit, value), (0, 0, Some(GEN_A.decide(event))));

    drop(code);
    let (replace, _) = allocations(|| activate(&mut owner, GEN_B));
    let (after_replace, value) = allocations(|| call(&mut worker));
    assert_eq!((after_replace, value), (0, Some(GEN_B.decide(event))));
    assert!(replace > 0, "a replacement loads and installs an image");

    // Past the queues' first growth, a submission allocates its completion only.
    let events: Arc<[u64]> = Arc::from([event]);
    owner.submit(0, events.clone());
    owner.neighbor(event);
    let (submit, _) = allocations(|| owner.submit(0, events.clone()));
    let (neighbor, _) = allocations(|| owner.neighbor(event));
    owner.drain();

    let typed = path::loader();
    let worker = typed.worker();
    let turns = [
        steady_turn(Owner::new(path::loader(), [u64::MAX; TENANTS], Native)),
        steady_turn(Owner::new(path::loader(), [u64::MAX; TENANTS], Direct)),
        steady_turn(Owner::new(typed, [u64::MAX; TENANTS], Typed(worker))),
        steady_turn(Owner::new(
            path::loader(),
            [u64::MAX; TENANTS],
            Queued::new(),
        )),
    ];
    println!(
        "allocations: replace {replace}, submit {submit}, neighbor {neighbor}, \
         steady turn native/direct/typed/queued {turns:?}"
    );
    assert_eq!(turns, [0; 4]);
    assert_eq!((submit, neighbor), (1, 1), "one completion each");
}
