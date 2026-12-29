# hwc-small-input-startup

Process launch and small-input stdin counting workload comparing pinned `hirsel-lang/htools` `hwc` (`dd9972757ac2381f8862655c838b092a93cb63f9`, `tools/hwc/main.hirsel` + `packages/wc/wc.hirsel`) against standalone `uutils/coreutils` `0.8.0` `wc` (`c4093734e2ebe2efb7d65e216cd1444664bcf26a`, built with `cargo build --release --locked -p uu_wc --bin wc`, `opt-level=3`, fat LTO, `codegen-units=1`, `target-cpu=x86-64-v3`, `LC_ALL=C`).

## Corpus

Generated deterministically by `driver.c` from SplitMix64 seeds `0x4857433434000001..04`:

- **`empty.txt`** (`0 B`): empty stdin pipe (`0` lines, `0` words, `0` bytes).
- **`small_64.txt`** (`64 B`): ASCII text with spaces, tabs, LF, and an unterminated last word (`3` lines, `11` words, `64` bytes).
- **`page_4096.txt`** (`4,096 B`): ASCII text with spaces, tabs, LF, and an unterminated last word (`159` lines, `659` words, `4,096` bytes).
- **`stream_1m.txt`** (`1,048,576 B`, 1 MiB): separate streaming control in tier `streaming-control`, scored outside the `startup` tier (`38,719` lines, `168,444` words, `1,048,576` bytes).

`corpus.sha256` freezes the exact SHA-256 digests of all four corpus files.

## Oracle

`driver oracle` checks all 12 `(input, flag)` combinations (`-l`, `-w`, `-c` with implicit stdin, one field per invocation) under `LC_ALL=C`:

- Exit status strictly `0` and empty stderr (`0` bytes).
- Stdout strictly matches `^[0-9]+\n$` (single decimal count + LF).
- Independently counts LF bytes, ASCII whitespace-to-word transitions (including the first word), and total bytes.
- Compares stdout byte-for-byte between `hwc`, `uutils wc 0.8.0`, and the independent oracle, pinned in `answers.txt`.

## Timed protocol

`driver.c` launches each binary directly via `posix_spawn` (no shell) with identical inherited environment (`LC_ALL=C`) and a prefilled closed stdin pipe prepared before timing each launch:

- Measures **launch through first stdout byte** (`cold_start_median_ns`, `cold_start_p95_ns`) and **launch through successful exit** (`elapsed_median_ns`, `elapsed_p95_ns`) separately, plus `peak_rss_bytes` and `perf` counters (`instructions:u`, `cycles:u`, `branch-misses`, `cache-misses`).
- Startup rows (`tier: "startup"`): `1,001` fresh direct launches per sample.
- Streaming control rows (`tier: "streaming-control"`): `201` fresh direct launches per sample, kept outside the startup geometric mean.
- `driver ab <dir> <hwc> <wc> <case> 1001` runs interleaved `ABBA` alternating fresh launches on one pinned P-core for direct A/B comparisons.
