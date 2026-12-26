# Sampled missed optimizations

Save the one-line release run receipt and query the same archive. The command
below reads the two reports in order from standard input. Give each workload a
stable consumer name and supply the source revision of the measured program.

```sh
hirsel prof run "$package" --release --json --out run.hprof \
  3>guest.out 4>guest.err >run.json
hirsel prof remarks run.hprof --limit 4096 --json >remarks.json
awk 1 run.json remarks.json | hirsel run tools/perf/hotspots -- \
  "$consumer" "$revision" "$PWD/remarks.json" >hotspots.jsonl
```

Keep the receipt and archive together. Rerun the last two commands to change
the query limit without sampling again. The producer compares the executable
identity in the receipt to the profile's image digest. The consumer name and
revision are supplied by the caller.

Each line is one discovery lead. The ID depends on the consumer, optimization
kind, decision ID and reason. Ranking uses the measured primary-event period
of the hottest site for each such reason, with sample count as the tiebreaker.
The profiler assigns each sample to at most one missed decision before it
limits the table. Static groups have a separate limit applied before the
dynamic join. The producer reports both truncation flags and never adds group
weights, repeated sites, static counts or estimated savings.

Missing remarks, disabled sampling and unmeasured decisions produce no leads.
A malformed report or a mismatched executable fails before any output.
Read the quality warnings and sampling coverage before comparing ranks.
Inspect the indicated code and measure a change to test whether a missed
optimization explains any of the observed work.
