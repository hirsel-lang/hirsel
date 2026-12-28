# SparseSet and HiBitSet miner

This portable workload is a public-reference collection miner. Its first phase
churns `std.sparse_set.SparseSet[u64]`, scans packed dense values periodically,
and probes scattered integer keys. Its second phase builds three wide-space
`std.hi_bitset.HiBitSet` values and repeatedly walks `next_set` plus
`next_common_3`, crossing empty 4K and 256K hierarchy spans.

The manifest uses the portable runner's perf window. Reported instruction and
cycle metrics are measured counters, while `kernel_ns` is the workload's
monotonic-clock interval.

## Public peer and oracle

The competitive peer is EnTT `v3.15.0` at commit
`d4014c74dc3793aba95ae354d6e23a026c2796db` from
https://github.com/skypjack/entt, under the MIT license in
[`third_party/entt/LICENSE`](third_party/entt/LICENSE). The single-header source is vendored at
[`third_party/entt/entt.hpp`](third_party/entt/entt.hpp) and compiled offline with `g++`.
It runs the same deterministic churn and wide-space intersection. The setup oracle compares
`/units`, `/dense`, `/common`, and `/checksum` before timing. It also runs a deliberately
perturbed peer answer and requires that comparison to fail.
