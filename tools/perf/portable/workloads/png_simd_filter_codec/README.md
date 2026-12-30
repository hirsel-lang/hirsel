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

[image_core 2.0.0](https://github.com/hirsel-lang/codecs/tree/f3adeb926c26971ba6e715e1cd649b4f74569c76/image_core)
provides the PNG parser, reconstruction, adaptive scoring and encoder.
The nested [workspace](hirsel.hdata) pins a different image_core root from
the JPEG workload. The unmodified package root at this revision is
`87c48dcbb8dbe50cf49e583df48a86cfe6d7c213d6162ddfbf9e386c421b8f60`.
To reproduce the [archive](package/image_core.hpkg), start with that full
codecs tree and its lock. Copy [rows.hirsel](package/rows.hirsel) to
`image_core/` and insert `("rows.hirsel", "image"),` immediately after
the png_simd source in `image_core/hirsel.hdata`. Run
`hirsel pack image_core --frozen -o image_core.hpkg` from the codecs root.
The resulting root is
`f111d9a6b4ab6ac70a4a645c23cd8deb82521e68d5a86dcdab2b741534a8a9c0`.
Those two public wrappers call the private production row routines directly.
The codec files are unchanged. See the [license](package/LICENSE) and
[upstream notices](https://github.com/hirsel-lang/codecs/blob/f3adeb926c26971ba6e715e1cd649b4f74569c76/NOTICES.md).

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

On 2026-12-30 this package (`f3adeb92`) and its predecessor at codecs
`a52c7d22` were built with kit `98a2966133` (compiler `0f24aaf242ca`) and
timed against the GCC 15.2.0 peer. All used x86-64-v3 on a P-core of a
physical Core i9-13900, alternating in three-way order over nine samples
per row filter and decode and five per encode, after one warmup. perf stat
counted user events through the FIFOs. Every sample matched the exact
output digest.

Each timed interval covers one pass in fixture order. Inputs and row
destinations are ready in memory before the counters start. Decode includes
header handling, CRC checks, inflation, reconstruction and conversion.
Encode includes filtering, compression and PNG output in memory. Row
operations use the same normalized four-byte pixels, including a zero
predecessor at the top. Startup, file I/O, fixture creation, hashing and
full result checks fall outside the interval. Each sample checks exact
output and emits a CRC-32 of the raster or tagged rows for the runner.

Medians per pixel, earlier Hirsel (`a52c7d22`) / this package (`f3adeb92`) / libpng 1.6.59, on this shared host.

| Operation | Instructions | Cycles | ns |
| --- | ---: | ---: | ---: |
| decode | 70.594 / 67.964 / 113.808 | 31.579 / 31.286 / 66.477 | 37.759 / 42.043 / 95.102 |
| filter-sub | 1.088 / 1.088 / 0.866 | 2.327 / 2.314 / 2.250 | 1.312 / 1.343 / 1.968 |
| filter-up | 1.623 / 1.623 / 0.819 | 2.579 / 2.600 / 2.185 | 1.888 / 1.434 / 0.716 |
| filter-average | 2.171 / 2.171 / 2.168 | 2.444 / 2.545 / 2.393 | 3.375 / 1.804 / 1.924 |
| filter-paeth | 3.845 / 3.845 / 12.573 | 2.832 / 2.678 / 6.258 | 2.077 / 1.527 / 4.826 |
| unfilter-sub | 8.479 / 3.290 / 7.045 | 2.708 / 1.761 / 2.179 | 1.404 / 0.538 / 0.651 |
| unfilter-up | 1.730 / 1.730 / 0.811 | 1.527 / 1.578 / 1.409 | 0.927 / 0.856 / 0.728 |
| unfilter-average | 17.953 / 8.836 / 13.048 | 5.073 / 3.830 / 4.153 | 2.803 / 2.292 / 3.158 |
| unfilter-paeth | 35.961 / 24.246 / 26.044 | 11.550 / 9.887 / 13.366 | 6.657 / 4.154 / 6.081 |
| encode-paeth | 530.847 / 530.847 / 786.938 | 297.929 / 298.065 / 702.031 | 148.576 / 171.843 / 436.138 |
| encode-adaptive | 553.272 / 553.272 / 1143.841 | 305.174 / 306.322 / 899.595 | 174.108 / 210.031 / 715.319 |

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

At codecs `f3adeb92`, pixel-stride (`bpp`) dispatch was hoisted out of the
Sub, Average and Paeth unfilter loops via `scoped fn` specialization and
dedicated 4-byte-pixel loops (`png_sub_loop`, `png_average_4`, `png_paeth_4`)
with monotonic `pos < end` / `offset < limit` bounds. That lets the compiler
hoist fuel checks and bounds checks out of the inner loops, cutting
`unfilter-sub` to 12 instructions per 16 bytes (0.81x libpng cycles) and
bringing `unfilter-average` (0.92x) and `unfilter-paeth` (0.74x) ahead of
libpng. The remaining cycle gaps in `unfilter-up`, `filter-sub` and
`filter-up` are compiler-owned: the backend lowers 32-byte `Simd[u8, 32]`
loads and arithmetic to pairs of 128-bit `xmm` instructions rather than
256-bit `ymm`, leaves per-iteration overflow and bounds checks on `above +
offset` in `png_up_prefix`, and reloads hoisted base pointers from stack
slots inside the inner loops.
