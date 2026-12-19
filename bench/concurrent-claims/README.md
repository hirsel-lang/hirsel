# Concurrent first claims

Each logical caller makes one claim at a time in a closed loop. Hirsel uses a sole owner
and public task and connection primitives. `rust-owner` uses a sole owner, bounded
`sync_channel`s and two `HashSet<Vec<u8>>` generations. Both send one request and
receive one reply even for repeats. Neither batches claims or answers locally.

`rust-atomic` is a separate **direct** control. It uses a shared open-addressed table
with epoch pins, atomic slot publication and serialized global rotation. It can spin
while slots are written or generations change. It has no owner, messages or reply
handoff. Its latency measures a direct call.

## Contract

- Compare all bytes and the length of each 24–48 byte key. A match in either the current
  or previous generation returns `Repeat` without mutation. Check admission pressure
  next. Once `--refuse-at` keys have won, refuse absent keys without mutation. Zero
  disables this limit except in pressure mode, where zero selects `--max-keys`.
- On the next admissible miss after the current generation reaches `--max-keys`,
  replace the previous generation with the current one and start a fresh current
  generation. Only the inserted key wins. All keys share this window.
- Warm up with a separate salt, reset at a barrier and exclude warmup and control
  messages from the measured epoch. The owner counts claims received, successful
  replies and their dispositions independently. The driver reconciles them against
  every caller's completed work. Direct runs must report zero service traffic.
- Each arm computes both winner checksum hashes for every key before starting its
  latency timer. Record the request start and reply receipt (direct call and return for
  the atomic control). Classify wins and repeats separately. Percentiles use nearest
  ranks over all replies of each class, including the edges of the run.
- For multiple callers, synchronize progress after each 1,024 claims except the last
  block. Skew uses its seven wave boundaries instead. Throughput uses the span from
  first request to last reply, including intervening waits and checksum work. No
  release or final barrier timestamp contributes to either endpoint.
- The common interval runs from the latest first request through the earliest final
  reply. Count replies, including winning replies, by their receipt timestamps inside
  this closed interval. This measures caller-visible wins. It does not locate the
  owner's internal insertion instant or establish simultaneous execution on every CPU.
  To score, the interval must be positive and cover at least 80% of the span, at least
  80% of **each** caller's replies and at least 80% of all wins. Short checks and modes
  with front-loaded wins can fail this gate even with correct answers.
- `verify` checks correctness only. The Python oracle checks distinct keys, winner
  XOR and sum for non-rotating workloads, conservation and rotation counts for
  order-dependent rotations, and pressure before rollover. Collision cases vary one
  bit or the key length. Reset replays the original keys twice in a second epoch.
  Skew sends all keys to the same shard and checks counts and both checksums per wave
  across three global rotations, re-admission and a separate refusal case.
- `measure` requires a fresh output directory. It saves stdout, stderr, process
  counters and raw rows. A failed cell stops the run with a nonzero exit and no
  summary. Never drop or replace a failed repeat. `process_*` includes setup, table
  allocation, key generation, warmup, sorting and teardown. Dividing those CPU
  totals by wins or operations does not isolate timed service cost.

## Running

Use an installed kit with LLVM, its matching core and std products, and Rust 2021.
The driver stages the selected Hirsel source as a standalone package. Use a fresh
seed for independent scoring after freezing binaries. Both controls use the same
two original files from https://github.com/hirsel-lang/hirsel.git. From a full
clone, extract them offline to a new directory outside the checkout. The build
requires both SHA-256 pins and records them and the revision in its manifest.

```bash
control=$(mktemp -d)
rev=1163d25ed7fd1151459fc48aa21dac0392a6eb7f
for file in concurrent_claims.rs workload.rs; do
    git show "$rev:bench/concurrent-claims/rust/$file" > "$control/$file"
done
python3 bench/concurrent-claims/test_results.py
python3 bench/concurrent-claims/run.py build --out /tmp/claims-bins --hirsel /path/to/kit/hirsel --rust-src "$control/concurrent_claims.rs"
python3 bench/concurrent-claims/run.py verify --bins /tmp/claims-bins --seed 101
python3 bench/concurrent-claims/run.py measure --bins /tmp/claims-bins --out /tmp/claims-shared --regime shared --seed 42 --repeats 5
python3 bench/concurrent-claims/run.py measure --bins /tmp/claims-bins --out /tmp/claims-ded --regime dedicated --seed 42 --repeats 5
```

Measurement requires the configured Linux timing shield, four physical CPUs 16–19,
2 GiB and zero swap. Shared runs use all four CPUs. Dedicated runs give one CPU to
the owner and three to callers (`Cores=1` and `build.workers=3` in Hirsel, CPU 16
and CPUs 17–19 in Rust). The direct control always uses four shared CPUs. Mark
oversubscription when callers plus owners exceed four. Reverse arm order on even
repeats. Use `--regime compare` with two distinct labels for paired Hirsel runs.
`--owner-policy` and `--caller-policy` independently select `parked` (default),
`fixed-poll` or `adaptive-poll` for message waits.

## Hirsel waiting policies

Use the same Hirsel binary throughout each policy matrix. Labels give the owner
policy first and the caller policy second. The nine combinations include each
single-role change against parked/parked and both ways to pair fixed with adaptive
polling. Compare within a repeat and CPU layout, keeping the other role fixed.

```bash
python3 bench/concurrent-claims/run.py measure --bins /tmp/claims-bins --out /tmp/claims-waits --regime policies --seed 42 --repeats 5
python3 bench/concurrent-claims/run.py measure --bins /tmp/claims-bins --out /tmp/claims-waits-ded --regime policies --dedicated --seed 42 --repeats 5
```

Parked goes straight to `conn.receive`. Fixed tries up to 64 nonblocking receives
before falling back to it. Adaptive starts each timed epoch at 16 probes per
receiver, doubles on a hit up to 256 and halves on exhaustion down to one. The
floor lets a later hit grow the budget again. These rules describe the Hirsel
matrix. Keep Rust controls separate, including their original waiting policies.

Each `try_receive` is one scan. Owner scans are on the sole request inbox. Caller
scans are on individual reply inboxes. Each role reports scans, hits, empty
misses and calls to `receive`. The latter can complete immediately and do not
count actual scheduler sleeps. Scans must equal hits plus misses. Hits plus
receives must account for every timed request at the owner and every reply at
each caller, including repeats and refusals. Setup, control messages and replay
do not contribute. Raw rows preserve per-caller counts. Summary counters are
separate medians across repeats.

On Linux the driver reads the Hirsel process CPU clock across all its threads.
After key preparation, warmup and reset, the coordinator sends READY and waits
for a byte on stdin. The driver checks the kernel-supplied sender PID and
executable, reads the clock and releases the coordinator. All callers wait again
after their final replies. The coordinator sends DONE and waits for a second
byte while the driver samples the same clock. A missing, reversed or inconsistent
gate rejects the cell. The driver saves both readings in `service.json`.

`service_cpu_us_per_win` divides that CPU delta by 1,000 and by all first wins.
It includes runtime work, caller checksums, polling, release and completion
barriers, intermediate synchronization and gate overhead. Skew also includes
wave construction, cloning and reporting. Replay, joining, sorting and final
reporting occur after DONE. The gate wall interval encloses the request span.
Throughput, overlap and reply latency still use the original caller timestamps.
Process counters remain separate and cover the entire run. Only Hirsel rows
provide gated CPU and wait counters.

## Claim mixes on four shared CPUs

Run `measure` once for each of `--mode all-new`, `--mode mixed` and
`--mode shared-keys` with the same binary and these arguments (use a fresh
output directory for each mode).

    --regime shared --only-arms hirsel --callers 32 --ops 8192 --warmup 500 --seed 42 --max-keys 262144 --repeats 5

The frozen controls lack the two new modes. Both use the same key domain.
All-new assigns a distinct lane to each caller and expects 262144 wins.
Shared-keys assigns every caller lane zero and advances the key every
iteration. It expects 8192 wins and 253952 repeats, with wins throughout
the run. Neither rotates. A zero repeat percentile in all-new means there
were no such samples. Use total operations per second for throughput.
Both new modes also run under `verify` for every Hirsel policy and layout.
