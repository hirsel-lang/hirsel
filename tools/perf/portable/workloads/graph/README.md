# Graph algorithms

Run `bash hirsel-perf/run --rows graph` in the unpacked bundle. Each row runs one
operation of [`hirsel.ai/graph`](https://github.com/hirsel-lang/graph) and a
single-threaded C++ twin on the same edge lists. For example,
`graph/small-kron-dijkstra` selects shortest paths by weight.

## Fixtures

`prepare.cc` turns the vertex count, source and arcs written by the sparse
workload's [generator](../sparse/README.md#fixtures) into three shuffled edge
lists. Its Mersenne Twister has seed 27491095.

* `.undirected` has each pair of neighbours once.
* `.directed` keeps each arc with probability one half.
* `.dag` keeps the arcs that ascend in a random permutation of the vertices.

Weights run from 1 to 255. Small graphs have 1024 vertices, large ones 2097152.
Large graphs exceed the last-level cache. `tiny` holds 4096 independent
multigraphs of 1 to 16 vertices, with loops, parallel edges and weights from 0
to 3.

Files hold unsigned 32-bit words: the number of graphs, then for each one the
vertex count, source, three targets, edge count and the edges. The targets are
the last vertex found by a breadth-first search, a vertex it cannot reach (or
the last one found) and the last vertex settled by Dijkstra's algorithm.

## Work and checks

| Operation | Measured work | Edge list |
|---|---|---|
| `build` | Check endpoints, mirror edges and sort the rows by destination and weight | `.undirected` |
| `path` | Path with the fewest arcs to the last vertex found | `.undirected` |
| `reach` | Reachability of the vertex the search cannot reach, which visits every vertex it can | `.directed` |
| `dijkstra` | Least-cost path to the last vertex settled | `.undirected` |
| `scc` | Tarjan components, sinks first | `.directed` |
| `components` | Connected components, numbered by smallest vertex | `.undirected` |
| `topo` | Lexicographically least topological order | `.dag` |

One unit is one stored arc of the graph, even if a search stops early. An
undirected edge stores two arcs. The window includes the scratch space and the
result, but not parsing, checksums or output. Every operation except `build`
starts from a finished graph.

Setup compares the complete output of both programs byte for byte: vertex
counts, every row with destinations and weights, path costs and vertices, component
numbers and topological orders. Every sample checks the amount of work and a digest
of the same words in order.

## Native twin

`kernels.h` uses the package's algorithms and column widths, and refuses the same
sizes, endpoints and cost overflows. It is built by G++ with `-std=c++20 -O3` for
baseline x86-64 and has no other dependency. Like the package, it breaks ties by
vertex index and keeps the first predecessor in row order.
