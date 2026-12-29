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

[image_core 2.0.0](https://github.com/hirsel-lang/codecs/tree/50375108a112dc797870f0265813efdcdd1543f1/image_core)
provides the PNG parser, reconstruction, adaptive scoring and encoder.
The nested [workspace](hirsel.hdata) pins a different image_core root from
the JPEG workload. The unmodified package root at this revision is
`d70d0bcb3d2393ef4e73005805628971987e1a4ae44efc20ba4e64177285badf`.
To reproduce the [archive](package/image_core.hpkg), start with that full
codecs tree and its lock. Copy [rows.hirsel](package/rows.hirsel) to
`image_core/` and insert `("rows.hirsel", "image"),` immediately after
the png_simd source in `image_core/hirsel.hdata`. Run
`hirsel pack image_core --frozen -o image_core.hpkg` from the codecs root.
The resulting root is
`e9de6fd6b62fe2d819e23897ea5c1db088c34a1b2bf69e6288e7f6ad7745adbb`.
Those two public wrappers call the private production row routines directly.
The codec files are unchanged. See the [license](package/LICENSE) and
[upstream notices](https://github.com/hirsel-lang/codecs/blob/50375108a112dc797870f0265813efdcdd1543f1/NOTICES.md).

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

On 2026-12-29 the [portable runner](../../main.hirsel) at
`3786e9dc8f62a46860ff74f699ba0516938a5064` measured workload digest
`8594d80d120e9c012aa7b3049a371b2285bd3a5a99be1671d689eddae43a0d7b`
with shared kit `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` and GCC 15.2.0.
Both engines used x86-64-v3 on CPU 2 of a physical Core i9-13900, turbo on.
The runner alternated order over five measured pairs after one warmup.
A separate Hirsel/libpng/Hirsel/libpng pass used the same binaries and
CPU with FIFO-controlled perf stat. All 44 samples reported full core
counter coverage and both cpu_atom events uncounted.

Each timed interval covers one pass in fixture order. Inputs and row
destinations are ready in memory before the counters start. Decode includes
header handling, CRC checks, inflation, reconstruction and conversion.
Encode includes filtering, compression and PNG output in memory. Row
operations use the same normalized four-byte pixels, including a zero
predecessor at the top. Startup, file I/O, fixture creation, hashing and
full result checks fall outside the interval. Each sample checks exact
output and emits a CRC-32 of the raster or tagged rows for the runner.

Medians per pixel, Hirsel / libpng, on this shared host.

| Operation | Instructions | Cycles | ns |
| --- | ---: | ---: | ---: |
| decode | 77.542 / 113.808 | 31.387 / 65.332 | 8.193 / 17.078 |
| filter-sub | 8.256 / 0.866 | 3.431 / 1.882 | 0.830 / 0.440 |
| filter-up | 8.635 / 0.819 | 2.454 / 1.482 | 0.593 / 0.359 |
| filter-average | 10.307 / 2.168 | 2.592 / 1.705 | 0.621 / 0.398 |
| filter-paeth | 16.621 / 12.573 | 8.251 / 6.642 | 1.921 / 1.517 |
| unfilter-sub | 13.950 / 7.045 | 4.279 / 2.120 | 0.978 / 0.484 |
| unfilter-up | 3.578 / 0.811 | 1.576 / 1.188 | 0.356 / 0.272 |
| unfilter-average | 48.200 / 13.048 | 15.289 / 4.173 | 3.270 / 0.909 |
| unfilter-paeth | 63.934 / 26.044 | 20.752 / 13.223 | 4.733 / 3.045 |
| encode-paeth | 548.399 / 786.937 | 213.353 / 544.201 | 54.204 / 137.473 |
| encode-adaptive | 565.843 / 1143.841 | 218.828 / 662.758 | 63.090 / 182.090 |

Timing varies on the shared machine. Hirsel adaptive encode ranged from
57.34 to 102.89 ns/pixel. Compression choices also differ. Hirsel / libpng
produced 16,731,575 / 16,354,759 bytes with Paeth and
16,256,538 / 15,880,132 with adaptive selection.

## Profiles and compiler evidence

Run `hirsel prof exec "$out/hirsel" --set host.prof.cpu_hz=199 --out
paeth.hprof -- filter-paeth profile` on a pinned P-core. The profile mode
repeats a batch 256 times for filter, 64 for unfilter, 32 for decode and
four for encode. Whole-process profiles include unfilter input restoration.
Scored runs have one pass and no profiler. At 599 Hz sampling fell short
and rankings were withheld. The 199 Hz decode profile had unwind failures,
so it only suggests investigating std.flate.decode_symbols. Healthy
encode profiles put find_match, seek_near and scan_tables first.

Three healthy 199 Hz Paeth filter captures on a second physical i9-13900
had 3,413 samples with zero lost. The png_paeth_lanes helper accounted
for 71.7% of retained cycle weight by self time. The release driver passes
three addresses and a return slot at 0x20431b–0x204333. The helper loads
three YMM vectors through those pointers at 0x20c673 and writes through
the result pointer at 0x20c6ff.

The [reduction](../../../mine/veins/x64-avx2-indirect-vector-call/)
keeps the call on both sides. GCC carries the same inputs and result in
YMM registers. Hirsel loads all three through pointers at 0x788e and
stores at 0x791b. This isolates an out-of-line 256-bit call from the
existing inlined argument, task inlining and 128-bit integer return cases.
Seven interleaved pairs on CPU 3 at 10,003, 4,010,006 and 8,010,009
iterations matched all 32 output bytes. Outer median differences gave
76.00 / 35.00 instructions and 54.22 / 19.44 cycles per iteration.
The difference includes the caller and helper arithmetic.

Both Average and Paeth unfilter loops recompute the same shuffle-index
adjustment for successive uses of each layout mask. The repeated
`vpaddusb` and `vpshufb` pairs at 0x20d21c and 0x20d23b in Average,
and 0x20d694 and 0x20d6af in Paeth, match
[the existing shuffle probe](../../../mine/veins/x64-shuffle-index-in-loop/).
