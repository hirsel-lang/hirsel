# SparseSet and HiBitSet miner

This portable workload is a public-reference collection miner. Its first phase
churns `std.sparse_set.SparseSet[u64]`, scans packed dense values periodically,
and probes scattered integer keys. Its second phase builds three wide-space
`std.hi_bitset.HiBitSet` values and repeatedly walks `next_set` plus
`next_common_3`, crossing empty 4K and 256K hierarchy spans.

The manifest uses the portable runner's perf window. Reported instruction and
cycle metrics are measured counters, while `kernel_ns` is the workload's
monotonic-clock interval.
