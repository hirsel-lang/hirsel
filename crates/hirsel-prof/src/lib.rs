//! Portable CPU profiles for Hirsel.
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod compact;
mod flight;
mod image;
mod import;
mod joins;
mod memory;
mod observation;
mod panic_trace;
mod pprof;
mod profile;
mod query;
mod record;
mod rolling;
use host::rolling_cpu;
mod runtime_names;
pub use rolling::{run_rolling, snapshot};
mod tail;
mod timeline;
pub use timeline::timeline;
mod unwind;

pub use panic_trace::{PanicFrame, symbolize_panic};
pub use pprof::export_pprof;
pub use profile::{CaptureMode, Profile, ProfileWriter, RunMeta};
pub use query::post_release::{
    ArrivalTotalsNs, DisjointTotalsNs, LatencySummaryNs, PostReleaseReport, ReplyUnitSummary,
    RequestPostReleaseRow, post_release,
};
pub use query::{By, Group, Query, QueryResult, query};

#[cfg(test)]
mod allocations {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    pub(super) struct Counting;
    thread_local! {
        static LIVE: Cell<isize> = const { Cell::new(0) };
        static PEAK: Cell<isize> = const { Cell::new(0) };
    }

    fn change(delta: isize) {
        let n = LIVE.get().wrapping_add(delta);
        LIVE.set(n);
        PEAK.set(PEAK.get().max(n));
    }

    // SAFETY: all operations forward the original pointer and layout to System.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            change(layout.size() as isize);
            unsafe { System.alloc(layout) }
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            change(layout.size() as isize);
            unsafe { System.alloc_zeroed(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            change(-(layout.size() as isize));
            unsafe { System.dealloc(ptr, layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            change(size as isize - layout.size() as isize);
            unsafe { System.realloc(ptr, layout, size) }
        }
    }

    pub fn peak(work: impl FnOnce()) -> isize {
        let start = LIVE.get();
        PEAK.set(start);
        work();
        PEAK.get() - start
    }
}

#[cfg(test)]
hirsel_guard::install!(allocations::Counting: allocations::Counting);

mod capture;
pub use capture::{CaptureOptions, Launch, MemMode, ObservationOptions, replay};

mod host;
pub use host::{CONFIGURABLE_STACK_BYTES, LIVE_RSS_SAMPLING, attach, run};
mod sources;
pub use sources::SourceRoots;
