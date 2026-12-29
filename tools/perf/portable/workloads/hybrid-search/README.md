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
`579b7526533e3092af85aeec9d5164b5e095229e`. The archive contains the same search
package as [tantivy-bm25](../tantivy-bm25/README.md) and `hirsel-lang/vector`
1.0.6 at `432310161aaf7f5612cab50d5cfabefb009b6a0c`.
[vector-ann](../vector-ann/README.md) pins vector separately.
The native peer uses the same Tantivy revision and locked dependencies as
`tantivy-bm25`. An initial offline peer build needs those sources in the
host's Cargo cache. Later setups reuse the compiled peer.

From `config_epoch` 2 onward, both sides target `x86-64-v3`, and the Hirsel
driver prebuilds the four query strings outside the timed window and moves the
query result out of `store.Seen` without cloning it.

## What the peer does not do

The peer is a minimal in-memory baseline rather than a transactional index:

- **No Store read transaction or snapshot:** Hirsel opens a `store.look` read
  transaction per query, checks live-tail visibility, reads generation headers,
  and scans encoded vector entries from the Store B-tree. The peer holds one
  frozen in-memory Tantivy segment and one in-memory USearch view directly.
- **No per-query tokenization or key decoding:** the peer prebuilds four
  Tantivy `TermQuery` objects before timing and returns raw segment `doc_id`
  values directly (`segment_ord == 0`) with no deletion/visibility filter or
  primary-key decoding.
- **Fixed dense fusion table and 64-bit cross-products:** the peer fuses ranks
  into a fixed 512-entry stack array indexed by dense `doc_id` and compares
  scores with unchecked 64-bit multiplication. `hybrid.query` supports general
  encoded keys via a hash map and exact arbitrary-precision fraction comparison
  when 128-bit products would overflow.
