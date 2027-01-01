# nav-field

`nav-field` measures a real weighted directed navigation graph through
`hirsel.ai/graph@1` at revision `cfa21b2a27161dde7c452dd9edfaf33088be107b`.
Both arms start with `graph.field.from_edges`.
The incremental arm applies each edit with `graph.field.repair_one`. The rebuild arm calls
`graph.field.build` on the independently edited graph after every batch.

Each step records differences of the cumulative `graph.field.work` counters.
After every edit, each engine digests the distances and canonical next-hops of
its own field, then adds the final query answers. The incremental arm builds no
second graph or field. The rebuild arm and the C++ peer digest fields built
fresh from the edited graph, so the `/oracle` check across engines compares
every repair with a fresh build. The laws repeat that comparison, perturb the
digest and require the oracle to reject it.

`kernel_ns` includes the graph construction, every edit and the checksum of
every field after every edit. The checksum reads every vertex twice per step
and can dominate incremental runs. `updates_ns` sums separate monotonic
intervals around just the application of each edit, including the new field
construction for rebuilds. It excludes edit generation, the initial build,
work reporting, answer checks and final queries. Clock precision and calls
matter for rows with one cheap edit. Use larger batches to compare repairs.
All engines still validate the complete field on every step.
