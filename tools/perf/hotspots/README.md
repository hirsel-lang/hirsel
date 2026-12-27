# Sampled source costs

Save a release receipt and query the same archive with `prof costs`. Give the
workload a stable consumer name and supply the source revision you measured.

```sh
hirsel prof run "$package" --release --json --out run.hprof \
  3>guest.out 4>guest.err >run.json
hirsel prof costs run.hprof --limit 100000 --json >costs.json
awk 1 run.json costs.json | hirsel run tools/perf/hotspots -- \
  "$consumer" "$revision" "$PWD/costs.json" >hotspots.jsonl
```

For an existing executable, save the JSON from
`hirsel build --release --report-frames --json` as the first line and use
`hirsel prof exec` with `--debug` pointing to the build output directory.
Keep the receipt, archive and debug file together. Hotspots checks the image
digest against the receipt. If the query drops rows, increase its limit and
repeat the query against the same archive. Use the complete, unfiltered table.

Each line is one discovery lead. Its ID depends on the consumer, cost kind,
outcome and reason. Ranking uses the exclusive primary-event period of the
hottest site for each reason, with sample count as the tiebreaker. Required
work contributes to the sample accounting and produces no optimization lead.
Samples outside every emitted range appear together as unmapped work.
Unplaced sites and lost samples are reported separately.

Read the quality warnings before comparing ranks. Inspect annotated code and
measure the change on the original workload before claiming savings.
