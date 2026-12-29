# Quite OK Image (QOI 1.0) encode and decode

Run `bash hirsel-perf/run --rows qoi-image-codec` on Linux x86-64-v3. Append
`/encode-ui`, `/encode-gradient`, `/encode-noisy`, `/encode-sprites`,
`/decode-ui`, `/decode-gradient`, `/decode-noisy` or `/decode-sprites` to select
a row. Setup builds both drivers and verifies the entire corpus before any timed
row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned `hirsel.ai/image_core`
archive (`package/image_core.hpkg`, from `hirsel-lang/codecs` rev
`2510f44cddfd4c77d0206d79f2c26faa01cf1235`, root
`sha256:1c506b46e3f4c95b88eddcd4bf9fb44bf317ca52a9f74fd4f31e8c180fd84fba`) and
exercises `encode_qoi` and `decode_qoi` (`image_core/qoi.hirsel`, SWAR 64-entry
pixel hash `qoi_hash`, SIMD run scan, 8-byte unrolled RLE fill, and delta/luma
op dispatch).

[The C driver](peer.c) calls
[phoboslab/qoi](https://github.com/phoboslab/qoi/tree/ffb2d2cb74a1de60819b21b939f7209aa53e91c1)
(`qoi_encode` and `qoi_decode`, QOI 1.0 reference), compiled directly by the
[Makefile](Makefile) after verifying [archive digests](sources.sha256) with
`clang -std=c11 -O3 -march=x86-64-v3 -flto`. Setup needs GNU Make, `clang`,
`curl`, `tar`, `sha256sum` and `cmp`.

## Inputs and exact oracle

[corpus.c](corpus.c) uses SplitMix64 seed `0x514f4931` to generate 16
deterministic RGBA8/RGB8 images (~32.6 MiB raw pixels) plus 64 malformed `.qoi`
negative streams (`negative.bin`):

* 4 flat UI screenshots (`ui`: 1024×1024, 1024×768, 768×1024, 512×1024) with
  long solid runs and repeating palette colors (RLE and 64-entry index-hit
  heavy).
* 4 smooth photographic gradients with alpha-blended anti-aliased edges
  (`gradient`: 1024×1024, 1024×768, 768×1024, 512×1024; `QOI_OP_DIFF` and
  `QOI_OP_LUMA` heavy).
* 4 high-entropy noisy textures (`noisy`: 768×768, 768×768, 1024×512, 512×1024;
  `QOI_OP_RGB` and `QOI_OP_RGBA` fallback heavy).
* 4 small icon/sprite batches (`sprites`: 64×64, 128×128, 192×192, 256×256).
* 64 malformed negative `.qoi` streams spanning bad `qoif` magic, zero
  dimensions, truncated header/end-marker streams, and dimension-overflow byte
  limits.

`make check` runs `./peer . generate`, verifies [corpus.sha256](corpus.sha256)
(`raw.pixels`, `encoded.qoi`, `decoded.rgba`), runs `./peer . verify` and
`./hirsel verify`, and compares the full 59,348,840-byte `peer.bin` and
`hirsel.bin` outputs with `cmp`, covering exact byte-for-byte encoded `.qoi`
streams, exact pixel-for-pixel decoded RGBA8 buffers (plus RGB8 3-channel
roundtrip verification on the 4 RGB8 source images), and exact error-class
classification on all 64 malformed streams.

## Timing and measurements

For a standalone check, start in this directory and set `out` to an absolute
writable build directory, with `CPU` set to an available P-core:

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release --frozen \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

FIFO acknowledgements (`perf.ctl` / `perf.ack`) bracket each timed kernel
(4 passes for `ui`/`gradient`/`noisy`, 64 passes for `sprites`) so startup,
file reads, corpus unpacking, output concatenation and SHA-256 hashing stay
outside the counter window.

Medians across measured pairs 1–5 in [measurements.tsv](measurements.tsv)
(excluding warmup pair 0):

| Row | Units | Hirsel insn/px | Peer insn/px | Hirsel cyc/px | Peer cyc/px | Hirsel ns/px | Peer ns/px |
|---|---:|---:|---:|---:|---:|---:|---:|
| `encode-ui` | 12,582,912 px | 15.09 | 55.63 | 4.86 | 19.17 | 1.60 | 6.12 |
| `encode-gradient` | 12,582,912 px | 83.44 | 78.79 | 29.26 | 31.87 | 9.91 | 10.93 |
| `encode-noisy` | 8,912,896 px | 84.59 | 79.68 | 25.95 | 26.25 | 8.56 | 8.86 |
| `encode-sprites` | 7,864,320 px | 17.46 | 55.98 | 5.05 | 12.63 | 1.50 | 3.68 |
| `decode-ui` | 12,582,912 px | 15.69 | 20.89 | 4.07 | 8.76 | 1.85 | 3.60 |
| `decode-gradient` | 12,582,912 px | 72.44 | 55.26 | 27.29 | 21.69 | 9.37 | 7.84 |
| `decode-noisy` | 8,912,896 px | 71.19 | 54.01 | 19.91 | 16.54 | 6.29 | 5.68 |
| `decode-sprites` | 7,864,320 px | 17.32 | 21.98 | 7.13 | 9.96 | 2.36 | 3.88 |

## Admitted vein

Profiling `qoi-image-codec/decode-gradient` (`1.311x` instructions, `1.258x`
cycles vs `phoboslab/qoi`) and `qoi-image-codec/decode-noisy` (`1.318x`
instructions, `1.204x` cycles) isolated `x64-u32-high-mask-wide-and`
(`tools/perf/mine/veins/x64-u32-high-mask-wide-and/`), from `qoi_add` and
`QOI_OP_RGB` inside `decode_qoi_inner`. On `x86-64`, `u32 & 0xff00ff00` and
`u32 & 0xff000000` encode as single 32-bit `and r32, imm32` instructions that
also zero-extend to 64 bits. Hirsel widens the bitwise AND to 64 bits, forcing
a separate `mov r32, imm32` materialization before every high-bit mask
(`1.294x` instructions, `1.180x` cycles vs GCC `-O3 -march=x86-64-v3`). Paired
counts across 7 pairs × 3 sizes are recorded in [reductions.tsv](reductions.tsv).
