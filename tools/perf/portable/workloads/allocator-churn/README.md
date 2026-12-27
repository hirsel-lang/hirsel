# Allocator churn

Measures the allocate, grow and free paths of a Hirsel program with many owned
buffers live, beside the same operations in C over
[mimalloc v3.1.5](https://github.com/microsoft/mimalloc/tree/dfa50c37d951128b1e77167dd9291081aa88eea4).
Hirsel does not use mimalloc. `third_party/mimalloc` holds its library sources, unmodified and
without the files for other systems, under the [MIT licence](third_party/mimalloc/LICENSE). It is
built with GCC `-O3 -DNDEBUG -march=x86-64-v3 -DMI_OPTIMIZE=3`.

Run `bash hirsel-perf/run --rows allocator-churn` in a Linux x86-64 bundle with GCC and GNU Make.
The rows `live-256`, `live-4096` and `live-65536` are named by the most blocks alive at once. Each
runs on one thread. A unit is one operation. Reading the trace and startup are outside the clock
and the counters.

## Input

`model trace CAP OUT` writes 10,000,000 operations for at most `CAP` live
blocks: 256, 4096 or 65536. They come from SplitMix64 with seed `0xdeadbeef`.
Sizes are 0, 1, 7, 16, 64, 256, 4096 and 65536 bytes, and one operation in five
resizes a live block. `trace.sha256` holds the digests of the full
traces. A row runs the first 2,000,000 operations.

An operation is a little-endian `u32`: kind in bits 0–1 (allocate, resize,
free), size class in bits 2–4, slot above.

## Oracle

Setup compares the whole trace with its digest. Then each engine writes one 24-byte record per
operation: live bytes, live blocks, size and a digest of the block. `model expect` computes the same
records from byte runs without allocating any block. All three files must be equal.

## Reading the numbers

Every byte of a block is written when it is allocated or grown. A Hirsel list never exposes
unwritten storage, so the peer uses `mi_malloc`; `peer TRACE CAP calloc 65536 time` shows the cost
of zeroed blocks.
