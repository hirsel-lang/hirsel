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

Each table is one interleaved run. `4eced454839^` is the decoder before
short-text SIMD UTF-8 validation and streamed `data:` lines, `4eced454839` the
one that added them, `current` the one that holds its phase in an enum, and
`sse-core` the pinned peer. The three Hirsel decoders are built by the same
compiler for `x86-64-v3`, each with the UTF-8 code of its own commit. All
matched `sse-core` in `check` and `check-edge`, and in the output folds of every
decode row.

Where the code lands in the binary moves a row by a few percent, so every
decoder is built in seven code layouts (three for the peer). Values are the
median over the layouts of each layout's `median (min)`. `encode-1` and
`encode-8` run the same encoder in all three, so their differences show what
placement and noise still leave.

Intel Core i9-13900 P-core, 11 rounds, FIFO-gated `perf stat`,
`instructions/B` and `cycles/B`. A sample is repeated, up to 40 times, when
the core's other thread ran during it:

| row | `4eced454839^` | `4eced454839` | `current` | `sse-core` |
| --- | --- | --- | --- | --- |
| tokens-64 | 15.82i / 2.64 (2.62)c | 15.78i / 2.70 (2.68)c | 15.87i / 2.66 (2.61)c | 17.51i / 3.75 (3.72)c |
| tokens-1460 | 10.78i / 1.85 (1.76)c | 10.80i / 1.84 (1.81)c | 10.80i / 1.84 (1.80)c | 15.09i / 3.45 (3.40)c |
| tokens-16384 | 10.56i / 1.67 (1.66)c | 10.59i / 1.72 (1.69)c | 10.59i / 1.73 (1.71)c | 14.99i / 3.33 (3.31)c |
| fields-64 | 18.50i / 4.11 (4.07)c | 18.69i / 4.04 (3.98)c | 18.59i / 4.03 (3.98)c | 22.65i / 6.52 (6.46)c |
| fields-1460 | 13.47i / 2.54 (2.49)c | 13.51i / 2.56 (2.52)c | 13.51i / 2.57 (2.54)c | 20.10i / 5.42 (5.29)c |
| html-1024 | 3.34i / 0.71 (0.69)c | 3.32i / 0.71 (0.69)c | 3.33i / 0.71 (0.69)c | 3.94i / 1.06 (1.03)c |
| html-8192 | 3.07i / 0.61 (0.60)c | 3.07i / 0.62 (0.61)c | 3.07i / 0.61 (0.61)c | 3.79i / 0.96 (0.92)c |
| unicode-512 | 34.08i / 14.28 (14.17)c | 19.64i / 3.54 (3.48)c | 19.57i / 3.54 (3.49)c | 25.32i / 12.70 (12.57)c |
| comments-crlf-64 | 5.88i / 1.03 (0.99)c | 5.94i / 0.98 (0.96)c | 5.83i / 0.95 (0.93)c | 5.96i / 1.16 (1.14)c |
| long-1460 | 0.88i / 0.27 (0.27)c | 0.79i / 0.19 (0.19)c | 0.79i / 0.19 (0.18)c | 0.94i / 0.21 (0.21)c |
| encode-1 | 7.30i / 1.25 (1.24)c | 7.30i / 1.30 (1.28)c | 7.30i / 1.32 (1.30)c | — |
| encode-8 | 3.47i / 0.74 (0.71)c | 3.47i / 0.75 (0.73)c | 3.47i / 0.76 (0.73)c | — |

AMD EPYC virtual machine without hardware counters, 60 rounds, `ns/B`. The
binaries are the ones of the Intel table:

| row | `4eced454839^` | `4eced454839` | `current` | `sse-core` |
| --- | --- | --- | --- | --- |
| tokens-64 | 1.092 (0.981) | 1.062 (0.962) | 1.082 (0.965) | 1.648 (1.494) |
| tokens-1460 | 0.715 (0.630) | 0.707 (0.631) | 0.708 (0.630) | 1.496 (1.335) |
| tokens-16384 | 0.663 (0.598) | 0.666 (0.596) | 0.683 (0.597) | 1.452 (1.315) |
| fields-64 | 1.476 (1.283) | 1.489 (1.309) | 1.490 (1.296) | 2.555 (2.267) |
| fields-1460 | 1.076 (0.867) | 1.070 (0.866) | 1.052 (0.862) | 2.295 (1.967) |
| html-1024 | 0.244 (0.204) | 0.247 (0.205) | 0.249 (0.204) | 0.391 (0.319) |
| html-8192 | 0.190 (0.178) | 0.193 (0.180) | 0.193 (0.179) | 0.318 (0.288) |
| unicode-512 | 4.480 (4.055) | 1.306 (1.196) | 1.320 (1.202) | 4.503 (4.156) |
| comments-crlf-64 | 0.396 (0.340) | 0.383 (0.345) | 0.385 (0.340) | 0.432 (0.372) |
| long-1460 | 0.102 (0.084) | 0.066 (0.062) | 0.067 (0.061) | 0.096 (0.084) |
| encode-1 | 0.507 (0.459) | 0.505 (0.473) | 0.504 (0.474) | — |
| encode-8 | 0.333 (0.260) | 0.330 (0.257) | 0.331 (0.258) | — |

## Notes

`current` is faster than `sse-core` on all 10 decode rows on both machines, from
1.12 times on `comments-crlf-64` on AMD to 3.6 times on `unicode-512` on Intel.

- **`unicode-512`:** short-text SIMD validation cuts 34.08i / 14.28c to
  19.64i / 3.54c on Intel and 4.480 to 1.306 ns/B on AMD.
- **`long-1460`:** streaming multi-chunk ASCII `data:` lines straight into
  `d.data` avoids copying each chunk a second time when the newline arrives:
  0.88i / 0.27c to 0.79i / 0.19c on Intel, 0.102 to 0.066 ns/B on AMD.
- **`fields-*` and `comments-crlf-64`:** with one compiler for all versions,
  `4eced454839` retires 1 % more instructions than its parent on `fields-64`,
  0.3 % on `fields-1460` and 1 % on `comments-crlf-64`. The larger rises shown
  here before compared binaries from different compilers. The enum takes back
  half of it on `fields-64` and all of it on `comments-crlf-64`, and costs 0.6 %
  more instructions on `tokens-64`; no row gets measurably slower.
