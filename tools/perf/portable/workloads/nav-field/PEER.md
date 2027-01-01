# nav-field peer provenance

The peer is a self-contained C++20 implementation using the standard-library
binary heap (`std::priority_queue`) and reverse-graph Dijkstra. It has no
third-party dependency and is compiled directly from `peer.cpp` in setup, so
it is fully offline. Its independent implementation computes all distances
from the target and then chooses the lowest-ID next hop among equal-cost arcs.
The topology, edit stream, query vertices and SplitMix64 oracle are shared as
plain input contract with the Hirsel workload. No Hirsel source is included in
the peer.

Epoch 3 rebuilds both directions in flat compressed sparse rows. The old
peer created a growing vector for every vertex in each direction on every
rebuild. The new one counts each row's edges and fills one flat array per
direction in input order. The priority queue, distance relaxation and
separate pass for choosing next hops are unchanged.

## Incremental Rust control

Epoch 4 adds a separate incremental engine. Rust 1.99 compiles `peer.rs`
offline using the standard library, optimization level 3 and one codegen
unit. Its binary heap builds the initial field on flat forward and reverse
rows. All edits affect edges in the initial graph, so a deleted edge can keep
its slot with a zero cost marker. A cost decrease seeds a new shortest path.
When a selected path becomes more expensive, the peer invalidates its
dependent subtree and settles it again from the surviving boundary. It uses
the lowest neighbor ID on a tie.

Each edit digests the distances and next hops at every vertex before the final
query pass. Setup checks both external engines against both Hirsel modes on
empty edit streams, repeated removals and insertions, and ordinary updates.
A one-unit perturbation of either external checksum must fail the comparison.
The Rust control compares updates with updates. The C++ control still measures
a complete rebuild. Work counters describe the actual searches, which can
differ even when every answer is identical.
