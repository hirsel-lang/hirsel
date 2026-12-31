# Fixed-layout trading and settlement benchmark

This workload adapts the `atomic` specification from
[`modern-systems-benchmark`](https://github.com/mazshakibaii/modern-systems-benchmark)
at pinned revision `5edbfc33b3a870807c45bbb24de893d303fda365` (main,
2026-12-31). The upstream repository is MIT licensed. Its `atomic` spec fixes
algorithm, array layout, message generation, matching, settlement, and hashes.

The Hirsel implementation keeps the independent order-book and ledger oracle in
`hirsel/main.hirsel`. `peer.cpp` is a separately built C++ peer derived from the
specification. The workload must compare exact output hashes, accepted/rejected
counts, fills, fees, ledger/book checksums, and message work count before timing.
The laws include deterministic generation and a negative perturbation check. The
separate `parse` candidate from upstream is intentionally not included yet so it
can share a future fixed-width message/hash helper without duplicating this
suite's oracle.
