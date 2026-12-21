# Direct runtime calibration

These Linux rows are opt-in (`ReceiptOnly`). Use the three registered
`hirsel-perf kit` recipes `runtime`, `runtime-lazy` and `runtime-width`.
Pass the checkout containing this package as `--benchmarks` and the
checkout matching the compiler's core and std as `--source`. Keep the
same release compiler, runtime, root limit and grants within each pair.
Use two reserved CPUs A and B on distinct physical cores, with 4 KiB
pages. Record the CPU IDs and whether the host was shared.

Use fresh processes, `LC_ALL=C`, and the same external counts on every
arm. For example, with the three images in `$kit` and an empty results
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
dedicated worker, which is blocked reading stdin. Check the process has
three threads and identify the reader by `anon_pipe_read` in
`/proc/PID/task/TID/wchan`. Set just that thread with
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
