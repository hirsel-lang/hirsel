# Allocator churn

Measures the allocate, grow and free paths of a Hirsel program with many owned
buffers live, beside the same operations in C over
[mimalloc v3.1.5](https://github.com/microsoft/mimalloc/tree/dfa50c37d951128b1e77167dd9291081aa88eea4).
Hirsel does not use mimalloc. mimalloc is not vendored, so this is not a row of
the portable bundle and has no `workload.json`. Clone the pinned commit outside
the checkout and pass its path:

```bash
make -C tools/perf/portable/workloads/allocator-churn MIMALLOC=/tmp/ref-mimalloc
```

Everything is built in `OUT`, by default `~/.cache/hirsel-scratch/allocator-churn`.

## Input

`model trace CAP OUT` writes 10,000,000 operations for at most `CAP` live
blocks: 256, 4096 or 65536. They come from SplitMix64 with seed `0xdeadbeef`.
Sizes are 0, 1, 7, 16, 64, 256, 4096 and 65536 bytes, and one operation in five
resizes a live block. `trace.sha256` holds the digests. The worst cases are
16 MiB, 256 MiB and 4 GiB live. The traces reach 3,966,893, 40,965,642 and
591,380,591 bytes.

An operation is a little-endian `u32`: kind in bits 0–1 (allocate, resize,
free), size class in bits 2–4, slot above.

## Check

`TOUCH` limits how many bytes of a block are written: 65536 writes all of it, 8
only its start. Each program writes one 24-byte record per operation: live
bytes, live blocks, size and a digest of the block. `model expect` computes them
from byte runs without allocating any block. All files must be equal.

```bash
cd ~/.cache/hirsel-scratch/allocator-churn
./model expect trace-256 256 65536 model.seen
./peer trace-256 256 malloc 65536 check malloc.seen
./peer trace-256 256 calloc 65536 check calloc.seen
./churn trace-256 256 65536 check churn.seen
sha256sum *.seen
```

## Time

Both programs load the trace first and time only the operations and their
writes. Given `perf.ctl` and `perf.ack` FIFOs they count only that window. Pin
all runs to one core and alternate them.

```bash
mkfifo perf.ctl perf.ack
perf stat -D -1 --control fifo:perf.ctl,perf.ack -e cycles,instructions \
    taskset -c 8 ./churn trace-256 256 65536 time .
perf stat -D -1 --control fifo:perf.ctl,perf.ack -e cycles,instructions \
    taskset -c 8 ./peer trace-256 256 malloc 65536 time perf.ctl perf.ack
```

A Hirsel list never exposes unwritten storage, so `malloc` is the closer peer
and `calloc` shows the cost of zeroed blocks. With `TOUCH` 8, `mi_realloc`
copies the whole old block and Hirsel only its 8 written bytes, so compare
resizes at 65536.
