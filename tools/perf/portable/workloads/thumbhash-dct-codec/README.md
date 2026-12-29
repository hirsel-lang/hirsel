# ThumbHash 2D DCT compact placeholder encode and decode

Run `bash hirsel-perf/run --rows thumbhash-dct-codec` on Linux x86-64-v3.
Append `/encode-opaque`, `/encode-alpha`, `/encode-lowres`, `/decode-opaque` or
`/decode-alpha` to select a row. Setup builds both drivers and verifies the
entire corpus before any timed row runs.

[The Hirsel driver](hirsel/main.hirsel) imports the pinned `hirsel.ai/image_core`
archive (`package/image_core.hpkg`, from `hirsel-lang/codecs` rev
`2510f44cddfd4c77d0206d79f2c26faa01cf1235`, root
`sha256:1c506b46e3f4c95b88eddcd4bf9fb44bf317ca52a9f74fd4f31e8c180fd84fba`) and
exercises `thumbhash` (`image_core/thumbhash.hirsel`: `thumb_band`,
`thumb_pack`) and `decode_thumbhash` (`image_core/thumbhash_decode.hirsel`:
`thumb_unpack`, `thumb_cosine`, `thumb_transform`).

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
  per 2-pass batch) and 2,048 alpha-bearing encoded ThumbHashes
  (`decode-alpha`: 7,503,872 decoded pixels per 2-pass batch).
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
pass for `encode-opaque` and `encode-alpha`, 4 passes for `encode-lowres`, 2
passes for `decode-opaque` and `decode-alpha`) so startup, file reads, corpus
unpacking, output concatenation and SHA-256 hashing stay outside the counter
window.

Medians across measured pairs 1–5 in [measurements.tsv](measurements.tsv)
(excluding warmup pair 0, pinned to P-core 2 on Intel Core i9-13900):

| Row | Units | Hirsel insn/px | Peer insn/px | Hirsel cyc/px | Peer cyc/px | Hirsel ns/px | Peer ns/px |
|---|---:|---:|---:|---:|---:|---:|---:|
| `encode-opaque` | 8,532,500 px | 873.41 | 567.93 | 173.68 | 124.53 | 32.90 | 23.65 |
| `encode-alpha` | 6,663,680 px | 971.60 | 629.75 | 212.21 | 141.80 | 40.21 | 27.02 |
| `encode-lowres` | 4,931,584 px | 1269.46 | 729.14 | 274.00 | 169.99 | 51.92 | 32.29 |
| `decode-opaque` | 7,143,040 px | 2779.49 | 662.51 | 561.35 | 165.83 | 106.56 | 31.64 |
| `decode-alpha` | 7,503,872 px | 2993.18 | 554.49 | 607.08 | 147.51 | 115.20 | 28.14 |

## Admitted vein

Profiling `thumbhash-dct-codec/decode-alpha` (`5.398x` instructions, `4.115x`
cycles vs `evanw/thumbhash`) and `thumbhash-dct-codec/decode-opaque` (`4.195x`
instructions, `3.385x` cycles) isolated `x64-while-mul-bound-invariant`
(`tools/perf/mine/veins/x64-while-mul-bound-invariant/`), from
`thumb_transform` in `image_core/thumbhash_decode.hirsel`. Inside the
triangular inverse-DCT loop `while x * ny < nx * (ny - y)`, native code hoists
the loop-invariant bound `nx * (ny - y)` out of the inner loop and
strength-reduces `x * ny` to an induction addition (`add %rdi, %rdx`). Hirsel
emits two widening checked `mul` + `jo` sequences on every inner iteration
(`2.118x` instructions, `1.629x` cycles vs scalar GCC `-O3 -march=x86-64-v3
-ffp-contract=off`). Paired counts across 7 pairs × 3 sizes are recorded in
[reductions.tsv](reductions.tsv).
