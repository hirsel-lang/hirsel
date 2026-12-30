# nav-field

`nav-field` measures a real weighted directed navigation graph through
`hirsel.ai/graph@1` at revision `db357d7714babaac3b600b4e088c09651891fb72`.
The incremental arm applies `graph.field.repair` edits. The rebuild arm calls
`graph.field.build` on the independently edited graph after every batch.

Each step records differences of the cumulative `graph.field.work` counters.
After every edit, each engine digests the distances and canonical next-hops of
its own field, then adds the final query answers. The incremental arm builds no
second graph or field. The rebuild arm and the C++ peer digest fields built
fresh from the edited graph, so the `/oracle` check across engines compares
every repair with a fresh build. The laws repeat that comparison, perturb the
digest and require the oracle to reject it.
