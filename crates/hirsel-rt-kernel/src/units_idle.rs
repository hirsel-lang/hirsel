//! The idle searcher's spin before it parks, and its backoff.

use super::{Pool, Unit, UnitPointer, check_slot, find, now};
use std::sync::atomic::Ordering;

/// Each idle search that ends without work halves the next one's spin, down
/// to `spin_ns >> IDLE_SPIN_BACKOFF_MAX` (250 ns from `IDLE_SPIN_NS`).
const IDLE_SPIN_BACKOFF_MAX: u32 = 3;
/// Within a run of misses every `IDLE_SPIN_PROBE`th search spins in full, so
/// gaps that a short spin cannot catch but the full one can still bring the
/// budget back.
const IDLE_SPIN_PROBE: u32 = 8;

/// The spin before the idle searcher parks, after `misses` consecutive idle
/// searches ended without work. A search that finds work resets `misses`, so
/// steady short gaps keep the full spin; a pool whose gaps outlast the spin
/// stops paying the full spin for each gap. The spin only saves a wake: a
/// parking worker re-checks the queues under the idle lock and a producer
/// that sees no searcher wakes a parked one, so its length never loses work.
fn idle_spin_budget(spin_ns: u64, misses: u32) -> u64 {
    if misses % IDLE_SPIN_PROBE == IDLE_SPIN_PROBE - 1 {
        spin_ns
    } else {
        spin_ns >> misses.min(IDLE_SPIN_BACKOFF_MAX)
    }
}

/// Spin as the pool's one idle searcher for `idle_spin_budget`, then give up
/// so the caller parks. Only the searcher touches `spin_misses`, so relaxed
/// accesses suffice.
#[inline(always)]
pub(super) fn idle_search(p: &Pool, ix: usize) -> Option<UnitPointer<Unit>> {
    let misses = p.spin_misses.load(Ordering::Relaxed);
    let found = idle_spin(p, ix, idle_spin_budget(p.spin_ns, misses));
    p.spin_misses.store(
        if found.is_some() {
            0
        } else {
            misses.wrapping_add(1)
        },
        Ordering::Relaxed,
    );
    found
}

#[inline(always)]
fn idle_spin(p: &Pool, ix: usize, budget_ns: u64) -> Option<UnitPointer<Unit>> {
    // Poll ready slot completions once before spinning so an already-posted
    // CQE is claimed immediately without burning PAUSE iterations.
    check_slot(p, ix);
    if p.work.queued(Ordering::Relaxed) > 0
        && let Some(u) = find(p, ix)
    {
        return Some(u);
    }
    let t0 = now();
    let mut i = 0u32;
    loop {
        if p.work.queued(Ordering::Relaxed) > 0
            && let Some(u) = find(p, ix)
        {
            return Some(u);
        }
        i = i.wrapping_add(1);
        if i & 15 == 0 {
            if now() - t0 > budget_ns
                || p.stop.load(Ordering::Relaxed)
                || crate::run_stop::is_ended()
            {
                return None;
            }
            if i & 63 == 0 {
                check_slot(p, ix);
            }
        }
        std::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::idle_spin_budget;
    use crate::units::launch::IDLE_SPIN_NS;

    /// The backoff halves per miss down to an eighth, never spins longer than
    /// configured, and spins in full on every eighth miss so a pool whose gaps
    /// only the full spin catches recovers it. A disabled spin stays disabled.
    #[test]
    fn idle_spin_budget_backs_off_and_probes_in_full() {
        let budgets: Vec<u64> = (0..17).map(|m| idle_spin_budget(IDLE_SPIN_NS, m)).collect();
        assert_eq!(
            budgets,
            [
                2_000, 1_000, 500, 250, 250, 250, 250, 2_000, 250, 250, 250, 250, 250, 250, 250,
                2_000, 250
            ]
        );
        assert_eq!(idle_spin_budget(IDLE_SPIN_NS, u32::MAX), IDLE_SPIN_NS);
        assert_eq!(idle_spin_budget(IDLE_SPIN_NS, u32::MAX - 1), 250);
        assert!((0..64).all(|m| idle_spin_budget(0, m) == 0));
    }
}
