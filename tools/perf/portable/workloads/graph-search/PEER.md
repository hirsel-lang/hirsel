# Peer provenance

`peer.cpp` is a self-contained C++20 implementation using `std::priority_queue`.
It computes a separate textbook Dijkstra answer, then runs its own A* or
bidirectional search on the same generated graph. The source is pinned by the
landed workload revision and is built offline with no third-party dependency.
