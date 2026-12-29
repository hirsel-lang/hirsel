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
`cycles/B` as `median (min)`. `493cb34f372` is the prior landed decoder,
`6e4aff640dde` is the current decoder, and `sse-core` is the pinned peer. All
engines matched `wire_sha256`, `event_sha256`, and output folds on every decode
row. Empty-decoder harness share was at most 10.0% of timed cycles on AMD and
8.8% on Intel across all rows.

| row | AMD `493cb34f372` | AMD `6e4aff640dde` | AMD `sse-core` | Intel `493cb34f372` | Intel `6e4aff640dde` | Intel `sse-core` |
| --- | --- | --- | --- | --- | --- | --- |
| tokens-64 | 23.36i / 8.69 (8.67)c | 16.48i / 6.58 (6.57)c | 17.51i / 7.30 (7.27)c | 23.36i / 4.26 (4.23)c | 16.48i / 2.78 (2.73)c | 17.51i / 3.71 (3.70)c |
| tokens-1460 | 21.08i / 7.47 (7.46)c | 11.29i / 4.02 (3.90)c | 15.09i / 5.29 (5.29)c | 21.08i / 3.50 (3.48)c | 11.29i / 1.90 (1.89)c | 15.09i / 3.41 (3.39)c |
| tokens-16384 | 21.01i / 8.44 (7.39)c | 11.08i / 4.15 (3.91)c | 14.99i / 7.83 (5.18)c | 21.01i / 3.47 (3.42)c | 11.08i / 1.83 (1.81)c | 14.99i / 3.32 (3.31)c |
| fields-64 | 27.17i / 11.60 (11.59)c | 18.87i / 8.09 (8.08)c | 22.65i / 11.65 (11.62)c | 27.17i / 5.81 (5.71)c | 18.87i / 4.13 (4.11)c | 22.65i / 6.53 (6.46)c |
| fields-1460 | 23.79i / 9.88 (9.88)c | 13.71i / 4.99 (4.98)c | 20.10i / 9.25 (9.24)c | 23.79i / 4.53 (4.51)c | 13.71i / 2.62 (2.61)c | 20.10i / 5.35 (5.30)c |
| html-1024 | 6.81i / 2.82 (2.81)c | 3.37i / 1.20 (1.20)c | 3.93i / 1.63 (1.62)c | 6.81i / 1.39 (1.38)c | 3.37i / 0.76 (0.71)c | 3.94i / 1.01 (1.00)c |
| html-8192 | 6.56i / 2.67 (2.67)c | 3.09i / 1.00 (1.00)c | 3.77i / 1.68 (1.49)c | 6.56i / 1.29 (1.28)c | 3.09i / 0.64 (0.62)c | 3.79i / 0.93 (0.91)c |
| unicode-512 | 41.01i / 29.09 (21.14)c | 34.78i / 26.12 (18.59)c | 25.32i / 21.78 (15.19)c | 41.01i / 16.11 (16.01)c | 34.78i / 14.56 (14.51)c | 25.32i / 12.63 (12.57)c |
| comments-crlf-64 | 10.54i / 4.54 (3.42)c | 5.97i / 1.69 (1.63)c | 5.96i / 2.05 (2.04)c | 10.54i / 1.82 (1.79)c | 5.97i / 1.00 (0.98)c | 5.96i / 1.14 (1.13)c |
| long-1460 | 0.96i / 0.82 (0.48)c | 0.89i / 0.68 (0.44)c | 0.94i / 0.67 (0.47)c | 0.96i / 0.29 (0.28)c | 0.89i / 0.28 (0.26)c | 0.94i / 0.20 (0.19)c |
| encode-1 | 10.04i / 2.89 (2.82)c | 7.27i / 2.38 (2.32)c | — | 10.04i / 1.69 (1.68)c | 7.27i / 1.32 (1.29)c | — |
| encode-8 | 3.86i / 1.39 (1.38)c | 3.67i / 1.31 (1.31)c | — | 3.86i / 0.78 (0.77)c | 3.67i / 0.74 (0.73)c | — |

## What is still slower and why

`6e4aff640dde` is faster than `493cb34f372` on all 12 rows on both CPUs and
faster than `sse-core` on 8 of 10 decode rows on both CPUs (tokens, fields,
HTML, and comments). Two decode rows still trail `sse-core` in cycles:

- **`unicode-512` (26.12 vs 21.78c AMD; 14.56 vs 12.63c Intel):** 52% of AMD
  cycles and 61% of Intel cycles are in `core/string/utf8_repair_run` and
  `core/string/utf8_repair` (not `std.sse`). Each value averages ~27 bytes of
  mixed 1–4 byte scalars, bypassing the 64-byte SIMD ASCII scan and hitting the
  scalar continuation loop (`for delta in 1..head.width`), which executes a
  checked add, redundant bounds check, stack-spilled continuation bounds
  (`low`/`high`), duplicate `cmp $1, %rdi; je`, and a second `utf8_head` lookup
  per scalar.
- **`long-1460` (0.68 vs 0.67c median / 0.44 vs 0.47c min AMD; 0.28 vs 0.20c
  Intel):** Hirsel retires fewer instructions than `sse-core` (0.89 vs 0.94
  insns/B) and lower AMD min cycles, while Intel cycles trail because
  `Simd[u8, 32]` in `scan_line` lowers to pairs of 128-bit `xmm` operations
  (`pcmpeqb`/`por`/`pmovmskb`) rather than 256-bit AVX2 `ymm` operations as in
  `memchr`, and also ORs each vector into an ASCII flag accumulator so ASCII
  lines skip a second UTF-8 validation pass.
