# Mesh vertex order

Run `bash hirsel-perf/run --rows mesh-fetch` in the unpacked x86-64 Linux bundle.
G++, GNU Make and coreutils are required, and the processor needs AVX2 for the
peer. The driver uses
[mesh](https://github.com/hirsel-lang/mesh/tree/2ff9f45715981c2c495021cfd67d8570d640fb8a)
at the root in its manifest. The peer is
[meshoptimizer](https://github.com/zeux/meshoptimizer/tree/67a14bf4845963b35b67f857234ab3baf62260d9)
under its [license](third_party/meshoptimizer/LICENSE.md), built with G++
`-O3 -DNDEBUG -march=x86-64-v3`. Hirsel targets `x86-64-v3` for the measured row. It also
picks AVX2 at run time inside its byte copy, so the earlier baseline build remains documented as a
separate baseline result rather than being hidden.

`dedup` rows merge equal 32-byte vertices, rewrite the indices and copy the kept
vertices. The peer calls `generateVertexRemap`, `remapVertexBuffer` and
`remapIndexBuffer` for each draw. `fetch` rows put the vertices of a welded mesh in
first-use order, against `optimizeVertexFetch`. Both programs allocate and free the
outputs and all scratch memory in every pass, use one thread and leave the input
unchanged. Rows ending in `u16` use 16-bit indices on both sides, the others 32-bit.
The peer has 16-bit templates that widen the indices first. Hirsel also checks that
draws do not overlap, that indices are in range and that new ones fit.

`corpus.cpp` writes the inputs, and `corpus.sha256` pins them:

| Mesh | Contents |
|---|---|
| `seams` | One draw with material and texture seams, repeated vertices, vertices no index names, both zeros and NaNs with different payloads |
| `catalog` | 48 such draws in one buffer, with indices counted from the first vertex of each draw |
| `large` | One draw, larger than the last-level cache |

Setup compares every output byte with the peer's, then `check.cpp` reads each result
against the input alone: the bytes of every corner in triangle order, first-use order,
draw ranges, bounds, 16-bit limits and, after `dedup`, that no vertex is left twice.
Each measured run also compares a hash of all output bytes.

To measure an OBJ model, run the following in the setup directory.

```bash
./corpus obj /path/model.obj model
./peer model.dedup dedup 32 1000
./hirsel model.dedup dedup 32 1000
```

`corpus` turns polygons into fans and writes `model.dedup` with one vertex for each
corner and `model.fetch` with welded vertices and triangles in vertex-cache order.
