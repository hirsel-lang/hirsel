# SSE event stream

## What is measured

This workload measures `std.sse` streaming decode and event encoding against two
Rust decoders: `sse-core` 0.3.0 (primary yardstick; zero-I/O state machine over
borrowed `&[u8]` chunks via `bytes::Buf` with no per-chunk copy) and
`eventsource-stream` 0.2.3 (historical peer; owns three `String`s per emitted
event over a slice `Stream` with a no-op waker).

Both drivers generate the same corpus from SplitMix64 seed `0x53534531`. All 12
rows in `workload.json` are covered:

- **Decode (10 rows):** token events in 64, 1,460, and 16,384-byte chunks
  (`tokens-64`, `tokens-1460`, `tokens-16384`); field-rich events (`fields-64`,
  `fields-1460`); multiline HTML (`html-1024`, `html-8192`); mixed UTF-8 scalar
  widths (`unicode-512`); CRLF comments (`comments-crlf-64`); and a 64 KiB data
  line in 1,460-byte chunks (`long-1460`).
- **Encode (2 rows, Hirsel-only):** `std.sse.event` on single-line (`encode-1`)
  and 8-line (`encode-8`) payloads. Neither Rust peer exposes a public encoder.

Wire and event-log SHA-256 digests are computed outside the timed window. Inside
the `perf_window` FIFO gate, each driver folds event count, byte count, first
and last data bytes, and a small length fold. Both drivers also provide a
`harness` mode (empty decoder with the same chunk walk and fold) to bound
harness overhead.

`check-edge` tests 13 WHATWG HTML §9.2.5–9.2.6 edge classes across every
two-chunk split: whole/split/double UTF-8 BOM, CR/LF/CRLF splits and trailing
`\r\r`, NUL and empty `id`, empty `data`, `data` without colon, two spaces after
colon, unknown/wrong-case fields, invalid/overflowing `retry`, split ill-formed
UTF-8, and unfinished last event with `id` and `retry`. `std.sse` and
`sse-core` 0.3.0 match byte-for-byte on all 13 classes.

## How to run

Build the Hirsel driver and pinned Rust peers (`Cargo.lock`, Rust edition 2021,
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`) in a
working directory, then run correctness checks or timed rows (or invoke the
portable runner on `workload.json`):

```bash
hirsel build tools/perf/portable/workloads/sse-event-stream/hirsel \
  --release --frozen --package-store core/vendor --target-cpu x86-64-v3 \
  --grant Args --grant Clock --grant Stdout --dir "$PWD" -o ./hirsel
make -f tools/perf/portable/workloads/sse-event-stream/Makefile all check
./hirsel time tokens-1460 16 <sample_dir>
./peer time sse-core tokens-1460 <sample_dir>
```

## Current measurements

Seven interleaved rounds per row with `setarch x86_64 -R`, FIFO-gated `perf
stat`, and one shared `x86-64-v3` binary per engine across both CPUs (AMD EPYC
7401P and Intel Core i9-13900 P-core). Values are `instructions/B` and
`cycles/B` as `median (min)`. `6e4aff640dde` is the prior landed decoder,
`current` is the decoder with short-text SIMD UTF-8 validation/repair and
streaming multi-chunk `data:` lines, and `sse-core` is the pinned peer. All
engines matched `wire_sha256`, `event_sha256`, and output folds on every decode
row; `check-edge` matched `sse-core` on all 13 edge classes.

| row | AMD `6e4aff640dde` | AMD `current` | AMD `sse-core` | Intel `6e4aff640dde` | Intel `current` | Intel `sse-core` |
| --- | --- | --- | --- | --- | --- | --- |
| tokens-64 | 16.48i / 6.58 (6.57)c | 16.41i / 7.53 (5.72)c | 17.51i / 8.87 (7.20)c | 16.48i / 2.78 (2.73)c | 16.41i / 2.76 (2.65)c | 17.51i / 3.72 (3.70)c |
| tokens-1460 | 11.29i / 4.02 (3.90)c | 11.34i / 3.10 (3.09)c | 15.09i / 5.82 (5.13)c | 11.29i / 1.90 (1.89)c | 11.34i / 1.91 (1.89)c | 15.09i / 3.42 (3.39)c |
| tokens-16384 | 11.08i / 4.15 (3.91)c | 11.13i / 5.78 (2.98)c | 14.99i / 8.91 (8.82)c | 11.08i / 1.83 (1.81)c | 11.13i / 1.83 (1.79)c | 14.99i / 3.34 (3.32)c |
| fields-64 | 18.87i / 8.09 (8.08)c | 19.35i / 12.50 (12.36)c | 22.65i / 16.92 (16.86)c | 18.87i / 4.13 (4.11)c | 19.35i / 4.29 (4.22)c | 22.65i / 6.51 (6.45)c |
| fields-1460 | 13.71i / 4.99 (4.98)c | 14.06i / 4.79 (4.75)c | 20.11i / 12.63 (9.31)c | 13.71i / 2.62 (2.61)c | 14.06i / 2.65 (2.62)c | 20.11i / 5.45 (5.33)c |
| html-1024 | 3.37i / 1.20 (1.20)c | 3.39i / 1.14 (1.13)c | 3.93i / 1.64 (1.63)c | 3.37i / 0.76 (0.71)c | 3.39i / 0.73 (0.71)c | 3.94i / 1.00 (0.99)c |
| html-8192 | 3.09i / 1.00 (1.00)c | 3.13i / 1.02 (0.95)c | 3.77i / 1.52 (1.50)c | 3.09i / 0.64 (0.62)c | 3.13i / 0.63 (0.62)c | 3.79i / 0.93 (0.91)c |
| unicode-512 | 34.78i / 26.12 (18.59)c | 20.29i / 7.58 (7.54)c | 25.32i / 16.51 (15.03)c | 34.78i / 14.56 (14.51)c | 20.29i / 3.71 (3.67)c | 25.32i / 12.70 (12.56)c |
| comments-crlf-64 | 5.97i / 1.69 (1.63)c | 6.18i / 3.21 (3.15)c | 5.96i / 3.33 (3.24)c | 5.97i / 1.00 (0.98)c | 6.18i / 1.01 (1.00)c | 5.96i / 1.15 (1.14)c |
| long-1460 | 0.89i / 0.68 (0.44)c | 0.80i / 0.48 (0.30)c | 0.94i / 0.66 (0.65)c | 0.89i / 0.28 (0.26)c | 0.80i / 0.19 (0.18)c | 0.94i / 0.21 (0.21)c |
| encode-1 | 7.27i / 2.38 (2.32)c | 7.31i / 4.16 (4.09)c | — | 7.27i / 1.32 (1.29)c | 7.31i / 1.33 (1.31)c | — |
| encode-8 | 3.67i / 1.31 (1.31)c | 3.46i / 1.94 (1.90)c | — | 3.67i / 0.74 (0.73)c | 3.46i / 0.70 (0.70)c | — |

## Notes on `unicode-512` and `long-1460`

`current` is faster than `sse-core` on all 10 decode rows on both CPUs
(including `unicode-512`: 7.58 vs 16.51c AMD, 3.71 vs 12.70c Intel; and
`long-1460`: 0.48 vs 0.66c AMD, 0.19 vs 0.21c Intel).

- **`long-1460` root cause and fix:** `scan_line` already executes a 256-bit
  AVX2 `vpcmpeqb %ymm` loop in `x86-64-v3` builds (the 128-bit loop beside it
  is dead code). The earlier 0.28 vs 0.20c gap on Intel came from double-copying
  multi-chunk `data:` lines: each 1,460-byte chunk was appended to `d.line` and
  then copied a second time into `d.data` when the newline arrived. Streaming
  multi-chunk ASCII `data:` lines directly into `d.data` cut `long-1460` from
  0.89i / 0.28c to 0.80i / 0.19c on Intel and 0.68c to 0.48 (0.30)c on AMD.
- **`comments-crlf-64`:** Hirsel beats `sse-core` in cycles on both CPUs (3.21
  vs 3.33c AMD; 1.01 vs 1.15c Intel) while retiring slightly more instructions
  (6.18 vs 5.96i/B) from per-line control checks around short CRLF comment
  lines.
