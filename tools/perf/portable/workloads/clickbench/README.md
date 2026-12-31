# ClickBench on a shared Parquet file

The portable rows `clickbench/q1` through `clickbench/q43` use the one-based query
numbers in [ClickBench for DuckDB](https://github.com/ClickHouse/ClickBench/blob/6a24dbfc49a683e588ee3603e7fd02dc91509a69/duckdb/queries.sql).
The [Hirsel driver](hirsel/main.hirsel) calls the public
[`hirsel.ai/hits_bench` package](https://github.com/hirsel-lang/benchmarks/tree/main/clickbench)
at the revision in [hirsel.lock](hirsel.lock). The [Makefile](Makefile) uses
that revision for the DuckDB C++ peer too.

## Run and profile

On Linux x86-64 with AVX2, GNU Make, tar, g++, taskset and user-space perf
counters, run a single query or the whole suite in a portable bundle.

```sh
bash hirsel-perf/run --prepare --rows clickbench/q21
bash hirsel-perf/run --measure --rows clickbench/q21
bash hirsel-perf/run --rows clickbench
```

Hirsel builds offline from this workspace's `vendor/`. On a cache miss the
peer setup uses curl to fetch the [DuckDB 2.0.1 shared library](https://github.com/duckdb/duckdb/releases/tag/v2.0.1),
the query file and the matching peer source. It checks [their SHA-256
digests](sources.sha256) before using any input. For offline setup populate
`$HOME/.cache/hirsel-bench-peers/clickbench/inputs/` on a connected host and
copy that directory to the measurement host. To warm it from a checkout, run
the following from the repository root.

```sh
W=$PWD/tools/perf/portable/workloads/clickbench
scratch=$(mktemp -d)
make -C "$scratch" -f "$W/Makefile" inputs
```

To investigate one query outside the timed comparison, build the release
driver in that scratch directory. Keep the executable and its debug data with
the profile. Adjust the round count to capture a useful number of samples.

```sh
hirsel build "$W/hirsel" --release --frozen --package-store "$W/vendor" \
  --target-cpu x86-64-v3 --grant Args --grant Tasks --grant Clock \
  --grant Stdout --dir "$scratch" -o "$scratch/hirsel"
cd "$scratch"
make -f "$W/Makefile" check
hirsel prof exec ./hirsel --pmu cycles,instructions --out q21.hprof -- time 21 200
hirsel prof top q21.hprof --event cycles
```

## Input and measurement

The generated fixture has 250,000 rows, 28 columns and eight Zstandard row
groups, with 32,768 rows per full group and seed zero. [table.sha256](table.sha256)
pins the file. The rows measure a warm Parquet scan on one logical CPU. DuckDB
uses a single thread and reads the same file through a view. Results describe
this generated workload separately from the full ClickBench dataset and
DuckDB's loaded-table leaderboard.

Setup verifies the file and compares both engines' full answer streams with
[answers.txt](answers.txt), produced by the pinned DuckDB peer. This also runs
when selecting just one row. Each process runs one untimed query before opening
the counter window. Inside the window each repeat executes the query, renders
the result and checks it against that first answer. The runner checks each
sample's answer and round count again, alternates engines, and reports time,
instructions, cycles, branch misses and cache misses per query.

[The consumer law](hirsel/laws.hirsel) checks the SHA-256 of all 43 canonical
answer lines for each of three smaller fixtures. The `(rows, rows per group,
seed)` tuples are `(0, 3, 0)`, `(1, 1, 0)` and `(1023, 17, 1000005)`. To
reproduce a reference digest, write the corresponding `hits_bench` fixture and
run `./peer answers FILE queries.sql | sha256sum`.

## Reference terms

The [ClickBench contributors](https://github.com/ClickHouse/ClickBench/tree/6a24dbfc49a683e588ee3603e7fd02dc91509a69)
license the external query file under [CC BY-NC-SA 4.0](https://github.com/ClickHouse/ClickBench/blob/6a24dbfc49a683e588ee3603e7fd02dc91509a69/LICENSE).
Respect those terms when using or redistributing it. The
[public benchmark's reference notes](https://github.com/hirsel-lang/benchmarks/blob/main/clickbench/reference/NOTICE.md)
explain exact sums and counts for averages, tie ordering and byte-preserving
text output. DuckDB is [MIT licensed](https://github.com/duckdb/duckdb/blob/8d78114e90a53823803660bf821f6073ac87da8c/LICENSE).

## Sampling depth

The profiler copies 65,408 bytes of the user stack per sample on this workload.
Shorter copies can stop inside the callbacks used by the Parquet decoder and
spill sorter. The setting affects profiling only. Inspect the capture for lost
samples and failed unwinds even when the number of truncated stacks is zero.

The fastest scans have more repetitions so the same command can serve the
counter window and a separate statistical capture. The two engines always use
the same number of repetitions for a given row. Compare per-query metrics.
For a direct capture use the same stack setting as the portable runner.

```sh
hirsel prof exec ./hirsel --pmu cycles,instructions --set host.prof.stack_bytes=65408 \
  --out q33.hprof -- time 33 8
hirsel prof top q33.hprof --event cycles --by self
```
