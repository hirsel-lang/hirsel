//! A test build's count of the shared mutexes this thread acquired, so a law
//! can show a path takes none even when every acquisition is uncontended.
use std::cell::Cell;

thread_local! {
    static STACK: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    static ON_STACK: Cell<u64> = const { Cell::new(0) };
    static TAKEN: Cell<u64> = const { Cell::new(0) };
}

/// Mutex acquisitions on this thread so far.
pub fn taken() -> u64 {
    TAKEN.with(Cell::get)
}

#[inline]
pub(crate) fn note() {
    if on_watched_stack() {
        ON_STACK.set(ON_STACK.get() + 1);
    }
    TAKEN.with(|taken| taken.set(taken.get() + 1));
}

/// Attribute acquisitions to a single mounted fiber on a tied worker.
pub fn watch(low: usize, high: usize) {
    STACK.set((low, high));
    ON_STACK.set(0);
}

#[inline(never)]
pub fn on_watched_stack() -> bool {
    let (low, high) = STACK.get();
    let marker = 0u8;
    (low..high).contains(&(&raw const marker).addr())
}

pub fn on_stack() -> u64 {
    ON_STACK.get()
}
