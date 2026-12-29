# awk-bytecode-vm

Compares Hirsel's POSIX AWK parser, typed bytecode compiler, and VM (vendored from `hirsel.ai/awk` and `hirsel.ai/sd` in `hirsel-lang/htools@14064d78132d327f61bf002ec36dae50c2792147`) against `mawk` 1.3.4-20261228 (`ThomasDickey/mawk-snapshots@58adc6c13ebb37ca9cc7e3f934b705b2ae12acbb`, compiled with `cc -O3 -DNDEBUG -march=x86-64-v3`).

## Corpus

Six frozen POSIX AWK programs paired with deterministic ~16 MiB ASCII/TSV/log inputs generated from SplitMix64 seed `0x41574b31`:

| Row | Program | Input | Focus |
|---|---|---|---|
| `log-agg` | `programs/log_agg.awk` | `log_agg.txt` (16.0 MiB, 264,120 lines) | Whitespace field splitting and associative-array aggregation |
| `regex-gsub` | `programs/regex_gsub.awk` | `regex_gsub.txt` (16.0 MiB, 167,088 lines) | Multi-rule ERE regex filtering and `gsub`/`sub` rewrites |
| `expr-eval` | `programs/expr_eval.awk` | `expr_eval.txt` (16.0 MiB, 44,527 lines) | Mutually recursive user-function expression evaluator |
| `tsv-join` | `programs/tsv_join.awk` | `tsv_join.txt` (16.2 MiB, 200,000 TSV rows) | 40,000-key dimension build and 160,000-row keyed join |
| `window-stats` | `programs/window_stats.awk` | `window_stats.txt` (16.0 MiB, 214,214 lines) | 32-element sliding-window mean, `sqrt` standard deviation, and EMA |
| `str-build` | `programs/str_build.awk` | `str_build.txt` (16.0 MiB, 66,544 lines) | Nested-loop string building (`substr`, `toupper`/`tolower`, `sprintf`, `index`) |

## Oracle and Timing

- Both engines preload program and input files in page cache, then time full compilation plus VM execution through final `END` output inside the `perf_window` gate under `LC_ALL=C` on one pinned P-core (`x86-64-v3`).
- `make check` verifies pinned `programs.sha256`, `corpus.sha256`, `answers.txt`, and byte-for-byte `cmp` equality of complete stdout across all six programs against `mawk`.
