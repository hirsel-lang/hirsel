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
