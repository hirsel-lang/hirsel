/// Scheduler timestamps use the maximal deadline when the host clock refuses a sample.
#[inline(never)]
pub fn monotonic_ns() -> u64 {
    #[cfg(feature = "sim-world")]
    if let Some(now) = crate::sim_hooks::now_world_ns() {
        return now;
    }
    let now = crate::host::clock::monotonic_ns().unwrap_or(u64::MAX);
    if now != u64::MAX {
        crate::worker_tls::observe_turn_clock(now);
    }
    now
}

/// Record a fresh host `CLOCK_MONOTONIC` observation (e.g. from guest `clock.mono_ns()`)
/// into the active worker turn's clock cache so subsequent scheduler checks avoid
/// redundant vDSO reads. Never affects `sim-world` virtual clocks.
#[inline(always)]
pub fn observe_host_monotonic_ns(ns: u64) {
    crate::worker_tls::observe_turn_clock(ns);
}

/// Internal runtime/scheduler monotonic read that reuses the active worker turn's
/// bounded clock cache when available, and falls back to an exact [`monotonic_ns`]
/// read outside an active turn, after the per-turn budget expires, or under `sim-world`.
#[inline(always)]
pub fn turn_monotonic_ns() -> u64 {
    #[cfg(feature = "sim-world")]
    if let Some(now) = crate::sim_hooks::now_world_ns() {
        return now;
    }
    if let Some(cached) = crate::worker_tls::take_turn_clock() {
        return cached;
    }
    monotonic_ns()
}

/// One sample retires the entire due prefix of the timer heap. Only the
/// resulting wakes reach a recorded scheduler, in readiness-then-timer order.
/// The OS provider uses the same clock to decide whether a sleep is due.
pub struct TimerSample(u64);

impl TimerSample {
    pub fn now() -> Self {
        #[cfg(feature = "unit-check")]
        if let Some(at) = TIMER_SAMPLE.get() {
            return Self(at);
        }
        Self(monotonic_ns())
    }

    /// Scheduler-turn timer sample: honors `unit-check` injected samples and
    /// `sim-world` virtual clocks, and reuses the active turn's cached clock on
    /// live workers.
    #[inline(always)]
    pub(crate) fn from_turn() -> Self {
        #[cfg(feature = "unit-check")]
        if let Some(at) = TIMER_SAMPLE.get() {
            return Self(at);
        }
        Self(turn_monotonic_ns())
    }

    pub fn includes(&self, deadline: u64) -> bool {
        deadline <= self.0
    }
}

#[cfg(feature = "unit-check")]
thread_local! {
    static TIMER_SAMPLE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(feature = "unit-check")]
pub fn with_sample(at: u64, run: impl FnOnce()) {
    let previous = TIMER_SAMPLE.replace(Some(at));
    run();
    TIMER_SAMPLE.set(previous);
}

/// Physical time for waiting on a host wake or releasing idle resources.
pub struct HostDeadline;

impl HostDeadline {
    pub fn expired(at: u64) -> bool {
        turn_monotonic_ns() >= at
    }

    #[inline(always)]
    pub fn expired_at(at: u64, now: u64) -> bool {
        now >= at
    }

    pub fn poll_timeout(deadline: Option<u64>) -> Option<u64> {
        deadline.map(|at| at.saturating_sub(turn_monotonic_ns()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn turn_clock_cache_is_monotonic_bounded_and_disabled_outside_turns() {
        // Outside an active turn, turn_monotonic_ns must always read fresh time.
        let t0 = turn_monotonic_ns();
        std::thread::sleep(Duration::from_millis(2));
        let t1 = turn_monotonic_ns();
        assert!(
            t1 > t0,
            "outside-turn reads must not stay stale: {t0} -> {t1}"
        );

        // Inside an active turn, cached reads reuse the seeded timestamp up to the
        // budget and then automatically refresh monotonically.
        crate::worker_tls::with_turn_clock_for_test(Some(t1), || {
            let mut prev = t1;
            let mut hits = 0usize;
            for _ in 0..8 {
                let sample = turn_monotonic_ns();
                assert_eq!(sample, t1, "seeded turn clock must be reused within budget");
                hits += 1;
            }
            assert_eq!(hits, 8);
            std::thread::sleep(Duration::from_millis(2));
            // Budget exhausted: next read refreshes from real CLOCK_MONOTONIC.
            let refreshed = turn_monotonic_ns();
            assert!(
                refreshed > prev,
                "budget exhaustion must refresh monotonic clock: {prev} -> {refreshed}"
            );
            prev = refreshed;
            // Exact monotonic_ns() refreshes the cache for subsequent turn reads.
            std::thread::sleep(Duration::from_millis(2));
            let exact = monotonic_ns();
            assert!(exact > prev);
            assert_eq!(turn_monotonic_ns(), exact);
        });

        // After leaving the turn, cache is disabled again.
        let after = turn_monotonic_ns();
        std::thread::sleep(Duration::from_millis(2));
        assert!(turn_monotonic_ns() > after);
    }
}
