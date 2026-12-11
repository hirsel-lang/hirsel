//! Test-only cross-Unit deterministic simulation runtime foundation (P1 DST).
//!
//! This crate is never linked into production Hirsel binaries. Production
//! builds compile `hirsel-rt-kernel` without `feature = "sim-world"`, leaving
//! all simulator hook entry points as zero-cost inline no-ops.
#![deny(clippy::disallowed_methods)]

#[cfg(test)]
hirsel_guard::install!();

pub mod coordinator;
pub mod hooks;
pub mod profile;

pub use coordinator::{
    ArrivalLaneKey, CrossingRecord, HeldArrival, ParkReason, SimCoordinator, SimMove, SimUnitEntry,
    UnitSimState,
};
pub use hirsel_rt_kernel::sim_hooks::{
    CrossingKind, CrossingPhase, CrossingPoint, SimClockId, SimEventSeq, SimObjectId, SimUnitId,
    WorldProviderKind,
};
pub use hooks::{SimHookCounters, SimSession};
pub use profile::{
    DOMAIN_CLOCK_SKEW, DOMAIN_FS, DOMAIN_NET, DOMAIN_PROFILE, DOMAIN_UDP, DOMAIN_UNIT_SCHED,
    DOMAIN_UNIT_TASKS, SimProfile, SimStrategy, SkewMode, derive_seed, derive_stream,
};
