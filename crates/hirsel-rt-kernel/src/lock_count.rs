//! A test build's count of the shared mutexes this thread acquired, so a law
//! can show a path takes none even when every acquisition is uncontended.
use std::cell::Cell;

thread_local! {
    static TAKEN: Cell<u64> = const { Cell::new(0) };
}

/// Mutex acquisitions on this thread so far.
pub fn taken() -> u64 {
    TAKEN.with(Cell::get)
}

#[inline]
pub(crate) fn note() {
    TAKEN.with(|taken| taken.set(taken.get() + 1));
}
