# SSE event stream

This workload exercises the public `std.sse` decoder and encoder-facing event
format against two Rust decoders. `eventsource-stream` 0.2.3 is the historical
peer and `sse-core` 0.3.0 is the main yardstick. The latter is a zero-I/O state
machine that consumes `bytes::Buf` chunks directly. The former owns three
`String`s per emitted event and drives a `futures_core::Stream` with an
always-ready borrowed-slice stream and a no-op waker.

The corpus is generated in both drivers from SplitMix64 seed `0x53534531`.
Rows cover token events in 64, 1,460 and 16 KiB chunks, field-rich events,
multiline HTML, mixed UTF-8 scalar widths, CRLF comments and one 64 KiB data
line in 1,460-byte chunks. Wire and event-log SHA-256 values are calculated
outside the timed window. During timing each program folds event count, byte
length, first and last data bytes and a small length fold. No output hash is
inside the window.

The decoder comparison follows WHATWG HTML, “Interpreting an event stream”.
`retry` accepts ASCII digits only, IDs containing NUL are ignored, a CR at a
chunk edge consumes a following LF, and unfinished events are discarded by
`finish`. The workload's law has a hand-derived two-line event answer. Setup
compares every row's logical fields across Hirsel, `sse-core` and
`eventsource-stream` before any timing run.

Peer revisions and builds are pinned by `Cargo.lock`. Rust uses edition 2021,
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3` through
Cargo and `RUSTFLAGS`. Hirsel uses the release `x86-64-v3` build from the
portable runner.
