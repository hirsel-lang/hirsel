# Async tasks benchmark corpus

Matched Hirsel, Rust (Tokio `=1.53.2`), and Go (`1.27`) benchmarks (37 runnable cells across 1/2/4/8 cores; `parked_tasks_1m_1c` is callable directly and recorded as blocked in `ledger.tsv`) covering task spawn/join, payload transfer, fork-join trees, DAGs, actors/mailboxes, RPCs, rendezvous, parallel map/reduce/sort/scan, pipelines, scheduling fairness, blocking offload, work stealing, and memory per parked task.

## CLI contract

All three binaries (`hi`, `tokio`, `go`) accept the same CLI and print identical tab-separated columns:

- `BIN list` prints `kernel\tcores\tdefault_rounds`
- `BIN ROUNDS KERNEL` prints `kernel\tcores\telapsed_ns\tops\tdigest\tp50_ns\tp99_ns\tp999_ns`

Digests must match bit-for-bit across all three engines.

## Build

```sh
HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" "$HOME/.cache/hirsel/live/hirsel" \
  build tools/perf/corpus/async-tasks --target-cpu x86-64-v3 -o /tmp/async-tasks-hi

RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --offline \
  --manifest-path tools/perf/corpus/async-tasks/tokio/Cargo.toml

(cd tools/perf/corpus/async-tasks/go && go build -o /tmp/async-tasks-go .)

cc -O2 tools/perf/corpus/async-tasks/bench.c -o /tmp/async-tasks-bench -lm
```

## Measure

Pin to idle physical cores whose SMT siblings are idle:

```sh
/tmp/async-tasks-bench \
  --hirsel /tmp/async-tasks-hi \
  --tokio tools/perf/corpus/async-tasks/tokio/target/release/async-tasks-tokio \
  --go /tmp/async-tasks-go \
  --cpus 0,1,2,3,4,5,6,7 \
  --out /tmp/async-tasks-out \
  --futex
```

Pass `--scale 5` for longer runs and `--samples 5` for more interleaved samples. Kernels whose SHA-256 ends in an even hex digit are held out: timed in `raw.tsv`, omitted by name from `gaps.tsv`, and summarized by geometric mean only.
