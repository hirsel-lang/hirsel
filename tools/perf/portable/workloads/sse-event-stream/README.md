# SSE event stream

This workload exercises the public `std.sse` decoder and encoder against two
Rust decoders. `eventsource-stream` 0.2.3 is the historical peer and
`sse-core` 0.3.0 is the main yardstick. `sse-core` is a zero-I/O state machine
driven directly over borrowed `&[u8]` chunks through `bytes::Buf` with no
per-chunk allocation or copy. `eventsource-stream` owns three `String`s per
emitted event and drives a `futures_core::Stream` through an iterator-state
slice stream and a no-op waker with no intermediate chunk `Vec`.

The corpus is generated in both drivers from SplitMix64 seed `0x53534531`.
Decode rows cover token events in 64, 1,460 and 16 KiB chunks, field-rich
events, multiline HTML, mixed UTF-8 scalar widths, CRLF comments and one 64 KiB
data line in 1,460-byte chunks. Encode rows cover `std.sse.event` with one-line
and 8-line payloads (`encode-1` and `encode-8`, Hirsel-only because neither
peer exposes a public encoder). Wire and event-log SHA-256 values are
calculated outside the timed window. During timing each program folds event
count, byte length, first and last data bytes and a small length fold inside
the `perf_window` FIFO gate; no output hash runs inside the window. Both
drivers also expose a `harness` command (empty decoder with the same chunk walk
and fold) to check harness share per row.

## Differing-input oracle (WHATWG HTML §9.2.5–9.2.6)

`make check` and workload setup run `check-edge` over 13 edge-case classes
across every two-chunk split offset: whole and split UTF-8 BOM, double BOM,
CR/LF/CRLF splits including trailing `\r\r`, NUL in `id`, empty `id`, empty
`data`, `data` with no colon, two spaces after a colon, unknown and
wrong-case fields, invalid `retry` values (sign, letters, empty, overflow),
all invalid UTF-8 classes split across chunks, and an unfinished last event
carrying `id` and `retry`.

Hirsel `std.sse` and `sse-core` 0.3.0 match byte-for-byte on all 13 classes
and match the WHATWG HTML specification:

- **BOM (whole, split, double):** WHATWG §9.2.5 (UTF-8 decode) strips one
  leading U+FEFF and preserves any second BOM as part of the field name
  (ignored as unknown). Hirsel and `sse-core` follow the spec;
  `eventsource-stream` 0.2.3 panics slicing inside U+FEFF.
- **CR / LF / CRLF splits and trailing `\r\r`:** WHATWG §9.2.5 defines
  `end-of-line = cr lf / cr / lf`. Hirsel and `sse-core` dispatch on trailing
  `\r\r` across every split; `eventsource-stream` drops the final event when
  the stream ends in `\r\r`.
- **`retry` with sign / letters / overflow:** WHATWG §9.2.6 accepts ASCII
  digits only and ignores non-digits and unrepresentable values. Hirsel and
  `sse-core` ignore `+5`, `-5`, `10ms`, empty, and overflowing values;
  `eventsource-stream` accepts `+5` via `str::parse::<u64>()`.
- **Invalid UTF-8 (all classes, split across chunks):** WHATWG §9.2.5 replaces
  each maximal ill-formed subpart with U+FFFD. Hirsel and `sse-core` produce
  identical replacement output at every split; `eventsource-stream` aborts the
  stream with a UTF-8 error.
- **Unfinished last event at EOF:** WHATWG §9.2.6 commits `retry` when the
  line is processed and discards uncommitted `id` and `data` at EOF. Hirsel and
  `sse-core` preserve the committed `retry` and discard the partial event;
  `eventsource-stream` drops the `retry` attached to an unfinished event.
- **NUL in `id`, empty `id`, empty `data`, `data` without colon, two spaces
  after colon, unknown fields:** all three engines agree with WHATWG §9.2.6.

Peer revisions and builds are pinned by `Cargo.lock`. Rust uses edition 2021,
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3` through
Cargo and `RUSTFLAGS`. Hirsel uses the release `x86-64-v3` build from the
portable runner.

## Round 2 decoder measurement

The new decoder reads each complete line once for field recognition and value
handling, with one bounded append for `data` and its separator. Measurements
below are medians from seven interleaved repetitions with the current compiler
kit `1af6fe6e6c1e`, shown as instructions/B and cycles/B. `old` is the source at
`68e1313e562`, `new` is this change, and `sse-core` is the pinned peer.

| row | AMD old/new/peer | Intel old/new/peer |
| --- | --- | --- |
| tokens-64 | 26.19/12.23 · 21.38/9.62 · 17.51/10.53 | 26.19/4.51 · 23.75/4.20 · 17.51/3.74 |
| tokens-1460 | 24.05/10.92 · 19.25/7.42 · 15.09/8.69 | 24.05/3.96 · 21.62/3.65 · 15.09/3.45 |
| tokens-16384 | 23.99/12.04 · 19.18/9.04 · 14.99/8.62 | 23.99/3.90 · 21.55/3.50 · 14.99/3.37 |
| fields-64 | 31.06/17.31 · 26.29/14.69 · 22.65/16.55 | 31.06/6.45 · 27.54/5.77 · 22.65/6.54 |
| fields-1460 | 27.71/14.56 · 22.95/12.04 · 20.10/13.04 | 27.71/5.05 · 24.19/4.43 · 20.10/5.53 |
| html-1024 | 7.81/3.99 · 6.42/3.05 · 3.93/2.39 | 7.81/1.53 · 6.99/1.44 · 3.94/1.04 |
| html-8192 | 7.55/3.84 · 6.16/2.87 · 3.77/2.23 | 7.55/1.39 · 6.72/1.30 · 3.79/0.96 |
| unicode-512 | 45.88/28.50 · 43.05/25.46 · 25.32/19.96 | 45.88/16.88 · 41.69/16.16 · 25.32/12.85 |
| comments-crlf-64 | 10.83/5.05 · 10.87/4.80 · 5.96/2.90 | 10.83/3.07 · 10.87/2.04 · 5.96/1.45 |
| long-1460 | 0.99/0.70 · 0.99/0.73 · 0.94/0.58 | 0.99/0.33 · 0.99/0.33 · 0.94/0.22 |

The empty-decoder harness stayed below 15% of timed cycles on every row on
both processors. The encoder rows are unchanged except for the shared source
build and remain Hirsel-only.
