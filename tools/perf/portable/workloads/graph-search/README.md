# Graph search

`graph-search` measures the real `hirsel.ai/graph@1` A* and bidirectional search
implementations on the same weighted directed graph. A separate textbook
Dijkstra implementation computes the expected shortest-path cost. The C++20
peer repeats both searches with `std::priority_queue` and its own Dijkstra
oracle.

The graph is a directed chain with longer skip arcs. Every arc is real input to
the graph package, and the chain has a unique cheapest route. Setup compares
the cost, route validity, path length, oracle token and negative-oracle
rejection for every mode. A perturbed token must be rejected before any row is
eligible for measurement.
