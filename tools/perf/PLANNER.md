# Planning and replaying performance sweeps

Build the [performance operator](README.md) and set `POLICY` to its installed
execution policy. Run these commands from the operator directory.

## Inspect the plan

```sh
bin/hirsel-perf "$POLICY" mine --plan --workloads compiler,parquet
bin/hirsel-perf "$POLICY" mine --plan --workloads compiler,parquet --hosts "$HOSTS"
```

The first command reads the portfolio and reservations. The second also probes
the selected native hosts for a matching CPU class and kit. Set `HOSTS` to a
comma-separated list of host names. Neither command starts a measurement.

## Run a sweep

```sh
bin/hirsel-perf "$POLICY" mine --workloads compiler,parquet --out "$OUT"
bin/hirsel-perf "$POLICY" mine --kit "$CANDIDATE" --base "$BASE" --out "$OUT"
```

The default sweep resolves `$HOME/.cache/hirsel/live/hirsel` once. The
compiler, base and profiler share that immutable universe and its sibling
`revision`. Each selected host must have the pinned universe and revision.
Explicit `--kit` and `--base` select the comparison binaries. Product workloads
and the fallback profiler still use the pinned live universe.

Use the same snapshot directory for subsequent runs. The miner checks receipt
inputs, freshness, CPU identity and deterministic build evidence before reusing
a shard. `--force` requests new measurements. Publication retains healthy
unrun receipts and records a withheld attempt in `last_sweep_status.json`.

## Render saved receipts

```sh
bin/hirsel-perf "$POLICY" mine --render "$OUT"
bin/hirsel-perf "$POLICY" mine --render "$OUT" --bench-dir "$LIVE"
```

Rendering reads `index.json` and the named workload receipts. It regenerates
the reports without starting a sweep. Set `LIVE` to a separate directory of
peer measurements if needed. The ranking lists missing evidence for unranked
rows. Regenerate receipts with an unsupported schema by measuring those
workloads again.
