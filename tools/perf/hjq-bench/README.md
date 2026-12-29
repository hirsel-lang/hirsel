# hjq-bench

Run the same jq programs on three release binaries. The suite covers NDJSON projection, filtering and reduction, array length, iteration, mapping, reduction and slicing, nested updates, recursive traversal, reconstruction and flattening, keyed grouping, sorting and deduplication, and string and regex operations. See [workloads.hirsel](workloads.hirsel) for the exact filters and row counts.

## Run on Linux

Build from this directory. The package has its own workspace and requires the standard library only. Use a fresh directory for each run. Put regular executable files named `hjq`, `jq` and `jaq` in it. Build hjq from the revision you pass to the runner.

```sh
export HIRSEL="$HOME/.cache/hirsel/compiler-kit/hirsel" HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
"$HIRSEL" test . --all
"$HIRSEL" build . --release --grant Exec=host -o "$RUN/hjq-bench"
cd "$RUN"
taskset -c "$CPU" ./hjq-bench --json "$HJQ_SHA" > receipts.json
```

Set `RUN` to an absolute path, `CPU` to an allowed core, and `HJQ_SHA` to the 40-digit commit. The runner needs GNU time at `/usr/bin/time`. Each engine must accept `--version` and `-c FILTER FILE`. Only the NDJSON reduction adds `-n` so that `inputs` sees the first record. All engines receive identical arguments, file contents and locale (`LC_ALL=C`).

- `--only NAME` runs one workload, for example `--only deep-update`.
- `--smoke` uses 512 rows and one timed sample. Receipts carry `smoke: true`. Exclude these from performance series.
- `--profile` adds separate user-mode `perf stat` and `perf record` passes after timing. It needs Linux perf on PATH, access to hardware counters, and an unused `profiles` directory name. Inspect `profiles/NAME-ENGINE.stat` and `perf report --stdio -i profiles/NAME-ENGINE.data`. For a Hirsel executable with DWARF instead of a function symbol table, use `perf script -F ip,dso,dsoff` and resolve image-relative addresses with `addr2line -fe hjq`.

## Measurement and receipts

The deterministic generator writes one fixture per workload under a temporary `bench-work` directory. One warmup per engine precedes five timed rounds. The starting engine rotates each round. Monotonic wall time covers launching GNU time and the engine, reading the input, executing the filter, draining stdout to a pipe and waiting for process exit. Fixture generation, verification, hashing, reading the RSS file and profiling are outside the timed interval. The 120-second deadline and 64 MiB stdout limit apply to each child.

The first jq run supplies the nonempty oracle. Every other invocation, including the profiling passes, must exit zero and match that output byte for byte, including object order, whitespace and final newlines. A failure exits nonzero without emitting a partial batch. No sorting or normalization is applied to engine output.

Read one JSON document from stdout and select `.schema == "hjq-bench/v1"` and `.smoke == false`. Use the caller-supplied `.hjq_revision` together with the measured `.receipts[].engine.binary_sha256` and version. Each workload has three rows. Match on workload, filter and input SHA-256. Each row includes the raw wall samples in nanoseconds, median milliseconds, decimal MB/s (input bytes divided by median elapsed seconds and 1,000,000), maximum child RSS in KiB across timed samples, and exact stdout length, SHA-256 and parity. With profiling, `perf` contains cycles, instructions, IPC, branches and branch misses for one additional execution. Otherwise it is null.
