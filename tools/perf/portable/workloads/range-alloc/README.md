# Delayed range retirement

Run `bash hirsel-perf/run --rows range-alloc/frames` in a Linux x86-64 bundle
with rustc 1.73 or newer, perf and GNU time.

Each engine makes 256 requests per frame for 1,024 frames. A ring holds three
batches. Frame `f` returns the complete batch from frame `f - 3` before making
its requests. Both programs use the PCG-DXSM stream seeded with (42, 17).

| Request | Weight | Bytes | Alignment |
|---|---:|---:|---:|
| Buffer | 60% | 1–8,192 | 256 |
| Staging | 30% | 16,385–131,072 | 4,096 |
| Texture | 10% | 65,537–1,048,576 | 65,536 |

The 96 MiB address space is virtual. Only the metadata and the outstanding
handles occupy storage. The Rust peer uses
[`std::collections::BTreeMap`](https://doc.rust-lang.org/std/collections/struct.BTreeMap.html)
to iterate gaps in address order and merge adjacent gaps on release. Both
engines take the first feasible aligned start and keep the exact length.
The workload checks a rolling digest of every allocated end, the final
available space and largest gap, and agreement on peak live bytes. Both
engines drain every batch and require a single full-size gap.

Fragmentation is `1 - largest_free / available`, measured just before the
drain and truncated to parts per million. One pair is one allocation and its
eventual release. Throughput covers the frame loop and drain, including
request generation, validation and two monotonic clock reads per allocation.
`p100_ns` is the longest individual allocation within one process, including
any preemption. The runner reports the median of five such maxima. Wall
time, user cycles, instructions and peak RSS cover whole processes.
