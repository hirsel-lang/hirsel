# YCSB delayed neighbors

Build from the repository root with the shared kit. The package declares
`Stdin` and `Stdout`. No directory grant is needed.

```bash
"$HIRSEL" build tools/perf/latency --locked --release -o hirsel-latency
```

Feed **one serial pass in issue order**. Supply the planned count or the
driver's matching pass row's `ops`, the stable workload and treatment, the
measured engine revision and a durable source reference. Keep round numbers,
paths and revisions out of the pass name. The command emits one discovery
lead when it observes followers, nothing when there are none, and fails on
invalid input. Keep separate rounds as separate observations of the same ID.

## Capture an open pass

In the Store benchmark's `ycsb_run.py`, use the bytes already read by
`lat_reports` for the successful Hirsel pass before cleanup. Preserve the
per-round copy as the lead's source. For example, with `lat_dir` pointing
at the driver's `lat-hirsel` directory and `out` at the receipt directory
for round one of a run at scale 100, run

```bash
source_file="$out/round-1-f-open.lat"
./hirsel-latency lat 1000 f-open "$revision" "$source_file" < "$lat_dir/f-open.lat"
```

After cleanup, redirect stdin from `"$source_file"` instead. Each record
is four unsigned little-endian 64-bit words in nanoseconds for due, start
and end, then the operation code (0 read, 1 update, 2 insert, 3 scan, 4 rmw).
The benchmark's rounded, independently sorted percentiles lose this pairing.

For the replay probe, set `evidence` to its evidence directory and run

```bash
./hirsel-latency csv 1000 f-open.reset "$revision" "$evidence/reset.csv" < "$evidence/reset.csv"
```

The CSV decoder checks the probe header, zero-based indices, numeric fields
and phase order. Both inputs require a nondecreasing schedule, start at or
after due and the preceding completion, and end at or after start.

## Read the measurements

* Each window starts at a service interval of at least 5 ms. A follower is
  due strictly before its predecessor completes. Equality ends the window.
  A nested pause counts as one follower and cannot open a second window
  over the same requests. `backlogged` marks a pause already due before the
  preceding completion. The timing alone assigns no cause.
* `lag_area_ns` sums follower start minus due, broken down by class.
  `observed_drain_ns` spans pause end to last follower end. If the pass
  ends without observing a break, `censored` is true and the observed
  interval is only a lower bound on drain.
* Each class's `response_p99` is the nearest-rank response (end minus due),
  with ties in issue order. Its lag, service and zero-based index belong to
  that same request. The class totals cover the entire pass.
