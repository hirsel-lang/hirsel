//! Test-only cross-Unit deterministic simulation runtime (P1 DST).
//!
//! This crate is never linked into production Hirsel binaries. Production
//! builds compile `hirsel-rt-kernel` without `feature = "sim-world"`, leaving
//! all simulator hook entry points as zero-cost inline no-ops.
#![deny(clippy::disallowed_methods)]

#[cfg(test)]
hirsel_guard::install!();

pub mod arrivals;
pub mod chooser;
pub mod clock;
#[cfg(test)]
mod clock_tests;
pub mod coordinator;
pub mod hooks;
pub mod profile;
#[cfg(test)]
mod sim_tests;
pub mod trace;

pub use arrivals::{ArrivalLaneKey, HeldArrival, InFlightArrivals};
pub use chooser::{ChoiceContext, SimChooser, SimScript};
pub use clock::{
    ClockIdleWaiter, ClockPause, ClockStep, ClockTimerEntry, DueEvent, EventDomain, ImmediateWake,
    MAX_RATE_PPM, PPM, ScheduledWorldEvent, SimClockConfig, SimClockState, SimWorld,
    WallTimerEntry, WokenIdleWaiter, WorldEventKey, WorldSimClock,
};
pub use coordinator::{
    CrossingRecord, ParkReason, QuiescenceStep, SimCoordinator, SimMove, SimUnitEntry, UnitSimState,
};
pub use hirsel_rt_kernel::sim_hooks::{
    CrossingKind, CrossingPhase, CrossingPoint, SimClockId, SimEventSeq, SimObjectId, SimUnitId,
    WorldProviderKind,
};
pub use hooks::{
    SimHookCounters, SimRunOutcome, SimRunResult, SimSession, launch_sim, launch_sim_jobs,
    launch_sim_with,
};
pub use profile::{
    DOMAIN_CLOCK_SKEW, DOMAIN_FS, DOMAIN_NET, DOMAIN_PROFILE, DOMAIN_UDP, DOMAIN_UNIT_SCHED,
    DOMAIN_UNIT_TASKS, SimProfile, SimStrategy, SkewMode, derive_seed, derive_stream,
};
pub use trace::{RecordedChoice, SimDeadlock, SimDeadlockUnit, SimDecision, SimTraceRecorder};
