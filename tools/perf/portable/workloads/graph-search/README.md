# A* and bidirectional search

Run `bash hirsel-perf/run --rows graph-search` in the unpacked bundle. Each row
runs one search of [`hirsel.ai/graph`](https://github.com/hirsel-lang/graph) and
the same search in single-threaded C++ on the same graph and queries. For
example, `graph-search/large-road-astar` selects A* on the large road network.

## Fixtures

`prepare.cc` takes a kind, a side, a number of queries and an output path. Its
Mersenne Twister has seed 27491095.

| Row | Graph | Queries |
|---|---|---|
| `chain` | 1024 vertices, each with arcs to the next three. Single steps are cheapest. | 16, from the first eighth to the last |
| `small-grid`, `large-grid` | Cells of a 64 by 64 or 1024 by 1024 map, each joined to its four neighbours. A tenth of the cells and random walls are closed. Entering a cell costs 1, 2, 3 or 5, which depends on the terrain of its 8 by 8 patch. | 64 or 16, between any connected cells |
| `small-road`, `large-road` | Crossings near the points of a 64 by 64 or 512 by 512 lattice. Every fourth line is a main road and every sixteenth a highway. Other streets lack 38 of 100 segments. Weights are travel times. | 64 or 16, between any connected crossings |

A* estimates the rest on the chain and the grids by Manhattan distance, which
both sides compute. On roads it reads a table for each query with the
straight-line distance at the highest speed, rounded down.

Files hold unsigned 32-bit words: vertex count, whether arcs lead both ways,
width of the grid or 0, numbers of edges and queries, the edges in random order,
then source, target and cost of each query, and the tables. The costs come from
a textbook implementation of Dijkstra's algorithm in `prepare.cc`.

## Work and checks

One unit is one query. The window includes the search and its path. The graph,
its reverse and the scratch space are made once, outside the window.

Before the window each side answers every query, compares the cost with the one
in the file and adds up the arcs of the path. The digest covers all costs and
paths, so both sides must return the same vertices. In the window, each round
compares a sum over the cost, length and middle vertex of every answer with that
of the checked answers.

Setup compares the digests of both sides on every graph, then changes one cost
and requires that both sides refuse the file.

## Native side

`peer.cc` has compressed rows, one 32-byte node for each vertex and search
direction, and space that is made once. Like the package, it holds later
vertices in lists by the highest base-64 digit that differs from the least key.
A* orders the vertices of the least sum in a four-way heap. Bidirectional search
stops when both levels and the least weight exceed the best path. Both break
ties as the package does. The estimates of these inputs are consistent, and the
native A* requires it. It is built by G++ with `-std=c++20 -O3` for baseline
x86-64 and has no other dependency.
