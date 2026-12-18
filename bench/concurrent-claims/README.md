# Concurrent First-Claim Benchmark

Reusable synthetic benchmark comparing Hirsel (public primitives only) against:

- `rust-atomic`: direct shared-memory lock-free atomic two-generation open-addressed table (64-byte aligned slots, epoch-guarded global rotation, real variable-length 24–48 byte full key equality).
- `rust-owner`: matched sole-owner message-passing control over Rust threads, bounded `sync_channel`, and two-generation `HashSet<Vec<u8>>`.

## Contract

- Exact global two-generation `(current, previous)` window with capacity `--max-keys` per generation and real variable-length 24–48 byte full key equality.
- Claims matching either `current` or `previous` return `Repeat` without mutating state. Absent keys past `--refuse-at` (when non-zero, or in `pressure` mode) return `Refused` before rollover without mutating state; otherwise an absent key when `len(current) == max_keys` atomically rotates `previous = current; current = empty` and admits the key as `FirstWin`.
- Shard-local quotas that change key expiry are disallowed and caught by `mode=skew`, which routes all keys to the same shard across two global rotations (plus re-admission on a third rotation and refusal-before-rollover).
- One outstanding end-to-end operation per caller including queue and reply handoff (no batching, no input recognition, no hidden spinning).
- Warmup epoch runs before a barrier and explicit `Reset` into the timed epoch.
- Every caller records `first_start_ns` and `finish_ns`; every run checks `max(start) < min(end)` and reports achieved overlap.
- First-win and repeat latency distributions are reported separately (exact global p50, p95, p99, p99.9, max) alongside throughput, CPU time per op and per win, instructions, cycles, RSS, refusals, rotations, errors, and independent Python oracle verification (`total_ops`, `first_wins`, `repeats`, `win_xor`, `win_sum`, per-wave `skew` and `reset` checks).

## Regimes & Wait Policies

- **Regime A (`shared`)**: all callers and owner share shielded CPUs `16–19` (4 physical cores). Oversubscription is labeled whenever `callers + owners > 4`.
- **Regime B (`dedicated`)**: 1 dedicated owner core (`Cores=1` via `task.spawn_unit_on` + `build.workers=3` in Hirsel; owner pinned to CPU 16 and callers to CPUs 17–19 in Rust) — all 4 cores accounted.
- **Wait policies (`policies`)**: explicit orthogonal `--owner-policy` (owner scanning) and `--caller-policy` (caller polling) across `parked` (default, true zero-spin), `fixed-poll`, and `adaptive-poll`.

## Usage

```bash
python3 bench/concurrent-claims/run.py build --out /tmp/claims-bins --hirsel /path/to/kit/hirsel
python3 bench/concurrent-claims/run.py verify --bins /tmp/claims-bins --seed 101
python3 bench/concurrent-claims/run.py measure --bins /tmp/claims-bins --out /tmp/claims-shared --regime shared --seed 42 --repeats 3
python3 bench/concurrent-claims/run.py measure --bins /tmp/claims-bins --out /tmp/claims-ded --regime dedicated --seed 42 --repeats 3
```
