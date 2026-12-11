//! RAII binding between `SimCoordinator`, `SimHooks`, `PoolHooks`, and `unit::Wake`.
use crate::coordinator::SimCoordinator;
use hirsel_rt_kernel::{
    run_stop::RunEnd,
    sim_hooks::{
        CrossingKind, CrossingPoint, SimClockId, SimEventSeq, SimHooks, SimHooksGuard, SimObjectId,
        SimUnitId, install_sim_hooks,
    },
    unit::{SimWakeGuard, UnitKey, Wake, install_sim_wake},
    units::{PoolHooks, Ready, SimPoolHooks, SimPoolHooksGuard, install_sim_pool_hooks},
};
use std::{cell::RefCell, collections::VecDeque};

/// Observed hook invocations recorded on the active `SimSession`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimHookCounters {
    pub park_deadlines: Vec<Option<u64>>,
    pub yield_count: u64,
    pub woken_keys: Vec<UnitKey>,
    pub stop_notified: u64,
}

struct ActiveState {
    coordinator: SimCoordinator,
    counters: SimHookCounters,
    ready_events: VecDeque<(u64, Ready)>,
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
    with_active(|state| state.coordinator.record_crossing(point));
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

fn hook_pool_park(deadline: Option<u64>) {
    with_active(|state| state.counters.park_deadlines.push(deadline));
}

fn hook_pool_maybe_yield() {
    with_active(|state| {
        state.counters.yield_count += 1;
        state
            .coordinator
            .record_crossing(CrossingPoint::after(CrossingKind::StepSlice, None));
    });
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
    with_active(|state| state.counters.woken_keys.push(key));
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
    pub fn finish(mut self) -> (SimCoordinator, SimHookCounters) {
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
        (state.coordinator, state.counters)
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
