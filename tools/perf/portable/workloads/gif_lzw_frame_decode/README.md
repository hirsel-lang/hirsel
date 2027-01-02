# GIF decoding

Run `bash hirsel-perf/run --rows gif_lzw_frame_decode` on Linux x86-64-v3.
Append `/still`, `/interlaced` or `/animated` to select a row. Setup builds
both drivers and checks the whole corpus before any row runs.

The Hirsel driver calls `image_core.image.decode_gif` from
[hirsel-lang/codecs](https://github.com/hirsel-lang/codecs) at
`068324d6845dcf31b04a9799deed078fb2c68a28`, held in [core/vendor](../../../../../core/vendor/).
[The peer](peer.rs) calls `Decoder::read_next_frame` of
[image-gif 0.14.2](https://github.com/image-rs/image-gif/tree/a0127e2acbef333398414bb61d097c19c1b09d8a)
with `ColorOutput::RGBA`. The [Makefile](Makefile) checks the
[archive digests](sources.sha256) and builds image-gif and weezl 0.1.12 with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`
(weezl is an edition 2018 crate). Setup needs GNU Make, rustc, curl, tar,
sha256sum and cmp.

## Inputs

[corpus.rs](corpus.rs) draws every image from SplitMix64 seed `0x47494638`.
It has its own LZW encoder and its own rasterizer, so the expected pixels
come from neither decoder. The 24 files hold 5,122,646 bytes and decode to
45,953,232 bytes of RGBA8.

| Files | Input |
|---|---|
| 0–3 | 1024x768 stills: two dithered photographic, one grayscale, one of random indices, with 85 to 200 clear codes each |
| 4–7 | Flat screens with 32, 256, 16 and 2 colors. File 4 never clears its full table, file 6 clears it 300 codes late |
| 8–13 | Interlaced frames from 37x5 to 1024x577, two with a transparent index |
| 14–23 | Animations of 32 to 120 frames with partial frames, local palettes, transparency and the None, Background and Previous disposal methods |

Files 1, 5, 9 and 13 are GIF87a. All but files 12, 13 and 21 reach 12-bit codes.
Only file 13 stays at 9 bits.

`bad0` to `bad63` hold eight variants of each of eight faults: signature, minimum
code size, a code past the table, truncation, an early end code, a frame outside
the screen, more than 4,194,304 pixels, and more than 120 frames. The first six
are edits of `base`, which both decoders accept.

## Checks

Each driver compares dimensions, play count, delays and every RGBA8 byte with the
generator's raster. It then writes one line per file with the CRC-32 of that data,
or the kind of refusal: format, truncated or limit. The 16 files over a limit are
decoded again under raised limits, which shows that only the limit refused them.
`make check` requires the two reports to be identical and checks
[the SHA-256](corpus.sha256) of every stream, raster and the report. All 25 images
matched and all 64 faults were refused for the same reason.

image-gif returns each frame alone and has no frame limit. Compositing, disposal
and the frame limit on that side are in `peer.rs`. So the peer writes each frame to
its own RGBA buffer and then copies it to the canvas, where Hirsel paints the canvas
from the color indices. The peer sets `check_frame_consistency`, because image-gif
otherwise accepts frames outside the screen.

[The package tests](hirsel/laws.hirsel) use a published 10x10 GIF and its drawing,
the same stream with interlaced rows, and a four-frame animation worked out by hand.

## Timing

Each engine loads its files first. The window covers decoding every file of the row
once to a list of composited frames, including their allocation. File access,
comparison, CRC-32 and startup are outside it. FIFO acknowledgements delimit the
counter window.

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel \
  --package-store ../../../../../core/vendor --frozen --target-cpu x86-64-v3 --grant Args \
  --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on test host 3, an
i9-13900, CPU 0, Linux 7.0.0-22-generic, perf 7.0.14, with Hirsel kit
`243a7f4e4a1d802670a5996f8b933bb875595ead` and rustc 1.99.1 (`58cf8f9c3`). Each pair
ran Hirsel then image-gif, and pair 0 warmed up. The table has the medians of pairs
1–5. The P-core counters ran 100% of the time and the Atom counters stayed
uncounted. The box was busy: CPU 0 and its sibling were 95% occupied just before the
run. Instruction and branch counts are unaffected. Cycles varied by up to 13%
within a row and elapsed times by up to 33%, so read those as indicative.

| Row | Engine | Instructions | Cycles | Branch misses | Kernel ns |
|---|---|---:|---:|---:|---:|
| still | Hirsel | 257,020,289 | 90,752,141 | 448,598 | 32,692,591 |
| still | image-gif | 372,746,520 | 147,740,011 | 871,980 | 53,352,764 |
| interlaced | Hirsel | 84,261,280 | 31,413,346 | 171,933 | 13,031,599 |
| interlaced | image-gif | 109,233,587 | 52,559,072 | 418,366 | 22,757,989 |
| animated | Hirsel | 121,490,855 | 52,701,078 | 432,713 | 22,738,909 |
| animated | image-gif | 169,356,510 | 75,873,263 | 569,362 | 33,241,613 |

## Compiler findings

`gif_lzw` took 62% of the sampled cycles on `still`, 43% on `interlaced` and 39% on
`animated`. `gif_paint` took 19%, 34% and 27%.

* `gif_lzw` reads the address and length of `out` again for each of the two or three
  accesses it makes per code, after loading the pointer to that header from the stack.
  `out` never grows. The opaque loop of `gif_paint` does the same with `indices` for
  every pair of pixels. This is another origin of
  [store-run-reloads-header](../../../mine/veins/store-run-reloads-header/).
* Two smaller costs in `gif_paint` have no vein, because neither appeared when its loop
  was compiled alone. The opaque loop adds `x + run` again, with an overflow check, on
  every turn. The transparent loop stores each pixel's address to a stack slot that the
  function never reads.
