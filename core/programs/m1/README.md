# M1 native milestone

The M1 corpus runner and its 61 golden output sets were retired because no CI
workflow or package law executed them. The package sources remain as workload
documentation and are checked by the package laws listed below. Each workload's
`DERIVATION.md` records its algorithm, hand checks, resource trace, capacity
boundary, and failure cases.

## Coverage after golden retirement

The M1 workload scenarios remain covered by package laws. Resource
acquire/release ordering and cleanup are exercised by `core/core/tests` resource
and region laws. Capacity limits and refusal cleanup are covered by `core/core/tests`
capacity laws. Error handling is covered by the corresponding `core/core/tests`
and `core/std/tests` I/O, JSON, filesystem, pipeline, and cancellation laws.
The M1 sources and derivations retain workload-specific algorithms and hand
checks without carrying unexecuted output snapshots.
