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
hirsel_guard::install!();

mod capture;
pub use capture::{CaptureOptions, Launch, MemMode, ObservationOptions, replay};

mod host;
pub use host::{CONFIGURABLE_STACK_BYTES, LIVE_RSS_SAMPLING, attach, run};
mod sources;
pub use sources::SourceRoots;
