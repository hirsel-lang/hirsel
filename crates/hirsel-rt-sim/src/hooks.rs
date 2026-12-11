//! RAII binding between `SimCoordinator`, `SimHooks`, `PoolHooks`, `unit::Wake`,
//! and the single-worker `units::sim::launch_sim` execution loop.
use crate::{
    arrivals::ArrivalLaneKey,
    coordinator::{ParkReason, SimCoordinator, SimMove},
    trace::SimDeadlock,
};
use hirsel_rt_kernel::{
    run_stop::{RunEnd, Stop},
    sim_hooks::{
        CrossingKind, CrossingPoint, SimArrival, SimClockId, SimEventSeq, SimHooks, SimHooksGuard,
        SimObjectId, SimUnitId, install_sim_hooks,
    },
    unit::{SimWakeGuard, UnitKey, Wake, install_sim_wake},
    units::{
        PoolHooks, Ready, SimPoolHooks, SimPoolHooksGuard,
        directory::Job,
        install_sim_pool_hooks,
        sim::{
            self as kernel_sim, SimDriver, SimLaunchOutcome, SimNext, mark_unit_queued,
            park_current_turn, wake_unit_phase, yield_current_unit,
        },
    },
};
use std::{cell::RefCell, collections::VecDeque};

/// Observed hook invocations recorded on the active `SimSession`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimHookCounters {
    pub park_deadlines: Vec<Option<u64>>,
    pub yield_count: u64,
    pub woken_keys: Vec<UnitKey>,
    pub stop_notified: u64,
    pub arrivals_intercepted: u64,
    pub arrivals_delivered: u64,
}

/// Terminal outcome of a `launch_sim` / `launch_sim_jobs` run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimRunOutcome {
    /// All Units finished cleanly; carries worst exit status.
    Exited(u8),
    /// A runtime `Stop` ended the run.
    Stopped(Stop),
    /// Whole-world quiescence reached with live parked Units remaining.
    Deadlock(SimDeadlock),
}

/// Complete result of a simulated execution including coordinator trace and hook counters.
pub struct SimRunResult {
    pub outcome: SimRunOutcome,
    pub coordinator: SimCoordinator,
    pub counters: SimHookCounters,
}

struct ActiveState {
    coordinator: SimCoordinator,
    counters: SimHookCounters,
    ready_events: VecDeque<(u64, Ready)>,
    deadlock: Option<SimDeadlock>,
}

thread_local! {
    static ACTIVE: RefCell<Option<ActiveState>> = const { RefCell::new(None) };
}

fn with_active<R>(f: impl FnOnce(&mut ActiveState) -> R) -> R {
    ACTIVE.with(|cell| {
        let mut slot = cell.borrow_mut();
        #[expect(
            clippy::expect_used,
            reason = "installed sim hooks are only live while SimSession holds ACTIVE"
        )]
        let state = slot.as_mut().expect("active SimSession");
        f(state)
    })
}

fn hook_on_crossing(point: CrossingPoint) {
    let should_yield = with_active(|state| {
        state.coordinator.record_crossing(point);
        !matches!(point.kind, CrossingKind::UnitEnd(_))
            && state.coordinator.has_other_eligible_moves()
    });
    // RefCell borrow is released before any stack switch out of the Unit.
    if should_yield {
        yield_current_unit();
    }
}

fn hook_next_unit_id() -> SimUnitId {
    with_active(|state| state.coordinator.alloc_unit_id())
}

fn hook_next_object_id() -> SimObjectId {
    with_active(|state| state.coordinator.alloc_object_id())
}

fn hook_next_clock_id() -> SimClockId {
    with_active(|state| state.coordinator.alloc_clock_id())
}

fn hook_next_event_seq() -> SimEventSeq {
    with_active(|state| state.coordinator.alloc_event_seq())
}

fn hook_now_world_ns() -> u64 {
    with_active(|state| state.coordinator.now_world_ns)
}

fn hook_on_unit_spawned(key: UnitKey) -> SimUnitId {
    with_active(|state| state.coordinator.register_unit_for_key(key))
}

fn hook_unit_id_for_key(key: UnitKey) -> Option<SimUnitId> {
    with_active(|state| state.coordinator.unit_id_for_key(key))
}

fn hook_current_unit_id() -> Option<SimUnitId> {
    with_active(|state| state.coordinator.current_unit)
}

fn hook_intra_unit_task_seed() -> Option<u64> {
    with_active(|state| {
        let unit = state.coordinator.current_unit?;
        Some(state.coordinator.intra_unit_task_seed(unit))
    })
}

fn hook_enqueue_arrival(lane: ArrivalLaneKey, arrival: SimArrival) -> Result<(), SimArrival> {
    with_active(|state| {
        state.counters.arrivals_intercepted += 1;
        state.coordinator.enqueue_sim_arrival(lane, arrival);
    });
    Ok(())
}

fn hook_register_object(addr: usize) -> SimObjectId {
    with_active(|state| state.coordinator.register_object_addr(addr))
}

fn hook_object_id(addr: usize) -> SimObjectId {
    with_active(|state| state.coordinator.object_id_for_addr(addr))
}

fn hook_unregister_object(addr: usize) {
    with_active(|state| state.coordinator.unregister_object_addr(addr));
}

fn hook_pool_park(deadline: Option<u64>) {
    with_active(|state| state.counters.park_deadlines.push(deadline));
    // RefCell borrow is released before switching off the Unit stack.
    park_current_turn(deadline);
}

fn hook_pool_maybe_yield() {
    let should_yield = with_active(|state| {
        state.counters.yield_count += 1;
        state
            .coordinator
            .record_crossing(CrossingPoint::after(CrossingKind::StepSlice, None));
        state.coordinator.has_other_eligible_moves()
    });
    // RefCell borrow is released before switching off the Unit stack.
    if should_yield {
        yield_current_unit();
    }
}

fn hook_pool_has_ready() -> bool {
    with_active(|state| !state.ready_events.is_empty())
}

fn hook_pool_take_ready(each: &mut dyn FnMut(u64, Ready)) {
    let drained: Vec<(u64, Ready)> = with_active(|state| state.ready_events.drain(..).collect());
    for (tag, ready) in drained {
        each(tag, ready);
    }
}

fn hook_wake_unit(key: UnitKey) {
    let _ = wake_unit_phase(key);
    with_active(|state| {
        state.counters.woken_keys.push(key);
        if let Some(sim_id) = state.coordinator.unit_id_for_key(key) {
            state.coordinator.wake_unit(sim_id);
        }
    });
}

fn hook_wake_stop(_end: &RunEnd) {
    with_active(|state| state.counters.stop_notified += 1);
}

fn hook_spin_peer(_key: UnitKey, _ready: &mut dyn FnMut() -> bool) -> bool {
    // Disables `spin_connection` completely under `--sim` (P1 §1.1).
    false
}

fn hook_park_receiver() {
    hook_pool_park(None);
}

static SIM_HOOKS_TABLE: SimHooks = SimHooks {
    on_crossing: hook_on_crossing,
    next_unit_id: hook_next_unit_id,
    next_object_id: hook_next_object_id,
    next_clock_id: hook_next_clock_id,
    next_event_seq: hook_next_event_seq,
    now_world_ns: hook_now_world_ns,
    on_unit_spawned: hook_on_unit_spawned,
    unit_id_for_key: hook_unit_id_for_key,
    current_unit_id: hook_current_unit_id,
    intra_unit_task_seed: hook_intra_unit_task_seed,
    enqueue_arrival: hook_enqueue_arrival,
    register_object: hook_register_object,
    object_id: hook_object_id,
    unregister_object: hook_unregister_object,
};

static SIM_POOL_HOOKS_TABLE: PoolHooks = PoolHooks::for_sim(SimPoolHooks {
    park: hook_pool_park,
    maybe_yield: hook_pool_maybe_yield,
    has_ready: hook_pool_has_ready,
    take_ready: hook_pool_take_ready,
});

static SIM_WAKE_TABLE: Wake = Wake {
    unit: hook_wake_unit,
    stop: hook_wake_stop,
    spin_peer: hook_spin_peer,
    park_receiver: hook_park_receiver,
};

/// Scoped single-thread simulator session installing `SimHooks`, `PoolHooks`,
/// and `Wake` callbacks on the current OS thread and restoring them on drop.
pub struct SimSession {
    previous: Option<ActiveState>,
    finished: bool,
    _sim_guard: SimHooksGuard,
    _pool_guard: SimPoolHooksGuard,
    _wake_guard: SimWakeGuard,
}

impl SimSession {
    /// Install `coordinator` on the current thread with all simulator hooks active.
    pub fn enter(coordinator: SimCoordinator) -> Self {
        let previous = ACTIVE.with(|cell| {
            cell.borrow_mut().replace(ActiveState {
                coordinator,
                counters: SimHookCounters::default(),
                ready_events: VecDeque::new(),
                deadlock: None,
            })
        });
        let sim_guard = install_sim_hooks(&SIM_HOOKS_TABLE);
        let pool_guard = install_sim_pool_hooks(&SIM_POOL_HOOKS_TABLE);
        let wake_guard = install_sim_wake(&SIM_WAKE_TABLE);
        Self {
            previous,
            finished: false,
            _sim_guard: sim_guard,
            _pool_guard: pool_guard,
            _wake_guard: wake_guard,
        }
    }

    pub fn with_coordinator<R>(&self, f: impl FnOnce(&mut SimCoordinator) -> R) -> R {
        with_active(|state| f(&mut state.coordinator))
    }

    pub fn push_ready(&self, tag: u64, ready: Ready) {
        with_active(|state| state.ready_events.push_back((tag, ready)));
    }

    pub fn counters(&self) -> SimHookCounters {
        with_active(|state| state.counters.clone())
    }

    /// Exit the session and return the accumulated `SimCoordinator` and hook counters.
    pub fn finish(self) -> (SimCoordinator, SimHookCounters) {
        let (coordinator, counters, _) = self.finish_inner();
        (coordinator, counters)
    }

    fn finish_inner(mut self) -> (SimCoordinator, SimHookCounters, Option<SimDeadlock>) {
        self.finished = true;
        let taken = ACTIVE.with(|cell| {
            let previous = self.previous.take();
            std::mem::replace(&mut *cell.borrow_mut(), previous)
        });
        #[expect(
            clippy::expect_used,
            reason = "SimSession installed ACTIVE on entry and owns it until finish/drop"
        )]
        let state = taken.expect("active SimSession");
        (state.coordinator, state.counters, state.deadlock)
    }
}

impl Drop for SimSession {
    fn drop(&mut self) {
        if !self.finished {
            ACTIVE.with(|cell| {
                *cell.borrow_mut() = self.previous.take();
            });
        }
    }
}

/// `SimDriver` implementation delegating to the thread-local `ActiveState`.
struct SessionDriver;

impl SimDriver for SessionDriver {
    fn on_unit_yielded(&mut self, key: UnitKey) {
        with_active(|state| {
            if let Some(id) = state.coordinator.unit_id_for_key(key) {
                state.coordinator.yield_unit(id);
            }
        });
    }

    fn on_unit_parked(&mut self, key: UnitKey, deadline: Option<u64>) {
        with_active(|state| {
            if let Some(id) = state.coordinator.unit_id_for_key(key) {
                let reason = match deadline {
                    Some(deadline_ns) => ParkReason::ClockTimer {
                        clock: SimClockId(0),
                        deadline_ns,
                    },
                    None => ParkReason::LedgerWait,
                };
                state.coordinator.park_unit(id, reason);
            }
        });
    }

    fn on_unit_finished(&mut self, key: UnitKey) {
        with_active(|state| {
            if let Some(id) = state.coordinator.unit_id_for_key(key) {
                state.coordinator.finish_unit(id);
            }
        });
    }

    fn next_step(&mut self) -> SimNext {
        enum Action {
            Run(UnitKey, SimUnitId),
            Deliver(ArrivalLaneKey, Option<SimArrival>),
            Done,
            Deadlock(String),
        }

        let action = with_active(|state| match state.coordinator.pick_next_move() {
            Some(SimMove::RunUnit(sim_id)) => {
                if let Some(key) = state.coordinator.unit_key_for(sim_id)
                    && state.coordinator.mark_running(sim_id)
                {
                    Action::Run(key, sim_id)
                } else {
                    // Unit retired or already transitioned; re-poll.
                    Action::Deliver(ArrivalLaneKey::HelperCancel { child: sim_id }, None)
                }
            }
            Some(SimMove::DeliverArrival(lane)) => {
                let payload = state
                    .coordinator
                    .pop_arrival(lane)
                    .and_then(|held| held.payload);
                state.counters.arrivals_delivered += 1;
                Action::Deliver(lane, payload)
            }
            None => {
                if state.coordinator.has_live_units() {
                    let dl = state.coordinator.build_deadlock();
                    let text = dl.to_string();
                    state.deadlock = Some(dl);
                    Action::Deadlock(text)
                } else {
                    Action::Done
                }
            }
        });

        match action {
            Action::Run(key, sim_id) => SimNext::Run(key, sim_id),
            Action::Done => SimNext::Done,
            Action::Deadlock(text) => SimNext::Deadlock(text),
            Action::Deliver(lane, payload) => {
                // RefCell borrow is dropped BEFORE delivering into target port so
                // `publish_direct -> wake_key -> hook_wake_unit` can safely borrow ACTIVE.
                if let Some(payload) = payload {
                    payload.deliver();
                }
                // Ensure a parked target Unit wakes even if its port was not armed yet.
                let wake_key = with_active(|state| {
                    let target = lane.target_unit();
                    if state.coordinator.is_unit_parked(target) {
                        state.coordinator.wake_unit(target);
                        state.coordinator.unit_key_for(target)
                    } else {
                        None
                    }
                });
                if let Some(key) = wake_key {
                    mark_unit_queued(key);
                }
                SimNext::Delivered
            }
        }
    }

    fn live_unit_keys(&self) -> Vec<UnitKey> {
        with_active(|state| state.coordinator.live_unit_keys())
    }

    fn on_teardown(&mut self) {
        with_active(|state| state.coordinator.clear_in_flight());
    }
}

/// Launch a simulated multi-Unit run with `seed` on a single deterministic worker (`w = 1`).
pub fn launch_sim(
    seed: u64,
    root_limit: u64,
    run: &(dyn Fn() -> u8 + Sync),
) -> Result<SimRunResult, String> {
    launch_sim_with(SimCoordinator::new(seed), 1, root_limit, run)
}

/// Launch `k` root Units under a pre-configured `SimCoordinator` (`w = 1`, zero OS threads).
pub fn launch_sim_with(
    coordinator: SimCoordinator,
    k: usize,
    root_limit: u64,
    run: &(dyn Fn() -> u8 + Sync),
) -> Result<SimRunResult, String> {
    let session = SimSession::enter(coordinator);
    let mut driver = SessionDriver;
    let raw = kernel_sim::launch_sim(k, root_limit, run, &mut driver)?;
    let (coordinator, counters, deadlock) = session.finish_inner();
    let outcome = map_outcome(raw, deadlock, &coordinator);
    Ok(SimRunResult {
        outcome,
        coordinator,
        counters,
    })
}

/// Launch explicit root `Job`s under `coordinator` (`w = 1`, zero OS threads).
pub fn launch_sim_jobs(
    coordinator: SimCoordinator,
    root_limit: u64,
    jobs: Vec<Job>,
) -> Result<SimRunResult, String> {
    let session = SimSession::enter(coordinator);
    let mut driver = SessionDriver;
    let raw = kernel_sim::launch_sim_jobs(root_limit, jobs, &mut driver)?;
    let (coordinator, counters, deadlock) = session.finish_inner();
    let outcome = map_outcome(raw, deadlock, &coordinator);
    Ok(SimRunResult {
        outcome,
        coordinator,
        counters,
    })
}

fn map_outcome(
    raw: SimLaunchOutcome,
    deadlock: Option<SimDeadlock>,
    coordinator: &SimCoordinator,
) -> SimRunOutcome {
    match raw {
        SimLaunchOutcome::Exited(code) => SimRunOutcome::Exited(code),
        SimLaunchOutcome::Stopped(stop) => SimRunOutcome::Stopped(stop),
        SimLaunchOutcome::Deadlock(_) => {
            SimRunOutcome::Deadlock(deadlock.unwrap_or_else(|| coordinator.build_deadlock()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_rt_kernel::{
        sim_hooks::{
            self, CrossingPhase, alloc_clock_id, alloc_event_seq, alloc_object_id, alloc_unit_id,
            now_world_ns, on_register_publish, on_register_read, on_step_slice,
        },
        unit::{sim_park_receiver, sim_spin_peer, wake_key},
        units::{hooks::has_xready, hooks::take_xready, maybe_yield, park},
    };

    #[test]
    fn sim_session_wires_sim_hooks_pool_hooks_and_wake_contract() {
        assert!(!sim_hooks::is_active());
        assert_eq!(alloc_unit_id(), None);

        let session = SimSession::enter(SimCoordinator::new(0x2a));
        assert!(sim_hooks::is_active());

        // Logical ID allocation routes through SimCoordinator monotonically.
        assert_eq!(alloc_unit_id(), Some(SimUnitId(0)));
        assert_eq!(alloc_unit_id(), Some(SimUnitId(1)));
        assert_eq!(alloc_object_id(), Some(SimObjectId(0)));
        assert_eq!(alloc_clock_id(), Some(SimClockId(0)));
        assert_eq!(alloc_event_seq(), Some(SimEventSeq(0)));
        assert_eq!(now_world_ns(), Some(0));

        // P2 register hooks & StepSlice record deterministically.
        let reg = SimObjectId(7);
        on_register_publish(reg);
        on_register_read(reg, CrossingPhase::Before);
        on_register_read(reg, CrossingPhase::After);
        on_step_slice();

        // PoolHooks park / maybe_yield / has_xready / take_xready intercept cleanly.
        park(Some(5_000));
        maybe_yield();
        assert!(!has_xready());
        session.push_ready(11, Ready::READABLE);
        session.push_ready(22, Ready::WRITABLE);
        assert!(has_xready());
        let mut seen = Vec::new();
        take_xready(|tag, ready| seen.push((tag, ready)));
        assert_eq!(seen, vec![(11, Ready::READABLE), (22, Ready::WRITABLE)]);
        assert!(!has_xready());

        // Wake overrides disable spin_peer and route unit wakes & park_receiver.
        let key = UnitKey::new(3, 1);
        let mut ready_probe_called = false;
        assert!(!sim_spin_peer(key, &mut || {
            ready_probe_called = true;
            true
        }));
        assert!(!ready_probe_called);
        wake_key(key);
        sim_park_receiver();

        let (coord, counters) = session.finish();
        assert!(!sim_hooks::is_active());
        assert_eq!(alloc_unit_id(), None);

        assert_eq!(counters.park_deadlines, vec![Some(5_000), None]);
        assert_eq!(counters.yield_count, 1);
        assert_eq!(counters.woken_keys, vec![key]);
        assert_eq!(coord.crossing_log.len(), 5);
        assert_eq!(
            coord.crossing_log[0].point,
            CrossingPoint::after(CrossingKind::RegisterPublish(reg), Some(reg))
        );
        assert_eq!(
            coord.crossing_log[1].point,
            CrossingPoint::before(CrossingKind::RegisterRead(reg), Some(reg))
        );
        assert_eq!(
            coord.crossing_log[2].point,
            CrossingPoint::after(CrossingKind::RegisterRead(reg), Some(reg))
        );
        assert_eq!(
            coord.crossing_log[3].point,
            CrossingPoint::after(CrossingKind::StepSlice, None)
        );
        assert_eq!(
            coord.crossing_log[4].point,
            CrossingPoint::after(CrossingKind::StepSlice, None)
        );
    }
}
