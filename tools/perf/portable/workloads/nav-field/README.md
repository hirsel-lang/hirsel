# nav-field

`nav-field` measures a real weighted directed navigation graph through
`hirsel.ai/graph@1` at revision `268f08359e95a33a3ba3726238d492ec4e0555a7`.
The incremental arm applies `graph.field.repair` edits. The rebuild arm calls
`graph.field.build` on the independently edited graph after every batch.

Each step records differences of the cumulative `graph.field.work` counters.
After every edit, distances and canonical next-hops are compared vertex by
vertex with a fresh field. Query answers are included in the oracle digest.
The laws also perturb the digest and require the oracle to reject it.
