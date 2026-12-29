# Yamux Stream Multiplexing Workload

Compares `hirsel.ai/p2p` (`p2p.yamux`) against pinned `rust-yamux 0.14.1` (`6610cff7b3fe81aeb4fda9fa96d7ac4b3b2dbaf8`, MIT/Apache-2.0) across 12 equal-work rows on `x86-64-v3`:

- **Headers (`headers`)**: Decode and encode 131,072 Yamux v0 12-byte headers using each library's own header coder (`p2p.yamux.decode_header` / `encode_header` -> `Inline[u8, 12]` vs `rust-yamux` `frame::header::{decode, encode}`).
- **Receive (`receive-16`, `receive-1024`, `receive-64k`, `receive-mtu`, `receive-large`, `receive-short`)**: Feed raw concatenated Yamux v0 wire traces (64 B..16 KiB bodies; waves of at most 256 unacknowledged opens) in transport chunks cutting headers and bodies (`17..4,096 B` varying for `receive-1024`, `65,536 B` for `receive-64k`/`receive-large`, `1,460 B` for `receive-16`/`receive-mtu`, `4,096 B` for `receive-short`). Hirsel borrows trace slices directly (`feed`); the peer's `AsyncRead` copies once straight from a borrowed trace slice cursor (`SliceReader`) without an extra pipe buffer. Both sides accept inbound streams, drain into a reused 16 KiB destination / `recv(_, 16384)`, and close/release finished streams.
- **Send (`send-16`, `send-1024`, `send-mtu`, `send-large`, `send-short`)**: Bidirectional in-memory loopback between two connections (sender and receiver) following one shared schedule (waves of at most 256 unacknowledged opens, ACKs pumped back, interleaved 64 B..16 KiB writes and closes) over `65,536 B` chunks (`1,460 B` for `send-mtu`), both sides going through a transport buffer.

## Equal-Work & Correctness Rules

- Pre-window validation runs one full pass outside the `perf` control window to verify every header byte and every reassembled per-stream payload byte against the corpus, and counts exact `frames_sent` and `frames_recv` emitted on the wire.
- Inside the timed window, both sides fold only cheap read-split-invariant output statistics (two little-endian word loads `u64` + `u32` on every 64th header for `headers`; per-stream byte count, first byte, last byte, and 4 KiB-stride byte samples for stream rows) and must agree identically on `/row`, `/units`, `/bytes`, and `/digest`.
- `carrier` mode measures the harness/carrier loop without Yamux framing so carrier overhead can be checked directly.
- Package tests in `hirsel/laws.hirsel` check hand-worked Yamux v0 specification byte vectors, header/body split boundaries at every offset, irregular trace protocol-error classes, split invariance, and deliberate fault detection.
