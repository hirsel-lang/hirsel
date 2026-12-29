# Masked occlusion

Run `bash hirsel-perf/run --rows masked-occlusion` in a Linux x86-64 bundle with G++, GNU Make,
AVX2 and FMA. Select one row with e.g. `--rows masked-occlusion/boxes-frame`. Each runs on one
thread. The driver uses the `occlusion` module of
[hirsel.ai/spatial](https://github.com/hirsel-lang/spatial/tree/072ea0ee84e172d9504f469935b27b13a5644498)
at the content root in [its manifest](hirsel/hirsel.hdata).

Each frame clears a 1920 × 1080 depth buffer, draws occluder triangles into it, and asks whether
rectangles at a given depth are hidden. Queries are interleaved with the draws in a fixed order.

| Row | Unit | Input |
| --- | --- | --- |
| `recorded-frame` | One submitted triangle, with the clears and queries | One recorded frame, five draws |
| `recorded-query` | One query against the finished buffer | The same queries |
| `boxes-frame` | One submitted triangle, with the clears and queries | Eight generated frames of solid boxes |
| `boxes-query` | One query against each frame's finished buffer | The same queries |

Loading the input, allocating the buffers and comparing the answers are outside the clock and perf
FIFO window. For the query rows, so is drawing.

## Peer

The peer is Intel's [Masked Occlusion Culling](https://github.com/GameTechDev/MaskedOcclusionCulling/tree/1fd7974456cffa481a1a534328a1d02523d19ce8),
of which `third_party/moc` holds the files its SSE4.1 and AVX2 builds need, unmodified, under the
[Apache License 2.0](third_party/moc/license.txt). [peer.cpp](peer.cpp) calls `ClearBuffer`,
`RenderTriangles` and `TestRect`. Upstream's own recording player leaves out the queries.

The rows time the AVX2 build, with `-O3 -mavx2 -mfma` and upstream's default `QUICK_MASK` and
`PRECISE_COVERAGE`. `-fno-strict-aliasing` is added because the source reads vectors through other
types, and GCC 15 otherwise compiles it wrongly.

Hirsel targets `x86-64-v3` for the comparison, so both hold eight lanes in a vector and use fused
multiply-add.

## Answers

Setup writes the AVX2 build's answer to every query. Each engine compares all of its answers with
them after the clock stops, and one difference fails the sample. The peer's own SSE4.1 build
answers some queries differently, because it rounds between multiply and add. `peer compare CORPUS`
lists them.

Setup also draws each frame with a plain rasterizer that keeps a binary64 depth for every pixel and
shares no code with either engine. `peer safety` fails if a rectangle answered as hidden covers a
pixel that this rasterizer leaves open. It widens triangles by a hundredth of a pixel, since the
peer snaps vertices to a finer grid than that.

## Input

[recorded.scene](recorded.scene) holds the first five draws of `OcclusionCulling_0.mocrec` from the
revision above, under the same licence. `peer record` converts recordings. The boxes come from
integers in `peer.cpp`: columns of ground and thin walls, some of which disappear between frames,
seen by a moving camera that some boxes cross.

`peer grid` adds the queries: a grid of small, wide and flat rectangles at a far depth, at twice and
half the depth in the buffer, at that depth, and one step to either side of it. The box frames also
ask for every box in view.
