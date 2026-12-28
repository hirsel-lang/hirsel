# nav-field peer provenance

The peer is a self-contained C++20 implementation using the standard-library
binary heap (`std::priority_queue`) and reverse-graph Dijkstra. It has no
third-party dependency and is compiled directly from `peer.cpp` in setup, so
it is fully offline. Its independent implementation computes all distances
from the target and then chooses the lowest-ID next hop among equal-cost arcs.
The topology, edit stream, query vertices and SplitMix64 oracle are shared as
plain input contract with the Hirsel workload. No Hirsel source is included in
the peer.
