#[path = "../examples/gates/leaf.rs"]
mod leaf;

use hirsel_pack::{Config, Loader};
use std::alloc::{GlobalAlloc, Layout, System};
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

#[test]
fn loaded_calls_and_dispatch_allocate_nothing_across_replacement() {
    let loader = Loader::new(Config {
        abi: hirsel_mod::abi(),
        policy: 0,
        mask: hirsel_mod::Mask::PURE,
        band_bytes: 16 << 20,
        installed_bytes: 1 << 20,
        retired_bytes: 1 << 20,
        batch: Config::BATCH,
        row: Box::new(|_| None),
        prelinked: &[],
        cause_data: None,
    })
    .unwrap();
    let slot = loader.raw_slot();
    let mut worker = loader.worker();
    for (version, value) in [17, 29].into_iter().enumerate() {
        let bytes = leaf::shaped(value, 256, 64, 2);
        loader.admit_module(&bytes).unwrap();
        let code = leaf::load(&loader, &bytes, true);
        // SAFETY: code owns the loaded leaf through this call.
        assert_eq!(
            allocations(|| unsafe { leaf::call(code.entry()) }),
            (0, u64::from(value))
        );
        slot.activate(version as u64, &code).unwrap();
        drop(code);
        for _ in 0..2 {
            assert_eq!(
                allocations(|| leaf::dispatch(&mut worker, &slot)),
                (0, Some(u64::from(value)))
            );
        }
    }
}
