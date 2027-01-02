# Async sync corpus (`async-sync`)

Matched three-way benchmarks for channels, synchronization, select/race, cancellation, latest-value registers, and timers in Hirsel, Rust on Tokio (`=1.53.2`), and Go (`1.27.5`). Every kernel performs equal work and verifies an identical 64-bit digest across all three engines.

## Protocol

Each binary supports:

- `<bin> list` — prints `kernel\tdefault_rounds\tcores\thas_latency`
- `<bin> ROUNDS KERNEL [CORES]` — runs `KERNEL` and prints `kernel\telapsed_ns\tops\tdigest\tp50_ns\tp99_ns\tp999_ns`

## Build and run

Build the pure-Hirsel runner and execute on idle physical cores (at least 8 distinct physical cores in `CPU_LIST` with idle siblings):

```sh
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
h="$HIRSEL_CACHE_DIR/live/hirsel"
"$h" build tools/perf/corpus/async-sync/run --target-cpu x86-64-v3 -o /tmp/async-sync-run
/tmp/async-sync-run "$h" "$(command -v cargo)" "$(command -v go)" "1,2,3,5,6,7,8,9" "$PWD/results/async-sync" "$PWD/tools/perf/corpus/async-sync"
```

Pass `--long` to scale rounds by 4x or `--repeats N` to adjust interleaved passes (default 3).

The runner builds all three binaries with `-C target-cpu=x86-64-v3` (Rust/Hirsel), runs interleaved `perf stat` (`cycles:u,cycles:k,instructions:u,instructions:k,context-switches`), `/usr/bin/time -f "%M"` (peak RSS KiB), and a separate `strace -f -c -e trace=futex` pass, checks exact digest equality, and writes `raw.tsv`, `full.tsv`, and `gaps.tsv`.

## Held-out rule

A kernel is held out when the last hex digit of `SHA-256(name)` is even. All kernels are timed, but held-out kernel names are omitted from `gaps.tsv` (only their aggregate geometric mean ratio is reported).
