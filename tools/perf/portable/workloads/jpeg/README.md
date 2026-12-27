# JPEG decode and encode

Run `bash hirsel-perf/run --rows jpeg` in the unpacked x86-64 Linux bundle.
Select one image with e.g. `--rows jpeg/420-detail`. Setup needs GCC, GNU Make,
CMake, NASM and the OpenSSL development files. It builds the driver in the
work directory from the bundle's verified store so other workloads can still
lock and run without the image library.

## Decode inputs and checks

`corpus.c` generates original images under the repository license. The scalar
encoder uses integer DCT and the default Huffman tables except where noted.
The row prefix gives the chroma sampling or indicates grayscale.

| Row | Width × height | Quality | Content |
| --- | --- | ---: | --- |
| gray-ramp | 221 × 193 | 30 | gradient |
| 444-detail | 227 × 203 | 91 | patterned edges |
| 422-ramp | 215 × 187 | 75 | gradient |
| 420-noise | 201 × 199 | 40 | deterministic grain |
| gray-detail | 1920 × 1080 | 85 | patterned edges |
| 444-noise | 1920 × 1080 | 94 | deterministic grain |
| 422-restart | 1921 × 1081 | 82 | patterned edges, restart every 37 MCUs |
| 420-opt | 1920 × 1080 | 75 | patterned edges, optimized tables |
| 420-ramp | 1920 × 1080 | 30 | gradient |
| 420-detail | 1920 × 1080 | 75 | patterned edges |
| 444-scans | 227 × 203 | 91 | progressive version of 444-detail |
| 420-scans | 1920 × 1080 | 75 | progressive version of 420-detail |

Before sampling, all three engines decode each JPEG once and compare SHA-256
of the entire RGBA8 raster. The manifest also checks the expected digest
and total pixels of each timed sample. The optimized and progressive variants
of the same source must reproduce the sequential pixels.

## Encode inputs and checks

The same generator writes raw RGBA8 rows with a six-byte header. Width and
height are little-endian 16-bit integers followed by the quality and luma
sampling factor (0 for grayscale, 1 for 4:4:4 or 2 for 4:2:0). All engines
read RGBA8, including for grayscale.

| Row | Width × height | Quality | Content |
| --- | --- | ---: | --- |
| encode-420-detail | 1920 × 1080 | 75 | patterned edges |
| encode-420-edges | 227 × 203 | 100 | patterned edges |
| encode-420-noise | 201 × 199 | 40 | deterministic grain |
| encode-420-ramp | 1920 × 1080 | 30 | gradient |
| encode-444-detail | 227 × 203 | 91 | patterned edges |
| encode-444-edges | 1921 × 1081 | 82 | patterned edges |
| encode-444-noise | 1920 × 1080 | 94 | deterministic grain |
| encode-444-ramp | 215 × 187 | 75 | gradient |
| encode-gray-detail | 1920 × 1080 | 85 | patterned edges |
| encode-gray-edges | 227 × 203 | 100 | patterned edges |
| encode-gray-noise | 201 × 199 | 40 | deterministic grain |
| encode-gray-ramp | 221 × 193 | 30 | gradient |

Setup checks two SHA-256 digests per engine and input, covering the whole
JPEG byte stream and the RGBA8 raster decoded from that stream. Timed runs
check the JPEG digest and total input pixels. Select a single case with
`--rows jpeg/encode-420-detail`.

Hirsel calls `image_core.image.encode_jpeg_with` with `Integer420`,
`Integer444` or `IntegerGray`. Both peers use `JDCT_ISLOW`, baseline
quantizers and standard Huffman tables. All three round to 8-bit components
before subsampling, use alternating 1 and 2 biases for 2×2 averaging, and
extend the edge samples. The fractional AAN mode of `encode_jpeg` is outside
this comparison.

Each pass creates an encoder and an owned output buffer, keeping the previous
output until the next is complete. Timing includes allocation, conversion,
transform, quantization and writing all markers and entropy data. It excludes
file I/O, parsing the raw header, hashing and the setup decode. Hirsel also
enforces language bounds checks and image resource limits.

## Engines

- `hirsel` builds the pure Hirsel `image_core.image.decode_jpeg` from
  [codecs](https://github.com/hirsel-lang/codecs/tree/ef694318211f72c90391b2a444054f7c27be1a12/image_core)
  in release mode. The driver binds its content root in `hirsel/hirsel.hdata`.
- `turbo` and `turbo-nosimd` link the static libjpeg API from
  [libjpeg-turbo](https://github.com/libjpeg-turbo/libjpeg-turbo/tree/a09e1684e478f24a7d37b2413e4e4367b0157541).
  The Makefile builds both with CMake Release (GCC, `-O3 -DNDEBUG`), requiring
  NASM SIMD in the former and setting `WITH_SIMD=OFF` in the latter.
  The vendored subset contains the Linux x86-64 build inputs
  and [licenses](third_party/libjpeg-turbo/LICENSE.md). The only edit rewords
  a comment about allocation cost in `src/jpeglib.h`. This software is based
  in part on the work of the Independent JPEG Group.

For decoding the peer uses `JDCT_ISLOW`, fancy upsampling and `JCS_EXT_RGBA`. Both use
the accurate 13-bit integer IDCT with two fractional bits between passes,
alternating rounding biases in the chroma filter, and fixed-point YCbCr
conversion rounded at 16 fractional bits.

Each pass creates a decoder and a new output buffer, retaining the previous
raster until the next decode finishes. The Hirsel API returns owned,
zero-initialized storage and enforces byte, pixel, step and scratch limits
as well as language bounds checks. The C driver allocates with malloc and
uses libjpeg's normal checks. It refuses warnings. Single-threaded timing and
perf counters cover decode including allocation. Input reading, digesting
the final raster and printing results are outside the window. Pixels count
all passes. MP/s is pixels times 1000 divided by elapsed nanoseconds.
