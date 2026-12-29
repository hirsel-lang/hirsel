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

## Round 3 decoder measurement

The round-3 candidate uses one `line` scan for separators and ASCII classification.
ASCII values use one bounded append. Non-ASCII values retain the shared
`append_utf8_lossy_bytes` repair pass. Comment lines skip the event buffers, and
`dispatch` swaps the id buffer only when an id changed. There is one decoder and
one line routine. The source is 486 lines.

The table reports medians from seven interleaved repetitions. Each row uses the
old source at `68e1313e562`, the round-3 source, and the pinned `sse-core`
0.3.0 peer. Values are `instructions/B · cycles/B`. The candidate is one
`x86-64-v3` binary with SHA-256
`d694f6aa60691543e660d7a7498f20a893407c91d0c87c282bbcdb834166bfa0`, copied
unchanged to both boxes. The peer hash is
`f3b59f300f058fed2992fc354c45c9a8dd9e4820fb070e1dec603f14fc23d7c5`.

| row | AMD old/new/peer | Intel old/new/peer |
| --- | --- | --- |
| tokens-64 | 23.36/8.81 · 22.32/7.66 · 17.51/7.67 | 23.36/4.39 · 22.32/4.22 · 17.51/3.96 |
| tokens-1460 | 21.08/7.55 · 16.59/4.93 · 15.09/5.96 | 21.08/3.76 · 16.59/2.92 · 15.09/3.59 |
| tokens-16384 | 21.01/7.69 · 16.35/5.29 · 14.99/5.43 | 21.01/3.78 · 16.35/2.75 · 14.99/3.62 |
| fields-64 | 27.17/15.62 · 23.14/10.85 · 22.65/12.79 | 27.17/6.30 · 23.14/6.05 · 22.65/7.11 |
| fields-1460 | 23.79/12.58 · 16.88/7.16 · 20.10/11.49 | 23.79/4.90 · 16.88/3.42 · 20.10/5.81 |
| html-1024 | 6.81/2.83 · 4.37/1.42 · 3.93/1.63 | 6.81/1.53 · 4.37/0.97 · 3.94/1.15 |
| html-8192 | 6.56/2.67 · 4.00/1.33 · 3.77/1.55 | 6.56/1.38 · 4.00/0.82 · 3.79/1.03 |
| unicode-512 | 41.01/24.41 · 38.26/28.91 · 25.32/21.87 | 41.01/17.23 · 38.26/16.54 · 25.32/13.53 |
| comments-crlf-64 | 10.54/3.43 · 10.73/3.63 · 5.96/2.17 | 10.54/1.97 · 10.73/2.07 · 5.96/1.34 |
| long-1460 | 0.96/0.48 · 1.46/0.58 · 0.94/0.33 | 0.96/0.34 · 1.46/0.42 · 0.94/0.24 |

The empty-decoder harness was measured with the same chunk walk and fold. Its
median cycle share was 0.53% to 6.17% on AMD and 0.48% to 6.17% on Intel, below
the 15% limit.

## Round 3 hypotheses

- Combining ASCII classification with the separator scan and using a bounded
  append held. Removing that fast path raised `tokens-64` from 22.32 to 27.84
  instructions/B and `unicode-512` from 38.26 to 42.94.
- The shared UTF-8 repair pass was left unchanged. One-variable validation
  experiments did not beat the candidate, so the Unicode gap remains visible.
- Skipping comment buffering and guarding the id-buffer swap were retained.
  Their additional fixed-cost savings were below measurement noise.
- Direct long-line append and state variants were rejected. Every one-variable
  build was slower on `long-1460`. The candidate remains slower than round 2
  at 1.46 versus 0.96 instructions/B, while the peer is 0.94.

The differential oracle compared the pre-round-2 decoder with this decoder over
200,000 streams. It records events, callback states, errors and consumed counts,
last-event-id, retry state, and post-error progress. It includes 24 edge classes,
wide SIMD-lane input, split valid and invalid UTF-8, BOMs, near-miss field names,
missing colons, long lines, and small byte limits. Four planted mutations were
caught in `fault-skip_lf.log`, `fault-max_off_by_one.log`,
`fault-id_dispatch.log`, and `fault-ascii_half.log`.

The focused `sse_laws` and `b6_sse_chunk_splits_and_crlf` checks passed.
`compiler-project` passed with the compiler kit `0ded5303fa74`. The full std-test
package was not completed because its 300-second compile budget expired, and the
old `target/ci-check` binary still rejects an unrelated carried-source symbol.
