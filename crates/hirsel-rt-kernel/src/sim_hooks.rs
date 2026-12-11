//! Stable logical identities and zero-cost simulator hook surface (P1 Cross-Unit DST).
//!
//! The identity newtypes (`SimUnitId`, `SimObjectId`, `SimClockId`, `SimEventSeq`)
//! are plain `u64` wrappers available unconditionally so runtime collections can
//! maintain deterministic ordering without pointer-address or hash-seed dependence.
//!
//! The `SimHooks` dispatch vtable is compiled only under `feature = "sim-world"`.
//! In production builds (`not(feature = "sim-world")`), every hook entry point
//! compiles away to an inline no-op with zero statics, zero branches, and zero
//! linked simulator symbols.

/// Deterministic logical identifier for a Unit within a simulated run.
/// `SimUnitId(0)` is the root Unit; each committed `spawn_unit` increments by 1.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimUnitId(pub u64);

/// Deterministic logical identifier for a cross-Unit object
/// (`Conn`, `Shared`, `Posted`, `SimSocket`, `SimUdp`, `SimFs`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimObjectId(pub u64);

/// Deterministic logical identifier for a simulated clock within a run.
/// `SimClockId(0)` is the primary clock; each additional clock increments by 1.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimClockId(pub u64);

/// Monotonic registration sequence for deterministic ordering and simultaneous tie-breaks.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimEventSeq(pub u64);

/// Whether a crossing-point notification fires before or after the atomic transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrossingPhase {
    Before,
    After,
}

/// World-level simulated host provider families.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorldProviderKind {
    Clock,
    Net,
    Udp,
    Fs,
    Random,
}

/// Strictly ordered cross-Unit arrival lanes preserving CONC-15 / CONC-17 ordering laws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArrivalLaneKey {
    /// Per-connection FIFO (CONC-17: items, close, and seal-answer stay FIFO per connection).
    ConnToOwner { conn: SimObjectId, owner: SimUnitId },
    /// Waiting-send settlements back to sender.
    ConnSettleToSender {
        conn: SimObjectId,
        sender: SimUnitId,
    },
    /// Helper cancellation request (at most 1).
    HelperCancel { child: SimUnitId },
    /// Helper terminal result delivery (at most 1).
    HelperEnd { child: SimUnitId, parent: SimUnitId },
    /// Cross-Unit `Shared` last-release refund to home (per-sender FIFO).
    SharedRefund { from: SimUnitId, home: SimUnitId },
    /// Connection `LastRelease` charge refund to owner.
    ConnLastRelease { conn: SimObjectId, owner: SimUnitId },
    /// P2 forward slot: cross-Unit `Posted[T]` last-release refund to home.
    PostedRefund { from: SimUnitId, home: SimUnitId },
}

impl ArrivalLaneKey {
    /// The receiving Unit whose port this arrival lane targets.
    pub const fn target_unit(self) -> SimUnitId {
        match self {
            Self::ConnToOwner { owner, .. } | Self::ConnLastRelease { owner, .. } => owner,
            Self::ConnSettleToSender { sender, .. } => sender,
            Self::HelperCancel { child } => child,
            Self::HelperEnd { parent, .. } => parent,
            Self::SharedRefund { home, .. } | Self::PostedRefund { home, .. } => home,
        }
    }
}

/// Complete catalogue of cross-Unit synchronization and scheduling points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrossingKind {
    SpawnUnit(SimUnitId),
    UnitEnd(SimUnitId),
    UnitJoin(SimUnitId),
    UnitTryJoin(SimUnitId),
    UnitCancel(SimUnitId),
    ConnSend(SimObjectId),
    ConnTrySend(SimObjectId),
    ConnRecv(SimObjectId),
    ConnTryRecv(SimObjectId),
    ConnRecvUntil(SimObjectId),
    ConnInboxDrop(SimObjectId),
    ConnClientDrop(SimObjectId),
    /// P2 published register write commit.
    RegisterPublish(SimObjectId),
    /// P2 published register read boundary.
    RegisterRead(SimObjectId),
    SharedLastRelease(SimObjectId),
    WorldProviderOp(WorldProviderKind, SimObjectId),
    /// Deterministic step-slice preemption preventing CPU-bound starvation.
    StepSlice,
}

/// One cross-Unit synchronization event observed by the simulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CrossingPoint {
    pub kind: CrossingKind,
    pub object: Option<SimObjectId>,
    pub phase: CrossingPhase,
}

impl CrossingPoint {
    pub const fn before(kind: CrossingKind, object: Option<SimObjectId>) -> Self {
        Self {
            kind,
            object,
            phase: CrossingPhase::Before,
        }
    }

    pub const fn after(kind: CrossingKind, object: Option<SimObjectId>) -> Self {
        Self {
            kind,
            object,
            phase: CrossingPhase::After,
        }
    }
}

#[cfg(feature = "sim-world")]
mod active {
    use super::*;
    use crate::unit::{
        UnitKey,
        ledger::{ArrivalRef, PortRef},
    };
    use std::cell::Cell;

    /// Opaque intercepted cross-Unit arrival held by `InFlightArrivals` until
    /// `SimCoordinator` chooses `SimMove::DeliverArrival(lane)`.
    pub struct SimArrival {
        port: PortRef,
        arrival: ArrivalRef,
    }

    impl SimArrival {
        pub(crate) fn new(port: PortRef, arrival: ArrivalRef) -> Self {
            Self { port, arrival }
        }

        pub(crate) fn into_arrival(self) -> ArrivalRef {
            self.arrival
        }

        /// Deliver this arrival directly into its target Unit's port.
        pub fn deliver(self) {
            self.port.publish_direct(self.arrival);
        }
    }

    /// Callbacks installed by `hirsel-rt-sim` on the single simulated worker thread.
    #[derive(Clone, Copy)]
    pub struct SimHooks {
        pub on_crossing: fn(CrossingPoint),
        pub next_unit_id: fn() -> SimUnitId,
        pub next_object_id: fn() -> SimObjectId,
        pub next_clock_id: fn() -> SimClockId,
        pub next_event_seq: fn() -> SimEventSeq,
        pub now_world_ns: fn() -> u64,
        pub on_unit_spawned: fn(UnitKey) -> SimUnitId,
        pub unit_id_for_key: fn(UnitKey) -> Option<SimUnitId>,
        pub current_unit_id: fn() -> Option<SimUnitId>,
        pub intra_unit_task_seed: fn() -> Option<u64>,
        pub enqueue_arrival: fn(ArrivalLaneKey, SimArrival) -> Result<(), SimArrival>,
        pub register_object: fn(usize) -> SimObjectId,
        pub object_id: fn(usize) -> SimObjectId,
        pub unregister_object: fn(usize),
    }

    thread_local! {
        static SIM_HOOKS: Cell<Option<&'static SimHooks>> = const { Cell::new(None) };
    }

    /// Restores the previously installed `SimHooks` when dropped.
    pub struct SimHooksGuard {
        previous: Option<&'static SimHooks>,
    }

    impl Drop for SimHooksGuard {
        fn drop(&mut self) {
            SIM_HOOKS.set(self.previous);
        }
    }

    /// Install `hooks` on the current thread until the returned guard is dropped.
    pub fn install_sim_hooks(hooks: &'static SimHooks) -> SimHooksGuard {
        let previous = SIM_HOOKS.replace(Some(hooks));
        SimHooksGuard { previous }
    }

    #[inline(always)]
    pub fn is_active() -> bool {
        SIM_HOOKS.get().is_some()
    }

    #[inline(always)]
    pub fn on_crossing(point: CrossingPoint) {
        if let Some(hooks) = SIM_HOOKS.get() {
            (hooks.on_crossing)(point);
        }
    }

    #[inline(always)]
    pub fn on_register_publish(reg_id: SimObjectId) {
        on_crossing(CrossingPoint::after(
            CrossingKind::RegisterPublish(reg_id),
            Some(reg_id),
        ));
    }

    #[inline(always)]
    pub fn on_register_read(reg_id: SimObjectId, phase: CrossingPhase) {
        on_crossing(CrossingPoint {
            kind: CrossingKind::RegisterRead(reg_id),
            object: Some(reg_id),
            phase,
        });
    }

    #[inline(always)]
    pub fn on_step_slice() {
        on_crossing(CrossingPoint::after(CrossingKind::StepSlice, None));
    }

    #[inline(always)]
    pub fn alloc_unit_id() -> Option<SimUnitId> {
        SIM_HOOKS.get().map(|hooks| (hooks.next_unit_id)())
    }

    #[inline(always)]
    pub fn alloc_object_id() -> Option<SimObjectId> {
        SIM_HOOKS.get().map(|hooks| (hooks.next_object_id)())
    }

    #[inline(always)]
    pub fn alloc_clock_id() -> Option<SimClockId> {
        SIM_HOOKS.get().map(|hooks| (hooks.next_clock_id)())
    }

    #[inline(always)]
    pub fn alloc_event_seq() -> Option<SimEventSeq> {
        SIM_HOOKS.get().map(|hooks| (hooks.next_event_seq)())
    }

    #[inline(always)]
    pub fn now_world_ns() -> Option<u64> {
        SIM_HOOKS.get().map(|hooks| (hooks.now_world_ns)())
    }

    #[inline(always)]
    pub fn on_unit_spawned(key: UnitKey) -> Option<SimUnitId> {
        SIM_HOOKS.get().map(|hooks| (hooks.on_unit_spawned)(key))
    }

    #[inline(always)]
    pub fn unit_id_for_key(key: UnitKey) -> Option<SimUnitId> {
        SIM_HOOKS
            .get()
            .and_then(|hooks| (hooks.unit_id_for_key)(key))
    }

    #[inline(always)]
    pub fn current_unit_id() -> Option<SimUnitId> {
        SIM_HOOKS.get().and_then(|hooks| (hooks.current_unit_id)())
    }

    #[inline(always)]
    pub fn intra_unit_task_seed() -> Option<u64> {
        SIM_HOOKS
            .get()
            .and_then(|hooks| (hooks.intra_unit_task_seed)())
    }

    #[inline(always)]
    pub fn enqueue_arrival(lane: ArrivalLaneKey, arrival: SimArrival) -> Result<(), SimArrival> {
        match SIM_HOOKS.get() {
            Some(hooks) => (hooks.enqueue_arrival)(lane, arrival),
            None => Err(arrival),
        }
    }

    #[inline(always)]
    pub fn register_object(addr: usize) -> Option<SimObjectId> {
        SIM_HOOKS.get().map(|hooks| (hooks.register_object)(addr))
    }

    #[inline(always)]
    pub fn object_id(addr: usize) -> Option<SimObjectId> {
        SIM_HOOKS.get().map(|hooks| (hooks.object_id)(addr))
    }

    #[inline(always)]
    pub fn unregister_object(addr: usize) {
        if let Some(hooks) = SIM_HOOKS.get() {
            (hooks.unregister_object)(addr);
        }
    }
}

#[cfg(feature = "sim-world")]
pub use active::{
    SimArrival, SimHooks, SimHooksGuard, alloc_clock_id, alloc_event_seq, alloc_object_id,
    alloc_unit_id, current_unit_id, enqueue_arrival, install_sim_hooks, intra_unit_task_seed,
    is_active, now_world_ns, object_id, on_crossing, on_register_publish, on_register_read,
    on_step_slice, on_unit_spawned, register_object, unit_id_for_key, unregister_object,
};

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn is_active() -> bool {
    false
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub fn on_crossing(_point: CrossingPoint) {}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub fn on_register_publish(_reg_id: SimObjectId) {}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub fn on_register_read(_reg_id: SimObjectId, _phase: CrossingPhase) {}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub fn on_step_slice() {}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn alloc_unit_id() -> Option<SimUnitId> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn alloc_object_id() -> Option<SimObjectId> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn alloc_clock_id() -> Option<SimClockId> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn alloc_event_seq() -> Option<SimEventSeq> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn now_world_ns() -> Option<u64> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn current_unit_id() -> Option<SimUnitId> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn intra_unit_task_seed() -> Option<u64> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn register_object(_addr: usize) -> Option<SimObjectId> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub const fn object_id(_addr: usize) -> Option<SimObjectId> {
    None
}

#[cfg(not(feature = "sim-world"))]
#[inline(always)]
pub fn unregister_object(_addr: usize) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_hooks_are_no_ops() {
        assert!(!is_active());
        assert_eq!(alloc_unit_id(), None);
        assert_eq!(alloc_object_id(), None);
        assert_eq!(alloc_clock_id(), None);
        assert_eq!(alloc_event_seq(), None);
        assert_eq!(now_world_ns(), None);
        on_register_publish(SimObjectId(1));
        on_register_read(SimObjectId(1), CrossingPhase::Before);
        on_register_read(SimObjectId(1), CrossingPhase::After);
        on_step_slice();
    }

    #[test]
    fn logical_ids_sort_canonically() {
        let mut units = [SimUnitId(3), SimUnitId(0), SimUnitId(2), SimUnitId(1)];
        units.sort();
        assert_eq!(
            units,
            [SimUnitId(0), SimUnitId(1), SimUnitId(2), SimUnitId(3)]
        );

        let mut objects = [SimObjectId(9), SimObjectId(2), SimObjectId(5)];
        objects.sort();
        assert_eq!(objects, [SimObjectId(2), SimObjectId(5), SimObjectId(9)]);

        let mut clocks = [SimClockId(4), SimClockId(0), SimClockId(1)];
        clocks.sort();
        assert_eq!(clocks, [SimClockId(0), SimClockId(1), SimClockId(4)]);

        let mut seqs = [SimEventSeq(10), SimEventSeq(0), SimEventSeq(3)];
        seqs.sort();
        assert_eq!(seqs, [SimEventSeq(0), SimEventSeq(3), SimEventSeq(10)]);
    }
}
