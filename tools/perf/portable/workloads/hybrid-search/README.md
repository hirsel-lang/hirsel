# Hybrid search

Each of 16 queries runs BM25 and exact 384-dimensional vector search over
512 documents. Hirsel calls `hybrid.query` in one Store read transaction per
query. The native peer uses a single in-memory Tantivy segment and an exact
USearch scan. Both combine the top 100 from each leg with equal weights and
reciprocal rank constant 60, breaking ties by document key.

The [shared generator](../../ann/hirsel/ann.hirsel) uses the same eight centres
as [vector-ann](../vector-ann/README.md). Document `i` contains 16 tokens.
Its topic is `i % 4`, its topic frequency is `1 + (i / 4) % 16` and the
remaining tokens are `other`. Constant lengths make BM25 order predictable
from frequency and key. The reference ranks vectors by exhaustive squared
L2 and compares the fused scores by integer cross products.

Five alternating rounds time retrieval and fusion. Index creation and
reference calculation happen outside the counter window. Both engines must
recover all 160 expected hits and match the pinned digest of ordered
document keys and both one-based ranks, with zero for a missing leg.
The profiler repeats the batch as described in the vector workload.

`package/hybrid.hpkg` packs `hirsel-lang/search`'s hybrid module from
`6edbdf1577c5d26483fa45d52eb757a2f5262dd7`. Its closure supplies all three
imports, including the same [search](../tantivy-bm25/README.md) and
[vector](../vector-ann/README.md) packages as the individual workloads.
The native peer uses the same Tantivy revision and locked dependencies as
`tantivy-bm25`. An initial offline peer build needs those sources in the
host's Cargo cache. Later setups reuse the compiled peer.
