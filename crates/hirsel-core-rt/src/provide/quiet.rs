//! Cell waits at quiescence (FAIL-15). Each `clock.idle` and `provide.next`
//! wait registers under its run (tasks/quiet.rs); a quiescent run wakes only
//! its own. A cancelled wait forgets its registration, so every registered
//! token and every clock deadline is a wait still parked.
use super::{Cell, cell, lock, ready_all};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};

/// Waits by token: their cell and the run they wait in (0 for a waiter with
/// no scheduler).
pub(super) type Waits = Mutex<BTreeMap<u64, (usize, usize)>>;
/// `clock.idle` waits anywhere in the process.
pub(super) static IDLE: Waits = Mutex::new(BTreeMap::new());
/// `next` waits anywhere in the process.
pub(super) static SERVERS: Waits = Mutex::new(BTreeMap::new());
/// Timers parked on auto-advancing `SimClock` cells anywhere in the process.
pub(super) static AUTO_TIMERS: Waits = Mutex::new(BTreeMap::new());

/// Register the running task's wait `token` on cell `state`.
pub(super) fn register(waits: &Waits, token: u64, state: *mut u8) {
    lock(waits).insert(token, (state.addr(), hirsel_rt_kernel::tasks::run_tag()));
}

use hirsel_rt_kernel::cell::Scope;

enum Wake {
    Token(u64),
    Channel(hirsel_rt_kernel::readiness::Readies, u64),
}

fn wake_auto_clocks(scope: Scope) -> Vec<Wake> {
    let raw: Vec<(u64, usize)> = {
        let auto = lock(&AUTO_TIMERS);
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (&token, &(state, run)) in auto.iter() {
            if scope.has(token, run) && seen.insert(state) {
                out.push((token, state));
            }
        }
        out
    };
    if raw.is_empty() {
        return Vec::new();
    }
    let mut ordered = Vec::with_capacity(raw.len());
    let mut min_mono: Option<u64> = None;
    let mut min_wall: Option<u64> = None;
    for (first_token, state) in raw {
        // SAFETY: a parked timer in AUTO_TIMERS pins its run and its cell slot.
        let Cell::Clock(clock) = (unsafe { cell(state as *mut u8) }) else {
            continue;
        };
        let clock = lock(clock);
        if !clock.auto_advance {
            continue;
        }
        if let Some(at) = clock.next_deadline() {
            min_mono = Some(min_mono.map_or(at, |cur| cur.min(at)));
        }
        if let Some(at) = clock.wall_timers.iter().map(|&(at, _)| at).min() {
            min_wall = Some(min_wall.map_or(at, |cur| cur.min(at)));
        }
        ordered.push((clock.id, first_token, state));
    }
    // Order clocks canonically by `(SimClockId, first_token)` rather than raw
    // heap address (`state.addr()`).
    ordered.sort_unstable_by_key(|&(clock_id, first_token, _)| (clock_id, first_token));
    let candidates: Vec<usize> = ordered.into_iter().map(|(_, _, state)| state).collect();
    let mut wakes = Vec::new();
    let mut fired_tokens = Vec::new();
    if let Some(target) = min_mono {
        for &state in &candidates {
            // SAFETY: as above.
            let Cell::Clock(clock) = (unsafe { cell(state as *mut u8) }) else {
                continue;
            };
            let mut clock = lock(clock);
            if !clock.auto_advance || clock.next_deadline() != Some(target) {
                continue;
            }
            let before = clock.mono;
            clock.mono = clock.mono.max(target);
            clock.boot = clock.boot.saturating_add(clock.mono - before);
            let now = clock.mono;
            let mut due = Vec::new();
            clock.timers.retain(|&(at, sequence, token)| {
                if at <= now {
                    due.push((at, sequence, token));
                    false
                } else {
                    true
                }
            });
            due.sort_unstable();
            for (at, sequence, token) in due {
                while clock
                    .channel_timers
                    .first()
                    .is_some_and(|arm| arm < (at, sequence))
                {
                    let (readies, ch_token) = clock.channel_timers.pop_first();
                    fired_tokens.push(ch_token);
                    wakes.push(Wake::Channel(readies, ch_token));
                }
                fired_tokens.push(token);
                wakes.push(Wake::Token(token));
            }
            while clock
                .channel_timers
                .first()
                .is_some_and(|(at, _)| at <= now)
            {
                let (readies, ch_token) = clock.channel_timers.pop_first();
                fired_tokens.push(ch_token);
                wakes.push(Wake::Channel(readies, ch_token));
            }
        }
    } else if let Some(target) = min_wall {
        for &state in &candidates {
            // SAFETY: as above.
            let Cell::Clock(clock) = (unsafe { cell(state as *mut u8) }) else {
                continue;
            };
            let mut clock = lock(clock);
            let earliest = clock.wall_timers.iter().map(|&(at, _)| at).min();
            if !clock.auto_advance || earliest != Some(target) {
                continue;
            }
            clock.wall = clock.wall.max(target);
            let now = clock.wall;
            let mut due = Vec::new();
            clock.wall_timers.retain(|&(at, token)| {
                if at <= now {
                    due.push((at, token));
                    false
                } else {
                    true
                }
            });
            due.sort_by_key(|&(at, _)| at);
            for (_, token) in due {
                fired_tokens.push(token);
                wakes.push(Wake::Token(token));
            }
        }
    }
    if !fired_tokens.is_empty() {
        let mut auto = lock(&AUTO_TIMERS);
        for token in fired_tokens {
            auto.remove(&token);
        }
    }
    wakes
}

/// The scope is quiescent (FAIL-15): wake its `clock.idle` waits, auto-advance
/// any `SimClock` with a pending timer if no `clock.idle` wait advances time,
/// and if nothing advances time, answer `None` to each `next` with no queued
/// call. Every mark is made before the first ready is pushed, since a ready
/// lets another unit of the run run on. Returns whether it readied one.
pub(super) fn wake_quiescent(scope: Scope) -> bool {
    if hirsel_rt_kernel::sim_hooks::is_active() {
        // Under `--sim`, Phases 1-3 (`clock.idle`, monotonic timers, wall timers)
        // are owned centrally by `SimCoordinator::advance_quiescent()`. Phase 4
        // calls `cell::quiesce(Scope::All)` to wake parked legacy `provide.next`
        // servers with `None`.
        let servers: Vec<(u64, usize)> = lock(&SERVERS)
            .iter()
            .filter(|&(&token, &(_, run))| scope.has(token, run))
            .map(|(&token, &(cell, _))| (token, cell))
            .collect();
        let tokens: Vec<u64> = servers
            .into_iter()
            .filter_map(|(token, state)| {
                // SAFETY: a parked `next` pins its run and so its port.
                let Cell::Port(port) = (unsafe { cell(state as *mut u8) }) else {
                    return None;
                };
                let mut port = lock(port);
                if port.queued().is_some() {
                    return None;
                }
                let entry = port.servers.iter_mut().find(|(t, _)| *t == token)?;
                if entry.1 {
                    return None;
                }
                entry.1 = true;
                Some(token)
            })
            .collect();
        let any = !tokens.is_empty();
        ready_all(tokens);
        return any;
    }
    let mut idle = lock(&IDLE);
    let woken: Vec<(u64, usize)> = idle
        .iter()
        .filter(|&(&token, &(_, run))| scope.has(token, run))
        .map(|(&token, &(cell, _))| (token, cell))
        .collect();
    let mut advances = false; // a woken idle wait answers a deadline
    // An `idle_armed` wait on a clock with no deadline waited on stays parked
    // and registered, and is not woken.
    let woken: Vec<(u64, usize)> = woken
        .into_iter()
        .filter(|&(token, state)| {
            // SAFETY: a parked idle wait pins its run and so its cell.
            let Cell::Clock(clock) = (unsafe { cell(state as *mut u8) }) else {
                return true;
            };
            let mut clock = lock(clock);
            let armed = clock.next_deadline().is_some();
            let Some(entry) = clock.idle.iter_mut().find(|(t, _, _)| *t == token) else {
                return true;
            };
            if entry.2 && !armed {
                return false;
            }
            entry.1 = true;
            advances |= armed;
            true
        })
        .collect();
    for &(token, _) in &woken {
        idle.remove(&token);
    }
    drop(idle);
    let auto_wakes = if advances {
        Vec::new()
    } else {
        wake_auto_clocks(scope)
    };
    advances |= !auto_wakes.is_empty();
    let servers: Vec<(u64, usize)> = lock(&SERVERS)
        .iter()
        .filter(|&(&token, &(_, run))| !advances && scope.has(token, run))
        .map(|(&token, &(cell, _))| (token, cell))
        .collect();
    let served = servers.into_iter().filter(|&(token, state)| {
        // SAFETY: a parked `next` pins its run and so its port; no ready is
        // pushed yet, so nothing of the run runs to end it.
        let Cell::Port(port) = (unsafe { cell(state as *mut u8) }) else {
            return false;
        };
        let mut port = lock(port);
        if port.queued().is_some() {
            return false;
        }
        let entry = port.servers.iter_mut().find(|(t, _)| *t == token);
        entry.map(|e| e.1 = true).is_some()
    });
    let mut tokens: Vec<u64> = woken.into_iter().map(|(token, _)| token).collect();
    tokens.extend(served.map(|(token, _)| token));
    let any = !tokens.is_empty() || !auto_wakes.is_empty();
    ready_all(tokens);
    for wake in auto_wakes {
        match wake {
            Wake::Token(token) => hirsel_rt_kernel::readiness::hirsel_core_ready(token),
            Wake::Channel(readies, token) => readies.push(token),
        }
    }
    any
}

/// A wait on a clock or process cancelled while it waited: forget it.
pub(super) fn forget_wait(cell: &Cell, token: u64) {
    match cell {
        Cell::Clock(clock) => {
            let mut clock = lock(clock);
            if hirsel_rt_kernel::sim_hooks::is_active() {
                let clock_id = clock.id;
                drop(clock);
                hirsel_rt_kernel::sim_hooks::clock_cancel_wait(clock_id, token);
                return;
            }
            clock.timers.retain(|&(_, _, t)| t != token);
            clock.wall_timers.retain(|&(_, t)| t != token);
            clock.idle.retain(|&(t, _, _)| t != token);
            drop(clock);
            lock(&IDLE).remove(&token);
            lock(&AUTO_TIMERS).remove(&token);
        }
        Cell::Process(process) => lock(process).waiters.retain(|&t| t != token),
        Cell::Random(_) | Cell::Port(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provide::{cells::test_slot, clock::ClockCell};
    use hirsel_rt_kernel::sim_hooks::SimClockId;

    #[test]
    fn wake_auto_clocks_orders_by_sim_clock_id_not_pointer_address() {
        let slot_a = test_slot(Cell::Clock(Mutex::new(ClockCell {
            auto_advance: true,
            ..ClockCell::default()
        })));
        let slot_b = test_slot(Cell::Clock(Mutex::new(ClockCell {
            auto_advance: true,
            ..ClockCell::default()
        })));
        let addr_a = (&raw const *slot_a) as usize;
        let addr_b = (&raw const *slot_b) as usize;

        // Place the LOWER SimClockId at the HIGHER heap address so pointer
        // ordering and SimClockId ordering strictly disagree.
        let (high_slot, low_slot) = if addr_a > addr_b {
            (&slot_a, &slot_b)
        } else {
            (&slot_b, &slot_a)
        };
        let high_addr = (&raw const **high_slot) as usize;
        let low_addr = (&raw const **low_slot) as usize;
        assert!(high_addr > low_addr);

        // Unique tokens scoped to this test so parallel unit tests never collide.
        let token_first = 0x7000_0000_0001u64;
        let token_second = 0x7000_0000_0002u64;
        let run_id = 0x51a0_0000usize;

        if let Cell::Clock(c) = &high_slot.cell {
            let mut c = lock(c);
            c.id = SimClockId(1);
            c.timers.push((1_000, 1, token_first));
        }
        if let Cell::Clock(c) = &low_slot.cell {
            let mut c = lock(c);
            c.id = SimClockId(2);
            c.timers.push((1_000, 1, token_second));
        }
        {
            let mut auto = lock(&AUTO_TIMERS);
            // Insert higher SimClockId first with a smaller address.
            auto.insert(token_second, (low_addr, run_id));
            auto.insert(token_first, (high_addr, run_id));
        }

        let wakes = wake_auto_clocks(Scope::Run(run_id));
        let tokens: Vec<u64> = wakes
            .into_iter()
            .filter_map(|w| match w {
                Wake::Token(t) => Some(t),
                Wake::Channel(_, _) => None,
            })
            .collect();
        // SimClockId(1) (at high_addr) MUST wake before SimClockId(2) (at low_addr).
        assert_eq!(tokens, vec![token_first, token_second]);

        // Clean up in case of any residual entry.
        let mut auto = lock(&AUTO_TIMERS);
        auto.remove(&token_first);
        auto.remove(&token_second);
    }
}
