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

## Nearest search at `29d1955e`

The search shifts four strictly farther hits at a time, down from eight.
That cuts the scalar tail to at most three hits when distances differ.
Hits at the same distance still compare individually in id order.

The table reports time, instruction and cycle ratios against `4452ad69`.
Each number is the median of five interleaved candidate/baseline ratios
after one warmup pair. The two unmodified radius searches and the
single-neighbor specialization serve as controls.

| Search | Passes | Time | Instructions | Cycles |
|---|---:|---:|---:|---:|
| Plane 16k nearest 1 | 200 | 1.0012× | 1.0000× | 1.0013× |
| Space 16k nearest 4 | 60 | 1.0054× | 0.9844× | 1.0058× |
| Plane 262k nearest 16 | 40 | 1.0026× | 0.9080× | 1.0024× |
| Space 262k nearest 64 | 8 | 0.9306× | 0.8421× | 0.9306× |
| Plane 262k within 1 | 40 | 0.9981× | 1.0000× | 0.9981× |
| Space 262k within 1 | 20 | 0.9988× | 1.0000× | 0.9991× |

Both executables used Hirsel `243a7f4e4a1d`, x86-64-v3 release builds,
ASLR disabled and the same quiet Core i9-13900 P-core. All 72 timed
processes reported 100% P-core coverage and `cpu_atom` as `<not counted>`.
The six-cloud oracle matched nanoflann on all six searches per cloud.
