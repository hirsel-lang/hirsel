# ThumbHash 2D DCT compact placeholder encode and decode

Run `bash hirsel-perf/run --rows thumbhash-dct-codec` on Linux x86-64-v3.
Append `/encode-opaque`, `/encode-alpha`, `/encode-lowres`, `/decode-opaque` or
`/decode-alpha` to select a row. Setup builds both drivers and verifies the
entire corpus before any timed row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned `hirsel.ai/image_core`
archive (`package/image_core.hpkg`, from `hirsel-lang/codecs` rev
`20c1b4af2c50d3ef3e04def52df8f36cbf0c2bbb`, root
`sha256:7cd1ddf5569f20b1267278bff95d01419d574eefad48f2fcbd750dd8fe358bb9`) and
exercises `thumbhash` (`image_core/thumbhash.hirsel`: `thumb_row`, `thumb_add`,
`thumb_band`, `thumb_pack`) and `decode_thumbhash`
(`image_core/thumbhash_decode.hirsel`: `thumb_unpack`, `thumb_waves`,
`thumb_down`, `thumb_levels`).

[The Rust driver](peer.rs) links
[evanw/thumbhash](https://github.com/evanw/thumbhash/tree/a652ce6ed691242f459f468f0a8756cda3b90a82)
(`rust/src/lib.rs`, `rgba_to_thumb_hash` and `thumb_hash_to_rgba`), compiled
directly by the [Makefile](Makefile) after verifying
[archive digests](sources.sha256) with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Setup needs GNU Make, `rustc`, `curl`, `tar` and `sha256sum`.

## Inputs and oracle

[corpus.rs](corpus.rs) uses SplitMix64 seed `0x54484d42` to freeze 4,096
deterministic RGBA8 thumbnails (`65,716,304` raw pixel bytes, ~62.7 MiB) plus
4,096 valid encoded ThumbHash byte strings (`19..33` B) and 128 malformed
negative ThumbHashes (`negative.bin`):

* 1,024 opaque landscape/portrait/square thumbnails (`encode-opaque`: 100×75,
  75×100, 100×100; 8,532,500 pixels) stressing 7×5 and 5×7 2D DCT chroma/luma
  projections.
* 1,024 alpha-blended UI icons and PNG sprites (`encode-alpha`: 64×64..100×100;
  6,663,680 pixels) exercising 5×5 alpha-channel DCT encoding and premultiplied
  LPQA weighting.
* 2,048 low-resolution avatars (`encode-lowres`: 16×16..32×32, half opaque and
  half alpha-bearing; 4,931,584 pixels per 4-pass batch).
* 2,048 opaque encoded ThumbHashes (`decode-opaque`: 7,143,040 decoded pixels
  per 4-pass batch) and 2,048 alpha-bearing encoded ThumbHashes
  (`decode-alpha`: 7,503,872 decoded pixels per 4-pass batch).
* 128 malformed negative ThumbHashes spanning short headers (< 5 bytes),
  zero-dimension flags (`lx == 0` or `ly == 0`), and truncated AC nibble tails.

`make check` runs `./peer . generate`, verifies [corpus.sha256](corpus.sha256)
(`raw.rgba`, `encoded.thumbhash`, `decoded.rgba`), runs `./peer . verify` and
`./hirsel verify`, and compares `peer.bin` and `hirsel.bin` with
`./peer . compare`:

* Encoded ThumbHash parity: **4,096 / 4,096 exact byte-for-byte identical**
  outputs (`thumbhash` vs `rgba_to_thumb_hash`).
* Decoded RGBA8 parity: **4,096 / 4,096 exact dimensions**, **max channel
  difference = 1 LSB** (`996` bytes differ by 1 LSB across `14,646,912` decoded
  channel bytes — 0.0068% — and `0` bytes differ by > 1 LSB, arising from f64
  vs f32 cosine evaluation).
* Negative ThumbHash refusal: **128 / 128 exact error-class parity** across
  `short-header`, `zero-dim`, and `truncated-ac`.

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

FIFO acknowledgements (`perf.ctl` / `perf.ack`) bracket each timed kernel (1
pass for `encode-opaque` and `encode-alpha`, 4 passes for the
other rows) so startup, file reads, corpus
unpacking, output concatenation and SHA-256 hashing stay outside the counter
window.

Medians across measured pairs 1–5 in [measurements.tsv](measurements.tsv)
(excluding warmup pair 0, pinned to P-core 3 (CPU 6) on Intel Core i9-13900):

| Row | Units | Hirsel insn/px | Peer insn/px | Hirsel cyc/px | Peer cyc/px | Hirsel ns/px | Peer ns/px |
|---|---:|---:|---:|---:|---:|---:|---:|
| `encode-opaque` | 8,532,500 px | 149.11 | 490.07 | 34.54 | 120.56 | 8.59 | 29.61 |
| `encode-alpha` | 6,663,680 px | 218.11 | 542.29 | 49.69 | 134.29 | 11.88 | 31.30 |
| `encode-lowres` | 4,931,584 px | 295.15 | 631.80 | 67.28 | 149.80 | 16.02 | 35.25 |
| `decode-opaque` | 7,143,040 px | 122.02 | 698.52 | 30.98 | 207.92 | 7.59 | 50.02 |
| `decode-alpha` | 7,503,872 px | 150.31 | 573.15 | 35.16 | 150.19 | 8.88 | 38.20 |

The driver takes 0.15 to 0.45 times the peer's cycles. The encoder adds sixteen
cosine terms per pass over a row, and each sum still takes its pixels in the
published order, so the hashes are the same bytes. The decoder transforms columns
and then rows, four pixels at a time. The peer evaluates every term at every pixel.

## Admitted vein

With `hirsel-lang/codecs` at `2510f44cddfd`, profiling
`thumbhash-dct-codec/decode-alpha` (`5.398x` instructions, `4.115x`
cycles vs `evanw/thumbhash`) and `thumbhash-dct-codec/decode-opaque` (`4.195x`
instructions, `3.385x` cycles) isolated `x64-while-mul-bound-invariant`
(`tools/perf/mine/veins/x64-while-mul-bound-invariant/`), from the
`thumb_transform` of that revision, which the decoder no longer has. Inside the
triangular inverse-DCT loop `while x * ny < nx * (ny - y)`, native code hoists
the loop-invariant bound `nx * (ny - y)` out of the inner loop and
strength-reduces `x * ny` to an induction addition (`add %rdi, %rdx`). Hirsel
emits two widening checked `mul` + `jo` sequences on every inner iteration
(`2.118x` instructions, `1.629x` cycles vs scalar GCC `-O3 -march=x86-64-v3
-ffp-contract=off`). Paired counts across 7 pairs × 3 sizes are recorded in
[reductions.tsv](reductions.tsv).
