# PNG filters and codec

Run `bash hirsel-perf/run --rows png_simd_filter_codec` from the portable
bundle. Select a single operation with, for example,
`--rows png_simd_filter_codec/unfilter-average`. For the complete oracle
alone, run from the source checkout with a release kit and an empty output
directory.

```bash
w=$PWD/tools/perf/portable/workloads/png_simd_filter_codec
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

## Source pins

[image_core 2.0.0](https://github.com/hirsel-lang/codecs/tree/a52c7d227152529f6d2617bf583dc38a1a60006c/image_core)
provides the PNG parser, reconstruction, adaptive scoring and encoder.
The nested [workspace](hirsel.hdata) pins a different image_core root from
the JPEG workload. The unmodified package root at this revision is
`d4f09d9d62554a32f604bc9621f23f2a2933559c1c1bdf245acd7a87cc9e8069`.
To reproduce the [archive](package/image_core.hpkg), start with that full
codecs tree and its lock. Copy [rows.hirsel](package/rows.hirsel) to
`image_core/` and insert `("rows.hirsel", "image"),` immediately after
the png_simd source in `image_core/hirsel.hdata`. Run
`hirsel pack image_core --frozen -o image_core.hpkg` from the codecs root.
The resulting root is
`5fe698a52c6a892a16f6b2d8090e8fc5ec2c933e88a10f75585b51fc8108363e`.
Those two public wrappers call the private production row routines directly.
The codec files are unchanged. See the [license](package/LICENSE) and
[upstream notices](https://github.com/hirsel-lang/codecs/blob/a52c7d227152529f6d2617bf583dc38a1a60006c/NOTICES.md).

The [peer](peer.c) builds offline from source subsets of
[libpng 1.6.59](https://github.com/pnggroup/libpng/tree/cd952f49f95bb27154ae77dbb103032d95f6e580)
and [zlib 1.3.2](https://github.com/madler/zlib/tree/da607da739fa6047df13e66a2af6b8bec7c2a498).
Each tarball contains the upstream license and unmodified files from
`git archive --prefix=PROJECT/ REVISION PATHS | gzip -n`. The archive members
give the exact path lists. [Source digests](sources.sha256) cover both and
the Hirsel package. The [build](Makefile) uses the upstream prebuilt
pnglibconf header and compiles both libraries with
`cc -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -DPNG_INTEL_SSE_OPT=1`.
Including pngwutil.c exposes the real static single-filter write functions.
The read path checks the four-byte Paeth SSE dispatch pointer. The SSE
number printed by the peer is libpng's implementation level.

## Corpus and oracle

[corpus.h](corpus.h) consumes SplitMix64 from seed `0x504e4731` in image
and raster order. It writes the reference RGBA8 bytes directly as it makes
the source samples. The 24 images have 9,416,099 pixels in 10,145 rows,
18,873,565 PNG bytes and 37,664,396 straight RGBA8 bytes.

| Indices | Content |
| --- | --- |
| 0–3 | Noisy gradients in RGBA8 and RGB8, including 1920 × 1080 |
| 4–7 | Flat UI panels, text strokes and alpha edges, including 1280 × 720 |
| 8–11 | Palette sprites with tRNS |
| 12–17 | Gray, gray with alpha and RGB at 16 bits per sample |
| 18–19 | RGBA8 tiles including an odd width |
| 20–23 | Adam7 RGBA8, RGB8, indexed and gray tiles |

The original PNGs force all five scanline filters across the set.
Both readers expand to RGBA8 without gamma conversion and keep the high
byte of each 16-bit sample. [Frozen SHA-256 values](corpus.sha256) cover
each PNG, expected raster, negative control and tagged row stream.
The generator also makes eight bad signatures, eight bad IDAT CRCs,
eight truncated IDATs, four filter codes 5–8 with valid compression and
chunk CRCs, and four valid 2049–2052 × 2048 files over the shared
4,194,304-pixel limit. The peer also decodes the last four with a raised limit.

Setup compares dimensions and every byte on both decoders. Each encoder
writes every raster as RGBA8 at level 6 with forced Paeth and again with
adaptive selection. Each opposite decoder must reproduce the original
raster. Both decoders must refuse all 32 controls. For each of the four
nontrivial filters, Hirsel matches every tagged libpng row and both
unfilters restore every original pixel. The [package tests](hirsel/laws.hirsel)
also cover a small interlaced transparent palette image, CRC and pixel-limit
errors, and fixed predictor answers around vector boundaries.

## First use

On 2026-12-29 this package and its predecessor at codecs `50375108` were
built with shared kit `243a7f4e4a1d802670a5996f8b933bb875595ead` and timed
against the GCC 15.2.0 peer. All used x86-64-v3 on a P-core of a physical
Core i9-13900 whose sibling was idle, turbo on. The order alternated over
five pairs per row filter and three per decode and encode, after one
warmup. perf stat counted user events through the FIFOs. Every sample had
full core counter coverage, uncounted cpu_atom events and the same digest.

Each timed interval covers one pass in fixture order. Inputs and row
destinations are ready in memory before the counters start. Decode includes
header handling, CRC checks, inflation, reconstruction and conversion.
Encode includes filtering, compression and PNG output in memory. Row
operations use the same normalized four-byte pixels, including a zero
predecessor at the top. Startup, file I/O, fixture creation, hashing and
full result checks fall outside the interval. Each sample checks exact
output and emits a CRC-32 of the raster or tagged rows for the runner.

Medians per pixel, earlier Hirsel / this package / libpng, on this shared host.

| Operation | Instructions | Cycles | ns |
| --- | ---: | ---: | ---: |
| decode | 77.524 / 70.247 / 120.666 | 28.418 / 26.671 / 56.888 | 10.020 / 9.380 / 19.132 |
| filter-sub | 8.256 / 1.360 / 0.903 | 2.507 / 1.795 / 1.651 | 0.811 / 0.569 / 0.519 |
| filter-up | 8.635 / 1.764 / 0.826 | 2.385 / 1.813 / 1.672 | 0.773 / 0.589 / 0.543 |
| filter-average | 10.307 / 2.319 / 2.348 | 2.419 / 1.858 / 1.870 | 0.770 / 0.605 / 0.588 |
| filter-paeth | 16.621 / 4.387 / 13.317 | 7.416 / 2.091 / 5.312 | 2.407 / 0.688 / 1.685 |
| unfilter-sub | 13.435 / 8.726 / 7.048 | 2.392 / 1.704 / 1.708 | 0.770 / 0.546 / 0.564 |
| unfilter-up | 3.578 / 1.837 / 0.820 | 1.315 / 1.255 / 1.193 | 0.425 / 0.395 / 0.388 |
| unfilter-average | 48.200 / 22.457 / 13.051 | 7.905 / 3.961 / 3.576 | 2.481 / 1.237 / 1.116 |
| unfilter-paeth | 63.933 / 34.983 / 26.049 | 14.354 / 9.795 / 12.174 | 4.645 / 3.078 / 3.822 |
| encode-paeth | 546.783 / 534.549 / 787.493 | 216.479 / 207.698 / 554.678 | 63.822 / 59.636 / 156.207 |
| encode-adaptive | 563.834 / 556.149 / 1151.748 | 221.765 / 214.523 / 673.906 | 61.092 / 60.867 / 186.912 |

Cycles are the steadier measure, since the clock varies between samples.
Compression choices also differ. Hirsel / libpng produced
16,731,575 / 16,354,759 bytes with Paeth and 16,256,538 / 15,880,132 with
adaptive selection.

## Profiles and compiler evidence

Run `hirsel prof exec "$out/hirsel" --set host.prof.cpu_hz=199 --out
paeth.hprof -- filter-paeth profile` on a pinned P-core. The profile mode
repeats a batch 256 times for filter, 64 for unfilter, 32 for decode and
four for encode. Whole-process profiles include unfilter input restoration.
Scored runs have one pass and no profiler. At 599 Hz sampling fell short
and rankings were withheld. The 199 Hz decode profile had unwind failures,
so it only suggests investigating std.flate.decode_symbols. Healthy
encode profiles put find_match, seek_near and scan_tables first.

At codecs `50375108` the Paeth filter called png_paeth_lanes for every
vector, with three vectors and the result in memory. That call had 71.7% of
the cycles, and its reduction is
[x64-avx2-indirect-vector-call](../../../mine/veins/x64-avx2-indirect-vector-call/).
The helper is `noalloc` now, so it is inlined. The unfilters looked bytes up
with tables made at run time, which adjusts every index again before each
use, as in [x64-shuffle-index-in-loop](../../../mine/veins/x64-shuffle-index-in-loop/).
Their tables are constants now. Both defects remain in the compiler.

Selecting lanes with `x & ~mask` takes an exclusive or and an and, where GCC
has one `vpandn`: [x64-simd-and-not](../../../mine/veins/x64-simd-and-not/).
The Paeth predictors select with exclusive ors instead. The earlier filter
loops clamped each position to the row's last vector. With that clamp the
compiler keeps the Sub loop in 16-byte halves, so the last vector is now
taken after the loop.
