# Allocator stress

Measures how Hirsel allocates, hands over and frees small owned blocks on one and four cores,
beside the same work in C and Rust. Both peers use glibc's allocator. They are built with GCC
`-O3 -march=x86-64-v3 -pthread` and Rust 1.99.0 `-C opt-level=3 -C target-cpu=x86-64-v3`.

Run `bash hirsel-perf/run --rows alloc-stress` in a Linux x86-64 bundle with GCC, GNU Make, Rust
1.99.0 and four available physical cores. A row is named by its workload and its number of threads.

## Workloads

These do a fixed amount of work modelled on four
[mimalloc-bench programs](https://github.com/daanx/mimalloc-bench/tree/79054440fe3de71e812dd53fbdae2d294cc96c67/bench).
Their results do not compare with those of the originals.

| Workload | Each thread |
|---|---|
| `alloc-test` | Fills or empties one of 10,000 slots 1,048,576 times. Four operations in five fall on 2,000 of the slots. Blocks hold 8 to 4,095 bytes |
| `larson` | Replaces a random one of 5,000 blocks 1,048,576 times, with 8 to 999 bytes |
| `xmalloc` | Hands over 1,048,576 blocks of 64 bytes in batches of 64. With four threads, two allocate and two free, over queues of four batches. One thread frees its own |
| `cache-scratch` | Frees a block its parent allocated, then allocates 16,384 blocks of 16 bytes and writes each 4,096 times |

A unit is one slot update, replacement or block, and one byte write in `cache-scratch`. The clock and
the counters include starting and joining the threads.

## Oracle

The digest sums, over every block freed, its length × 65,536, its first byte × 256 and its last
byte. It does not depend on the order in which threads finish. Setup compares the digests of C, Rust
and Hirsel for each workload on 1, 4, 8 and 16 threads, and each measured row compares them again.
The laws check every byte of live and handed-over blocks.

## Reading the numbers

`cache-scratch` barely allocates. It shows false sharing between small blocks of different threads.
`xmalloc` on four threads also measures the queue: a Hirsel connection, a mutex with two conditions
in C, and `sync_channel` in Rust.
