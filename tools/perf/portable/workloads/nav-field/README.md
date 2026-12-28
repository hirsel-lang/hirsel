# Navigation field

`nav-field` measures a deterministic navigation field with a full rebuild arm beside an
incremental repair arm. The matrix contains 4,096, 16,384, 65,536 and 262,144 nodes, 1, 16, 256
and 4,096 edits, and 1, 16, 64 and 254 queries. Each edit/query combination has its own retained
node-size curve, so a crossover cannot discard a slower size.

Rows report settled vertices, scanned arcs, rebuilt rows, the nearest-rank p100 of the per-query
step series, peak RSS and the normal wall and hardware counters. The two arms must agree on the
input identity and oracle checksum. The incremental arm records the public `hirsel.ai/graph`
reference revision, contract, matrix, update/query mix and oracle-equality rule in the manifest.

`field.hirsel` is the local deterministic implementation surface. It has the same `run` contract
as the `field.hirsel` module planned for the public graph package, so replacing that source after
the package lands does not change the workload or its checks.
