# Hirsel Async Stress Suite & Portable Benchmarks

Original pure-Hirsel executable async stress suite combining:
1. **Deterministic correctness laws** in [`core/core/tests/async_stress.hirsel`](../../../../../../core/core/tests/async_stress.hirsel) (`async_stress_laws` in `core/core/tests/hirsel.hdata`).
2. **Scalable portable runtime benchmarks** in [`main.hirsel`](main.hirsel), registered in [`../workload.json`](../workload.json) and tracked in [`tools/perf/suites/portable.hirsel`](../../../../suites/portable.hirsel).

Every workload verifies exact accounting (per-producer sequence monotonicity, conservation of delivered + dropped linear resources, zero leaked task byte budget, exact checksums) and fails with a non-zero exit status on any invariant mismatch.

## Pinned Primary Public Sources & Adaptations

All code in this suite is original Hirsel adapted to Hirsel's structured concurrency, linear `resource type` ownership, bounded `channel` / `conn` transfers, explicit byte budgets (`bytes N` / `bound bytes N`), `TaskSet` slot handles, and virtual clocks (`provide.clock` / `clock.idle` / `clock.advance_to`). No source code was copied.

| Precedent | Pinned Revision & Primary URL | Adapted In |
|---|---|---|
| **Tokio** `benches/rt_multi_threaded.rs` (`chained_spawn`, `ping_pong`, `spawn_many_remote_busy1`, `yield_many`) | `tokio-1.53.2` (`ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599`) — https://github.com/tokio-rs/tokio/blob/ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599/benches/rt_multi_threaded.rs | `chained local\|unit` benchmark (`async-chained*`), independent multi-unit scheduling laws (`independent_virtual_clocks_and_schedulers_do_not_bleed`, `async_stress_heavy_multicore`) |
| **Tokio** `benches/sync_mpsc.rs` (`contention_bounded_full`) | `tokio-1.53.2` (`ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599`) — https://github.com/tokio-rs/tokio/blob/ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599/benches/sync_mpsc.rs | `fanin clean\|cancel` benchmark (`async-fanin*`), `fan_in_backpressure_cancel_blocked_senders_and_receivers` |
| **Tokio** `tokio/tests/task_join_set.rs` (`alternating`, `abort_tasks`, `abort_all`, `try_join_next_with_id`, `join_set_coop`) | `tokio-1.53.2` (`ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599`) — https://github.com/tokio-rs/tokio/blob/ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599/tokio/tests/task_join_set.rs | `slot-churn` benchmark (`async-slot-churn*`), `task_set_sliding_window_slot_reuse_and_aba_removal`, `first_winner_cancels_all_blocked_losers_with_exact_cleanup` |
| **Tokio** `tokio/tests/time_pause.rs` (`paused_time_is_deterministic`, `advance_multi_with_timer`) | `tokio-1.53.2` (`ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599`) — https://github.com/tokio-rs/tokio/blob/ff0c4068a4ba5f3af0fe3c5657ba42879b6ea599/tokio/tests/time_pause.rs | `timer-ties` benchmark (`async-timer-ties*`), `independent_virtual_clocks_and_schedulers_do_not_bleed`, `timer_ties_exact_wake_and_mid_tie_cancellation` |
| **Go** `src/runtime/chan_test.go` (`TestChan`, `TestSelectStress`) | `go1.27.5` (`f5502b774a978526436e7e00b1ddcdd37467d183`) — https://github.com/golang/go/blob/f5502b774a978526436e7e00b1ddcdd37467d183/src/runtime/chan_test.go | Linear-token MPSC conservation in `fan_in_backpressure_cancel_blocked_senders_and_receivers`, `exact_once_fan_in_tree_and_ring_conservation`, `fanin cancel` |
| **Go** `src/context/context_test.go` (`XTestParentFinishesChild`, `XTestChildFinishesFirst`) | `go1.27.5` (`f5502b774a978526436e7e00b1ddcdd37467d183`) — https://github.com/golang/go/blob/f5502b774a978526436e7e00b1ddcdd37467d183/src/context/context_test.go | Three-level parent-exit cancellation cascade (`parent_exit_cascades_cleanly_across_three_level_tree`) with shielded branch teardown |
| **Go** `src/time/tick_test.go` (`TestLongAdjustTimers`) | `go1.27.5` (`f5502b774a978526436e7e00b1ddcdd37467d183`) — https://github.com/golang/go/blob/f5502b774a978526436e7e00b1ddcdd37467d183/src/time/tick_test.go | Tied deadline buckets + mid-tie cancellation (`timer_ties_exact_wake_and_mid_tie_cancellation`, `async-timer-ties*`) |
| **CAF** `src/caf/actor_creation.cpp` | `bf9621e4e6da368a65019eaeeb1634cc61bd9af9` — https://github.com/actor-framework/benchmarks/blob/bf9621e4e6da368a65019eaeeb1634cc61bd9af9/src/caf/actor_creation.cpp | Binary fork-join task tree (`fork-join` / `async-fork-join*`, `exact_once_fan_in_tree_and_ring_conservation`) |
| **CAF** `src/caf/mailbox_performance.cpp` | `bf9621e4e6da368a65019eaeeb1634cc61bd9af9` — https://github.com/actor-framework/benchmarks/blob/bf9621e4e6da368a65019eaeeb1634cc61bd9af9/src/caf/mailbox_performance.cpp | High-contention bounded fan-in (`fanin clean` / `async-fanin*`) |
| **CAF** `src/caf/mixed_case.cpp` | `bf9621e4e6da368a65019eaeeb1634cc61bd9af9` — https://github.com/actor-framework/benchmarks/blob/bf9621e4e6da368a65019eaeeb1634cc61bd9af9/src/caf/mixed_case.cpp | Multi-ring `conn` token relays + concurrent CPU units (`mixed-ring` / `async-mixed-ring-time`, `exact_once_fan_in_tree_and_ring_conservation`) |

## Focused Correctness Runs & Replay

Normal smoke run (8 deterministic correctness laws; skips opt-in `stress` group):

```sh
hirsel test core/core/tests --all --filter async_stress_laws/ --grant Tasks
```

Opt-in heavy correctness campaigns (`group: Some("stress")`, virtual-time stress + 3-core multicore campaign):

```sh
hirsel test core/core/tests --all --group stress --filter async_stress_laws/ --grant Tasks --grant Cores=3
```

Adversarial deterministic simulation (catches schedule-dependent races and starvation):

```sh
hirsel test core/core/tests --all --filter async_stress_laws/ --grant Tasks \
  --sim --seeds 5 --sim-strategy adversarial --sim-fail-on-starvation
```

Heavy virtual-clock adversarial simulation:

```sh
hirsel test core/core/tests --all --group stress --filter async_stress_laws/async_stress_heavy_virtual --grant Tasks \
  --sim --seeds 3 --sim-strategy adversarial --sim-fail-on-starvation
```

Replay a specific simulation seed or failure token verbatim:

```sh
# Replay by exact seed and strategy:
hirsel test core/core/tests --all --filter async_stress_laws/<test_name> --grant Tasks \
  --sim --seed <SEED> --sim-strategy adversarial --sim-fail-on-starvation

# Replay a printed failure token directly:
hirsel test core/core/tests --all --filter async_stress_laws/<test_name> --grant Tasks \
  --sim-replay <TOKEN>
```

## Portable Benchmark Rows & Direct CLI Usage

Build the standalone release binary from `tools/perf`:

```sh
cd tools/perf
hirsel build portable/workloads/runtime/async_stress --release --frozen \
  --grant Tasks --grant Clock --grant Stdout -o /tmp/async_stress
```

Run deterministic smoke vs opt-in heavy campaign or scaled single-kernel workloads:

```sh
# Fast deterministic smoke check across all 8 kernels (~5 ms):
/tmp/async_stress smoke

# Opt-in heavy campaign across all 8 kernels (~100 ms, emits per-kernel ns + combined checksum):
/tmp/async_stress heavy

# Scalable individual kernels:
/tmp/async_stress chained local 256 32
/tmp/async_stress chained unit 64 32
/tmp/async_stress fanin clean 16 1024 8 16
/tmp/async_stress fanin cancel 16 512 4 16
/tmp/async_stress slot-churn 64 4096 7 8
/tmp/async_stress timer-ties 512 8 3 8
/tmp/async_stress fork-join 10 8
/tmp/async_stress mixed-ring 4 16 128 32768 4
```

Run through a portable benchmark bundle (persistent metrics tracked in `tools/perf/suites/portable.hirsel`):

```sh
# Smoke check row only:
bash hirsel-perf/run --rows runtime/async-stress-smoke

# Counted + timed async stress rows:
bash hirsel-perf/run \
  --rows runtime/async-chained --rows runtime/async-chained-time \
  --rows runtime/async-fanin --rows runtime/async-fanin-time \
  --rows runtime/async-slot-churn --rows runtime/async-slot-churn-time \
  --rows runtime/async-timer-ties --rows runtime/async-timer-ties-time \
  --rows runtime/async-fork-join --rows runtime/async-fork-join-time \
  --rows runtime/async-mixed-ring-time

# Opt-in heavy combined row:
bash hirsel-perf/run --rows runtime/async-stress-heavy
```

Each invocation prints one machine-readable JSON object on stdout containing mode parameters, exact work counts (`/ops`, `/delivered`, `/cancelled`, `/woken`, `/reinsertions`, `/nodes_per_round`), exact deterministic `/checksum`, and `/total_ns`.
