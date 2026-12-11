//! Single-worker deterministic `SimCoordinator` state machine foundation.
use crate::profile::{DOMAIN_UNIT_TASKS, SimProfile, derive_seed};
use hirsel_rt_kernel::sim_hooks::{
    CrossingPoint, SimClockId, SimEventSeq, SimObjectId, SimUnitId, WorldProviderKind,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Execution state of a Unit managed by `SimCoordinator`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitSimState {
    Runnable,
    Running,
    Parked(ParkReason),
    Done,
}

/// Structured reason a simulated Unit is parked (used for quiescence and deadlock reporting).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParkReason {
    /// Waiting on cross-Unit inbox, send settlement, helper join, or cancel.
    LedgerWait,
    /// Waiting on a virtual clock timer (`sleep_until`, `receive_until`, `Until`).
    ClockTimer { clock: SimClockId, deadline_ns: u64 },
    /// Waiting on `clock.idle` / `clock.idle_armed`.
    ClockIdle { clock: SimClockId, armed_only: bool },
    /// Waiting on a world-level simulated provider (TCP/UDP/FS).
    WorldProvider {
        kind: WorldProviderKind,
        obj: SimObjectId,
    },
    /// Waiting on a legacy single-Unit `provide.next` server port.
    LegacyServedPort,
}

/// Strictly ordered arrival lanes preserving CONC-15 / CONC-17 ordering laws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArrivalLaneKey {
    /// Per-connection FIFO (CONC-17: items/close/seal-answer stay FIFO per connection).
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
}

/// Canonical scheduling move available to the cross-Unit chooser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SimMove {
    RunUnit(SimUnitId),
    DeliverArrival(ArrivalLaneKey),
}

/// Per-Unit coordinator bookkeeping indexed by stable `SimUnitId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimUnitEntry {
    pub id: SimUnitId,
    pub state: UnitSimState,
    pub crossings: u64,
}

/// One in-flight cross-Unit arrival queued on its `ArrivalLaneKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldArrival {
    pub seq: SimEventSeq,
    pub enqueued_step: u64,
    pub tag: u64,
}

/// Recorded crossing event observed by `SimCoordinator`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrossingRecord {
    pub step: u64,
    pub unit: Option<SimUnitId>,
    pub now_world_ns: u64,
    pub point: CrossingPoint,
}

/// Deterministic single-worker coordinator foundation for P1 Cross-Unit DST.
pub struct SimCoordinator {
    pub root_seed: u64,
    pub profile: SimProfile,
    pub now_world_ns: u64,
    pub next_unit_id: u64,
    pub next_object_id: u64,
    pub next_clock_id: u64,
    pub next_event_seq: u64,
    pub step_count: u64,
    pub current_unit: Option<SimUnitId>,
    /// All live and ended Units indexed by stable `SimUnitId` (canonical ascending order).
    pub units: BTreeMap<SimUnitId, SimUnitEntry>,
    /// Canonical sorted set of currently `Runnable` Units.
    pub ready_units: BTreeSet<SimUnitId>,
    /// Cross-Unit arrivals held before becoming visible to the target Unit.
    pub in_flight: BTreeMap<ArrivalLaneKey, VecDeque<HeldArrival>>,
    /// Observed crossing points in exact execution order.
    pub crossing_log: Vec<CrossingRecord>,
}

impl SimCoordinator {
    pub fn new(root_seed: u64) -> Self {
        Self::with_profile(root_seed, SimProfile::from_seed(root_seed))
    }

    pub fn with_profile(root_seed: u64, profile: SimProfile) -> Self {
        Self {
            root_seed,
            profile,
            now_world_ns: 0,
            next_unit_id: 0,
            next_object_id: 0,
            next_clock_id: 0,
            next_event_seq: 0,
            step_count: 0,
            current_unit: None,
            units: BTreeMap::new(),
            ready_units: BTreeSet::new(),
            in_flight: BTreeMap::new(),
            crossing_log: Vec::new(),
        }
    }

    pub fn alloc_unit_id(&mut self) -> SimUnitId {
        let id = SimUnitId(self.next_unit_id);
        self.next_unit_id += 1;
        id
    }

    pub fn alloc_object_id(&mut self) -> SimObjectId {
        let id = SimObjectId(self.next_object_id);
        self.next_object_id += 1;
        id
    }

    pub fn alloc_clock_id(&mut self) -> SimClockId {
        let id = SimClockId(self.next_clock_id);
        self.next_clock_id += 1;
        id
    }

    pub fn alloc_event_seq(&mut self) -> SimEventSeq {
        let seq = SimEventSeq(self.next_event_seq);
        self.next_event_seq += 1;
        seq
    }

    /// Derive the domain-separated intra-Unit `TestChooser` seed for `unit`.
    pub fn intra_unit_task_seed(&self, unit: SimUnitId) -> u64 {
        derive_seed(
            DOMAIN_UNIT_TASKS,
            &[&self.root_seed.to_le_bytes(), &unit.0.to_le_bytes()],
        )
    }

    /// Register a newly admitted Unit in `Runnable` state and enqueue it in `ready_units`.
    pub fn register_unit(&mut self) -> SimUnitId {
        let id = self.alloc_unit_id();
        self.units.insert(
            id,
            SimUnitEntry {
                id,
                state: UnitSimState::Runnable,
                crossings: 0,
            },
        );
        self.ready_units.insert(id);
        id
    }

    /// Transition `id` from `Runnable` into `Running`.
    pub fn mark_running(&mut self, id: SimUnitId) -> bool {
        let Some(entry) = self.units.get_mut(&id) else {
            return false;
        };
        if entry.state != UnitSimState::Runnable {
            return false;
        }
        self.ready_units.remove(&id);
        entry.state = UnitSimState::Running;
        self.current_unit = Some(id);
        true
    }

    /// Yield a running Unit back to `Runnable`.
    pub fn yield_unit(&mut self, id: SimUnitId) -> bool {
        let Some(entry) = self.units.get_mut(&id) else {
            return false;
        };
        if entry.state != UnitSimState::Running {
            return false;
        }
        entry.state = UnitSimState::Runnable;
        if self.current_unit == Some(id) {
            self.current_unit = None;
        }
        self.ready_units.insert(id);
        true
    }

    /// Park `id` with `reason`, removing it from `ready_units`.
    pub fn park_unit(&mut self, id: SimUnitId, reason: ParkReason) -> bool {
        let Some(entry) = self.units.get_mut(&id) else {
            return false;
        };
        if entry.state == UnitSimState::Done {
            return false;
        }
        self.ready_units.remove(&id);
        entry.state = UnitSimState::Parked(reason);
        if self.current_unit == Some(id) {
            self.current_unit = None;
        }
        true
    }

    /// Wake a `Parked` Unit into `Runnable` and insert it into `ready_units`.
    pub fn wake_unit(&mut self, id: SimUnitId) -> bool {
        let Some(entry) = self.units.get_mut(&id) else {
            return false;
        };
        if !matches!(entry.state, UnitSimState::Parked(_)) {
            return false;
        }
        entry.state = UnitSimState::Runnable;
        self.ready_units.insert(id);
        true
    }

    /// Mark `id` finished (`Done`).
    pub fn finish_unit(&mut self, id: SimUnitId) -> bool {
        let Some(entry) = self.units.get_mut(&id) else {
            return false;
        };
        self.ready_units.remove(&id);
        entry.state = UnitSimState::Done;
        if self.current_unit == Some(id) {
            self.current_unit = None;
        }
        true
    }

    /// Hold a cross-Unit arrival on `lane` in strict per-lane FIFO order.
    pub fn enqueue_arrival(&mut self, lane: ArrivalLaneKey, tag: u64) -> SimEventSeq {
        let seq = self.alloc_event_seq();
        let entry = HeldArrival {
            seq,
            enqueued_step: self.step_count,
            tag,
        };
        self.in_flight.entry(lane).or_default().push_back(entry);
        seq
    }

    /// Pop the oldest arrival from `lane`, removing empty lanes from the map.
    pub fn pop_arrival(&mut self, lane: ArrivalLaneKey) -> Option<HeldArrival> {
        let queue = self.in_flight.get_mut(&lane)?;
        let item = queue.pop_front();
        if queue.is_empty() {
            self.in_flight.remove(&lane);
        }
        item
    }

    /// Canonical sorted list of currently eligible moves: runnable Units in
    /// ascending `SimUnitId` order followed by non-empty arrival lanes in
    /// ascending `ArrivalLaneKey` order.
    pub fn eligible_moves(&self) -> Vec<SimMove> {
        let mut moves = Vec::with_capacity(self.ready_units.len() + self.in_flight.len());
        for &unit in &self.ready_units {
            moves.push(SimMove::RunUnit(unit));
        }
        for (&lane, queue) in &self.in_flight {
            if !queue.is_empty() {
                moves.push(SimMove::DeliverArrival(lane));
            }
        }
        moves
    }

    /// Whole-world quiescence predicate: no runnable Units and no in-flight arrivals.
    pub fn is_quiescent(&self) -> bool {
        self.ready_units.is_empty() && self.in_flight.values().all(VecDeque::is_empty)
    }

    /// Whether any registered Unit has not yet reached `Done`.
    pub fn has_live_units(&self) -> bool {
        self.units
            .values()
            .any(|entry| entry.state != UnitSimState::Done)
    }

    /// True when whole-world quiescence is reached with live parked Units remaining.
    pub fn is_deadlocked(&self) -> bool {
        self.is_quiescent() && self.has_live_units()
    }

    /// Record a crossing point observed on the active simulated worker.
    pub fn record_crossing(&mut self, point: CrossingPoint) {
        self.step_count += 1;
        if let Some(id) = self.current_unit
            && let Some(entry) = self.units.get_mut(&id)
        {
            entry.crossings += 1;
        }
        self.crossing_log.push(CrossingRecord {
            step: self.step_count,
            unit: self.current_unit,
            now_world_ns: self.now_world_ns,
            point,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligible_moves_and_arrivals_follow_canonical_id_ordering() {
        let mut coord = SimCoordinator::new(7);
        let root = coord.register_unit();
        let worker_a = coord.register_unit();
        let worker_b = coord.register_unit();
        assert_eq!(
            (root, worker_a, worker_b),
            (SimUnitId(0), SimUnitId(1), SimUnitId(2))
        );

        let conn_a = coord.alloc_object_id();
        let conn_b = coord.alloc_object_id();
        assert_eq!((conn_a, conn_b), (SimObjectId(0), SimObjectId(1)));

        let lane_end = ArrivalLaneKey::HelperEnd {
            child: worker_b,
            parent: root,
        };
        let lane_conn_b = ArrivalLaneKey::ConnToOwner {
            conn: conn_b,
            owner: worker_a,
        };
        let lane_conn_a = ArrivalLaneKey::ConnToOwner {
            conn: conn_a,
            owner: root,
        };

        // Enqueue in non-sorted lane order, with multiple items on one lane to verify FIFO.
        let s0 = coord.enqueue_arrival(lane_end, 99);
        let s1 = coord.enqueue_arrival(lane_conn_b, 10);
        let s2 = coord.enqueue_arrival(lane_conn_b, 20);
        let s3 = coord.enqueue_arrival(lane_conn_a, 1);
        assert_eq!(
            (s0, s1, s2, s3),
            (
                SimEventSeq(0),
                SimEventSeq(1),
                SimEventSeq(2),
                SimEventSeq(3)
            )
        );

        assert_eq!(
            coord.eligible_moves(),
            vec![
                SimMove::RunUnit(root),
                SimMove::RunUnit(worker_a),
                SimMove::RunUnit(worker_b),
                SimMove::DeliverArrival(lane_conn_a),
                SimMove::DeliverArrival(lane_conn_b),
                SimMove::DeliverArrival(lane_end),
            ]
        );

        // Per-connection FIFO preserved on pop.
        assert_eq!(coord.pop_arrival(lane_conn_b).map(|a| a.tag), Some(10));
        assert_eq!(coord.pop_arrival(lane_conn_b).map(|a| a.tag), Some(20));
        assert_eq!(coord.pop_arrival(lane_conn_b), None);
        assert!(!coord.in_flight.contains_key(&lane_conn_b));
    }

    #[test]
    fn quiescence_and_deadlock_detect_mutually_parked_units() {
        let mut coord = SimCoordinator::new(99);
        let u0 = coord.register_unit();
        let u1 = coord.register_unit();
        assert!(!coord.is_quiescent());
        assert!(!coord.is_deadlocked());

        assert!(coord.mark_running(u0));
        assert!(coord.park_unit(u0, ParkReason::LedgerWait));
        assert!(coord.mark_running(u1));
        assert!(coord.park_unit(u1, ParkReason::LedgerWait));

        assert!(coord.is_quiescent());
        assert!(coord.has_live_units());
        assert!(coord.is_deadlocked());

        // An in-flight arrival breaks quiescence until delivered.
        let lane = ArrivalLaneKey::HelperCancel { child: u1 };
        coord.enqueue_arrival(lane, 1);
        assert!(!coord.is_quiescent());
        assert!(!coord.is_deadlocked());

        assert!(coord.pop_arrival(lane).is_some());
        assert!(coord.wake_unit(u0));
        assert!(coord.wake_unit(u1));
        assert!(coord.finish_unit(u0));
        assert!(coord.finish_unit(u1));
        assert!(coord.is_quiescent());
        assert!(!coord.has_live_units());
        assert!(!coord.is_deadlocked());
    }
}
