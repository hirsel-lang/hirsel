# Spatial index

Run `bash hirsel-perf/run --rows spatial-rtree` in a Linux x86-64 bundle with G++, GNU Make and AVX2.
Each row runs on one thread. The driver uses `hirsel.ai/spatial_rtree` at the content root in
[its manifest](hirsel/hirsel.hdata).

A row is named by its points and its search: `plane` has two axes and `space` three, `16k` and
`262k` are 16,384 and 262,144 points, `nearest-K` finds the K nearest points in order, and `within`
finds every point inside a radius. A unit is one of 4,096 queries. Making the points, building the
index and one warming pass are outside the clock and the counters.

## Peer

The peer is [nanoflann](https://github.com/jlblancoc/nanoflann/tree/ebba9ff1d0f1ee2b6899e4319c65d20a7745c04d),
unmodified, under the [BSD licence](third_party/nanoflann/COPYING). It is built with G++
`-O3 -DNDEBUG -march=x86-64-v3 -ffp-contract=off`, so both engines round every distance alike.

## Input

Both engines draw the points and queries from SplitMix64. One point in sixteen repeats an earlier
one, one lies on a grid and one on an edge of the unit square or cube. Some queries lie on a point,
some on the grid and some outside.

## Oracle

Setup compares the coordinates and every ranked answer, ids and exact distances, of both engines for
six point sets and six searches. Up to 16,384 points the answers are also compared with measuring
every point. In a row, each pass must repeat the sum of the first.
