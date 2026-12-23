# Native runtime calibration

The nightly run measures these Linux rows in a box window
(`deploy/box-lease/`). The registered `hirsel-perf kit` recipe `runtime`
builds the four images: `runtime`, `runtime-burst`, `runtime-lazy` and
`runtime-width`.
The package and the compiler's core and std come from the `--source`
checkout. Keep the
same release compiler, runtime, root limit and grants within each pair.
Except for the burst pair, use two reserved CPUs A and B on distinct physical cores, with 4 KiB
pages. Record the CPU IDs and whether the host was shared.

`hirsel-perf run runtime --rows ROW` measures one row the same way, on
any enabled box. The procedures below are what the box runs, for a host
without a lease. `hirsel-perf run runtime --rows ROW --evidence DIR`
records a results directory laid out as they describe.

Use fresh processes, `LC_ALL=C`, and the same external counts on every
arm. For example, with the images in `$kit` and an empty results
directory as cwd, a single handoff run on CPU 10 is

```console
events=duration_time,user_time,system_time,minor-faults,major-faults,instructions:u,cycles:u
row=runtime/handoff/single
mkdir -p "$row"
taskset -c 10 perf stat --no-big-num -x ';' -e "$events" -o "$row/counts" -- "$kit/runtime" "$row" > "$row/report"
```

Only collect successful exits. Leave profiling, tracing and logical
charge instrumentation off. Keep the whole-process CPU, faults,
instructions and cycles separate from the per-operation latency.

| Row suffix under `runtime/` | Measurement |
| --- | --- |
| `burst/uniform`, `burst/skewed` | Release four queues with 8/8/8/8 or 16/16/0/0 jobs. See the four-worker procedure below. |
| `handoff/single`, `handoff/contended` | One or two producers share a one-slot channel on A. Time send attempt through receipt of each of 4096 sequence-checked items. |
| `timer/idle`, `timer/loaded` | Lateness of 256 one-millisecond deadlines on A, idle or with a sibling computing checked sums of squares until the deadline. |
| `alloc/region`, `alloc/refill` | 256 region lifetimes with 17/17/16/4000-byte copies, or batches of 96 live buffers per 224/256/512-byte class on A. |
| `alloc/local`, `alloc/foreign` | 256 pairs of 24 buffers per class on A. A sibling task takes and drops the first batch in the foreign arm. The owner allocates the second. Includes task and join cost. |
| `wake/same`, `wake/cross` | Dedicated worker completion stamp through the parent's successful join, including reclamation. |
| `startup/lazy`, `startup/width`, `startup/pages` | Whole-process duration through exit after a checked page fill and readback, including launch and teardown. |

For wake and startup, collect 101 launches per row, alternating arm
order. Use `0.counts` and `0.report` through `100.counts` and
`100.report` under the row directory. Run startup on A,B. Use
`runtime-lazy small`, `runtime-width small`, and `runtime-lazy large`,
respectively. Both images have the same entry without pool reach. Only
width sets two workers. Compare the 256-page arm with the one-page lazy
control for first-touch faults. Counts include the image's own faults.

For wake, start `runtime` with the full row ID on A with piped stdin and
stdout. Consume the `READY` line. The one pool worker waits for the
dedicated worker, which reads stdin. Identify that worker by its write of
`READY`: it is the one thread with `wchar: 6` in
`/proc/PID/task/TID/io`. Set just that thread with
`taskset -pc A TID` or `taskset -pc B TID`, saving stdout as `N.pin`.
Write the byte `1` to stdin and save the rest of stdout as `N.report`.
The worker sleeps one millisecond before computing its result. The
process wall interval includes the placement barrier.

Build the reader from the repository root and run it inside the results
directory. It checks every completion report and full counter coverage.
Latency uses nearest ranks. Process controls use medians over launches.

```console
hirsel build tools/perf/suites/runtime --release --entry local/perf_runtime@1/report/report --grant Stdout --dir . --set build.root_limit=67108864 -o target/runtime-report
```

## Four-worker burst comparison

Use `runtime-burst` on four distinct physical cores. Alternate arm order
in fresh result directories. Each of 256 rounds occupies the four pool
workers with publishers that do not park, then queues 32 identical-cost
jobs before a common release. The root participates as one publisher, after
an untimed first unit has started the pool and moved the root onto it. Each
barrier checks cancellation and has a two-second deadline. A publisher
that spins through eight turns of 65,536 steps loses its worker, and the
run then fails with `job preceded release`. The runtime puts
new units on the spawning worker's queue. In
`runtime/hirsel-direct-shells/kernel/base/units.hirsel`, `donor` picks the
first ready bit with `first_set` and an idle worker calls `next_unit`
once. The skewed arm leaves two workers to steal from two busy queues.
Queue numbers denote the publishers, independent of OS thread order.

The payload checks all 8,192 results. Latencies run from release to each
job's own completion stamp, excluding join order. Timer p99 measures
lateness of a 100 µs deadline from release. Queue skew p99 measures the
spread of the last completion stamps across nonempty source queues per
round (four vs two). Process totals include setup and barrier work.

Measure idle CPU in a separate launch after one warm-up burst. Read Linux
`schedstat` CPU deltas for the initial thread, the four pool threads and the
poller that reading the gate starts, around a 100 ms sleep. This includes
the handshake and timer wake. For each arm
in Bash, with `events` as above and `kit` absolute, run

```bash
set -euo pipefail
export LC_ALL=C
cpus=8-11
row=runtime/burst/uniform  # repeat with runtime/burst/skewed
mkdir -p "$row"
taskset -c "$cpus" perf stat --no-big-num -x ';' -e "$events" -o "$row/counts" -- "$kit/runtime-burst" "$row" >"$row/report"
(
    coproc REST { exec taskset -c "$cpus" "$kit/runtime-burst" "$row" idle; }
    pid=$REST_PID
    read -r tag name <&"${REST[0]}"
    test "$tag $name" = "READY $row"
    files=(/proc/"$pid"/task/*/schedstat)
    test "${#files[@]}" = 6
    before=()
    for f in "${files[@]}"; do read -r n _ <"$f"; before+=("$n"); done
    printf 1 >&"${REST[1]}"
    read -r line <&"${REST[0]}"
    for i in "${!files[@]}"; do
        read -r n _ <"${files[i]}"
        line+=" $((n - before[i]))"
    done
    printf 1 >&"${REST[1]}"
    wait "$pid"
    printf '%s\n' "$line" >"$row/idle"
)
```

For just this pair, build the reader above with entry
`local/perf_runtime@1/report/bursts`. The reader rejects missing threads,
mismatched arms and idle intervals outside 100–110 ms.

Keep [profiler runs](../../../prof/README.md) separate. Samples can locate CPU costs.
Exact scheduler events require an independent observer build. Count a
steal attempt on entry to a peer's `next_unit`, an empty steal on a null
return and an overlap if another thief is already inside the same donor
probe. Track empty overlapping attempts separately. Count a useful wake
when a signaled worker takes work before parking again. Check leaf
completions separately from publishers and the root. The observer changes
contention and its timings must stay out of the calibration receipts.
