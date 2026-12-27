# Compact length-prefixed byte-buffer scan

Run `bash hirsel-perf/run --rows length-prefixed-scan` in a Linux x86-64 bundle with GCC, GNU Make
and AVX2. Each row runs on one thread with `perf_window` gating counters strictly around the scan
loop over 4,096 pre-built buffers.

- `valid-16`: valid 16-byte compact length-prefixed record buffers.
- `valid-64`: valid 64-byte compact length-prefixed record buffers (including 2-byte length headers).
- `truncated-16`: truncated 16-byte inputs covering immediate header overflow, mid-buffer payload
  truncation, late-buffer payload truncation and dangling 2-byte length headers (early rejection path).
- `mixed`: interleaved valid 16-byte, valid 64-byte and truncated 16-byte buffers.

## Peer

`peer.c` scans the same deterministic corpus in C17, built with
`gcc -O3 -DNDEBUG -march=x86-64-v3 -std=c17`.

## Oracle

Setup compares both engines in `check` mode against [`expected.txt`](expected.txt). Every measured
sample asserts identical `/buffers`, `/valid`, `/truncated`, `/records` and `/digest` across Hirsel
and C and pins the expected values. The laws in [`hirsel/laws.hirsel`](hirsel/laws.hirsel) check
valid scans, all four truncation variants and hand-crafted edge cases.
