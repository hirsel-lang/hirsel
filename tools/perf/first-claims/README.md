# Concurrent first claims

`benchmark.claims.owner` compares three waits on the single owner inbox. The callers always park. Each sends one claim, waits for its reply and only then issues another. Parked owners call `receive` immediately. Fixed polling tries up to 64 times. Adaptive polling starts at 16 probes, doubles on a hit and halves on exhaustion, bounded to 1–256. All three use the same release executable. A direct atomic call has no owner or reply handoff and is a separate control outside this comparison.

## Test the verifier

Run this law from this directory in a clean checkout. It needs no grants, policy file or executable fixture.

```bash
"$HIRSEL" test . --all --exact local/first_claims@1/main/owner_generations_and_dispositions
```

The [law](laws.hirsel) replays stdout and stderr captured from the release consumer with parked waits, one caller, width 1, seed 98 and refusal limits 0 and 2. It sets the enclosing gate duration to the recorded request span and checks that one nanosecond less fails. It checks re-admission and refusal, then corrupts traffic, dispositions, checksums, rotations, wave records and wait accounting to check rejection.

## Validate and measure the release consumer on Linux

Set `BENCH` to a local checkout of hirsel-benchmarks and `HIRSEL` to the compiler. Start in this directory. Use a fresh run directory and four physical CPUs. The commands below use the benchmark's shared layout.

The original consumer at `57a82b1869940dc169b831fba3b0cb85497ac95d` unwraps three unit launches. After Hirsel change `44a8657b753`, only `try_spawn_unit` and `try_spawn_unit_on` return the expected result. The build copy below uses those spellings. Keep the original input and the launch diff alongside the report. The owner, caller, key generation, barriers and timers are unchanged.

```bash
set -eu
DRIVER=$PWD
RUN=$(mktemp -d)
cd "$RUN"
mkdir input adapted driver
cp "$BENCH"/bench/concurrent-claims/hirsel/{main.hirsel,hirsel.hdata,hirsel.lock} input/
cp "$DRIVER"/*.hirsel "$DRIVER"/hirsel.{hdata,lock} driver/
cp input/hirsel.{hdata,lock} adapted/
sed 's/task\.spawn_unit/task.try_spawn_unit/g' input/main.hirsel > adapted/main.hirsel
diff -u input/main.hirsel adapted/main.hirsel > launch.diff || test $? = 1
"$HIRSEL" build adapted --release --set build.workers=4 --set build.root_limit=1610612736 \
  --grant Stdin --grant Stdout --grant Stderr --grant Tasks --grant Clock --grant Cores=0 --grant Args -o claims
chmod 555 claims
printf 'exec_v1.Policy(profiles: [("claims", Profile(image: "%s/claims", argv0: "claims", args: [[Rest]], env: [], dirs: [("work", "%s")]))])\n' "$PWD" "$PWD" > claims.hdata
cp claims.hdata driver/
(cd driver && "$HIRSEL" build . --release --dir . --grant ReadOnlyDir=/proc/self \
  --grant Args --grant Tasks --grant Clock --grant Stdout --grant 'Exec=claims.hdata claims' -o ../first-claims)
./first-claims '--hirsel-exec=claims.hdata claims' --verify
taskset -c 16-19 ./first-claims '--hirsel-exec=claims.hdata claims' > report.json
```

`--verify` drives 18 real consumer cases across all three owner policies, paired caller counts and generation widths of (1, 1), (3, 7) and (5, 16), with and without admission pressure. It exits after validation and leaves the measurement directory fresh. The seven synchronized skew waves request sets A, A, B, AB, C, BC and A. In the open case the last A wins again after eviction. Capping admission at two full sets refuses C, preserves A and B, and makes the last A a repeat. The driver checks the two winner checksums and dispositions per wave, owner traffic, caller totals, waits and rotation counts. The non-rotating mixed oracle deduplicates logical key coordinates independently of the consumer's byte maps.

## Reading the results

The first three inputs hold 32 callers, 8,192 operations each, warmup of 500, seed 42 and capacity 262,144 fixed. All-new, mixed and shared-keys vary key reuse. A fourth input replays all-new at capacity 16,384. A fifth runs the skew waves with three callers and width 256. Oversubscription means callers plus one owner exceed four shared CPUs.

Each input runs five rounds, reversing policy order on even rounds. Read `comparisons[].rows` in execution order. Each `raw` prefix identifies the exact arguments, stdout and per-caller stderr. Each child has a 60-second deadline and a 64 KiB cap per stream. A failed cell stops the run without a summary. Keep its artifacts and use a new directory for another run.

- Issued claims reconcile to service requests and replies. Claimed counts first wins, including re-admissions. Retired counts evicted keys, derived from full rotations. The first rotation retains the old current generation as previous. Each later rotation evicts one full previous generation.
- Throughput divides all operations by the first-request to last-reply span. That span includes checksum work between claims and synchronization. Latencies are nearest-rank caller round trips from send through reply receipt, with checksums computed before the timer. Queue delay cannot be isolated. Zero repeat latency denotes an empty class.
- Medians include every round. The paired throughput ratio is the median of parked span divided by policy span within each round. Above 1 means higher throughput than parked. The positive common interval must cover 80% of the span, 80% of each caller's replies and 80% of wins for `overlap_pass`. This measures reply overlap and cannot establish simultaneous CPU execution.
- These are diagnostic results. The driver checks READY and DONE around the timed epoch and records gate wall time. It does not configure a timing shield, enforce memory or swap isolation, authenticate a clock sample or report service CPU. Do not score these rows as shielded measurements.
