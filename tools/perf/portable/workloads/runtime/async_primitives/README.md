# Hirsel Async Primitives Attribution Benchmarks

Composable pure-Hirsel lower-level async controls integrated into the existing `runtime` portable benchmark workload ([`../workload.json`](../workload.json)) and metric persistence catalog ([`tools/perf/suites/portable.hirsel`](../../../../suites/portable.hirsel)).

These rows complement [`../async_stress`](../async_stress/README.md) without altering `async_stress`'s CLI or matched Tokio contract. Each control separates `setup_ns`, `work_ns`, and `settle_ns`, reports exact operation counts and deterministic 64-bit checksums, enforces zero leaked byte budget (`budget_leaked_bytes == 0`) and boundedness (`bounded_ok == true`), and fails closed (`exit 2`, empty stdout) on invalid counts or arguments.

## Methodological Rule

Per-phase wall timings (`setup_ns`, `work_ns`, `settle_ns`) and side-by-side controls isolate candidate mechanisms, **never** proving causality by naive timing subtraction. Causal attribution requires pairing these controls with hardware counters (`instructions:u`, `cycles:u`), peak RSS, and symbol-level `hirsel prof` profiles.

## Control Families

| Row pair | Mode & variants | Isolates |
|---|---|---|
| `async-prim-smoke` | `smoke` | Fast deterministic check across all 16 primitive controls (`budget_leaked_bytes == 0`, `bounded_ok == true`, cross-variant checksum parity) |
| `async-prim-refusal` | `exit 2` invalid counts | Proves fail-closed CLI validation (`zero-count`, `indivisible-wave`, `cancel-under-cap`) through the portable runner |
| `async-prim-task` / `-time` | `task-lifecycle` (`create`, `park-wake`, `join-ready`, `spawn-join`) | Synchronous `task.spawn` creation vs zero-spawn channel `park+wake` ping-pong vs `task.join` on already-completed children vs sequential `spawn+join` |
| `async-prim-waves` / `-time` | `live-waves` (`live-1`, `live-16`, `live-64`, `live-256`, `live-1024`) | Fixed `4,096 × 4 = 16,384` local tasks varying simultaneous live high-water, separating cold `first_wave_ns` from warm `later_waves_ns`, plus `spawn_phase_ns` vs `join_phase_ns` and `peak_rss` |
| `async-prim-channel` / `-time` | `channel-handoff` (`plain`, `token-clone`, `clone-drop`, `cancel-drain`) | Bounded cap-4 MPSC plain `u64` handoff vs per-message `AccountedToken` (`Sender` clone + drop) without cancellation vs tight single-task `Sender` clone/drop vs mid-flight blocked-producer cancel+drain |
| `async-prim-timer` / `-time` | `timer-lifecycle` (`register`, `wake-tied`, `cancel-armed`) | Virtual-clock waiter spawn + timer arming vs tied-bucket clock advance + wakeup + join on already-armed timers vs cancelling already-armed timers with drop witnesses |
| `async-prim-handoff` / `-time` | `payload-handoff` (`local-channel`, `unit-conn-copy`, `unit-conn-shared`) at `64 B` | Same-payload 64-byte ping-pong across local `channel` vs cross-unit `conn` copy vs cross-unit zero-copy `Shared[Bytes]` |
| `async-prim-handoff-4k` / `-time` | `payload-handoff` (`local-channel`, `unit-conn-copy`, `unit-conn-shared`) at `4096 B` | Same-payload 4 KiB ping-pong separating cross-unit transport overhead from payload copy + budget charging |

## Direct Usage & Tests

```sh
# Unit + fail-closed validation laws:
cd tools/perf
hirsel test portable/workloads/runtime/async_primitives --all --grant Tasks --grant Clock

# Portable catalog & metric persistence tests:
hirsel test suites --all --filter portable_laws/

# Run through the portable bundle runner:
bash hirsel-perf/run \
  --rows runtime/async-prim-smoke \
  --rows runtime/async-prim-refusal \
  --rows runtime/async-prim-task --rows runtime/async-prim-task-time \
  --rows runtime/async-prim-waves --rows runtime/async-prim-waves-time \
  --rows runtime/async-prim-channel --rows runtime/async-prim-channel-time \
  --rows runtime/async-prim-timer --rows runtime/async-prim-timer-time \
  --rows runtime/async-prim-handoff --rows runtime/async-prim-handoff-time \
  --rows runtime/async-prim-handoff-4k --rows runtime/async-prim-handoff-4k-time
```
