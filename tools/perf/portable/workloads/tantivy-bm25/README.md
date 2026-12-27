# tantivy-bm25 portable workload

This workload checks the immutable `hirsel.ai/search` memory index against
Tantivy 0.27.0's pinned source revision. The checked-in fixture is a small
sample. The full 210-document site corpus and its 160 frozen queries remain in
the lane receipts because portable workload archives keep large corpora out of
the repository.

The setup uses `package/search.hpkg`, built from search commit
`300c4f7d79f87edc8b844a9888062e3e6746df35`, then builds the Hirsel driver from
that exact archive. Query output includes the complete result digest and each
query digest. Ratios count only after the two engines' digest fields agree.
