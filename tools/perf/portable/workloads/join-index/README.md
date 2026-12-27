# `join-index` — Out-of-L3 Hash Join + Ordered Index / LSM-BTree

Adversarial peer workload designed for `$wholehog` optimization mining (`hirsel-perf mine`). Every full-scale row maintains a live working set well above a 36 MiB L3 cache (~170–318 MiB RSS) so pointer chasing, TLB pressure, allocation/ownership traffic, and cache misses are genuine while keeping single-iteration runtimes crisp for repeated profiling.

## Codegen-vs-Algorithm Split

| Row | Tier | Working Set | What It Isolates |
|---|---|---|---|
| `hash-join-std` | `hash-join` | ~234–318 MiB | Standard-library hash join (`Map[u64, u32]` in Hirsel vs `std::collections::HashMap` hashbrown SwissTable in Rust vs 16-lane SSE2 SwissTable in C) over 2,097,152 build rows + 262,144 deletes + 262,144 reinserts + 2,097,152 probes with duplicate bucket chains and 32-byte payloads. Exposes stdlib `Map` overhead. |
| `hash-join-swar` | `hash-join` | ~234–255 MiB | Exact same inputs, bucket chains, and checksums as `hash-join-std`, but Hirsel, Rust, and C all implement the identical 16-lane `Simd[u8, 16]` / SSE2 open-addressed SwissTable with tombstones and growth. Isolates compiler codegen from data-structure design. |
| `ordered-index-l3` | `ordered-index` | ~172–214 MiB | Long-lived mutable ordered map (`std.omap.OMap` in Hirsel vs `std::collections::BTreeMap` in Rust vs split-node fanout-32 B+Tree in C) across 1,048,576 inserts, 524,288 point lookups (75% hit / 25% miss), 262,144 updates, 262,144 deletes (node merges/redistribution), 131,072 reinserts, and 16,384 ordered range scans with 48-byte payloads. |
| `lsm-btree-l3` | `ordered-index` | ~213–227 MiB | Multi-level LSM-BTree (mutable ordered memtable + L0/L1/L2 sorted runs with 64-entry fence pointers, explicit tombstones, k-way merge compaction, and final tombstone-dropping compaction) across 1,179,648 puts, 393,216 tombstone deletes, 393,216 point lookups, and 12,288 multi-level merge range scans. |

## Determinism & Parity Oracle

Every peer generates the identical deterministic SplitMix64 input stream before opening the `perf_window` FIFO (`--perf-fifo <ctl> <ack>`), runs only the timed kernel inside the counter window, and prints exact operation counts plus a 64-bit FNV/SplitMix digest and a SHA-256 over the canonical summary record.

`setup` builds all three peers offline (`hirsel`, `rustc -O`, `gcc -O3`) and hard-fails if any peer disagrees on `smoke` digests across all four modes. Every measured row pins both `checks.same` across engines and `checks.expect` against the canonical full-scale digests.
