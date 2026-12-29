# Playout

[API overview](../API.md) · [Signatures and contracts](../playout.hirsel)

`std.playout` provides a pure, separately usable adaptive playout delay
estimator (`Playout`) and bounded per-peer timeline sampler (`Track[S]` and
`Buffer[S]`) shared by realtime clients (`runner.room_client` and
`hirsel.ai/sdk_client`) and directly usable by games or custom realtime
applications.

## Defaults and bounds

- `DEFAULT_HISTORY` is `64` retained states and transit observations.
- `DEFAULT_MAX_DELAY_US` is `250_000` µs (also the extrapolation staleness
  horizon).
- `DEFAULT_BOUNDS` is `Bounds(max_delay_us: 250000, history: 64)`.
- `valid_config(rate, min_delay_us, bounds)` requires `rate` in `1..=1_000_000`,
  `bounds.history > 0`, `bounds.max_delay_us <= i64::MAX`, and
  `min_delay_us <= bounds.max_delay_us`.

## Delay estimator

`new(rate, history, min_us, max_us)` tracks a bounded ring of packet transits
(`arrival_us - ts * 1_000_000 / rate`). `offset_us` returns the minimum kept
transit. `target_us` returns the nearest-rank 95th-percentile 1 ms delay bucket
above `offset_us`, clamped to `[min_us, max_us]`. Histories up to 64 transits
compute `target_us` with zero allocation (`bound bytes 0`).

## Timelines, buffers, and custom interpolation

- `track` / `track_with_bounds` / `try_track_with_bounds` build a single
  timeline; `record` inserts states ordered by `u32` tick, resets on tick
  regression below the oldest retained tick, trims to `bounds.history`, and
  updates the target delay (jitter plus lower-median publication interval,
  clamped to `[min_delay_us, bounds.max_delay_us]`) on each new highest tick.
- `sample` advances the per-track monotonic clock with 10% slew correction
  toward `now_us - origin_us` and returns `Option[Sample[S]]` (`before`,
  `after`, `fraction`, `past_us`, `stale`).
- `sample_with` borrows `before` and `after` without cloning and invokes a
  caller-supplied `scoped fn(S, S, f64, u64, bool) -> R`, letting games choose
  their own interpolation or extrapolation (linear, spline, slerp, snap, or
  dead reckoning) over any state type `S`.
- `buffer`, `buffer_with_bounds`, `try_buffer_with_bounds`, `buffer_record`,
  `buffer_sample`, `buffer_sample_with`, `buffer_drop`, `buffer_clear`, and
  `buffer_retain` manage independent per-peer timelines keyed by `u32`.
