# Image comparison

`bash hirsel-perf/run --rows odiff` measures
[image_diff and image_core](https://github.com/hirsel-lang/codecs/tree/90821dcc35a63b9c31a8b8f7e19edfb450c7c277)
against [odiff](https://github.com/dmtrKovalenko/odiff/tree/1fccc46a5d7672df967971b98b3aae47cb0bd67a).
Use `--rows odiff/edges-aa-mask` for one row. The independent workspace
keeps both image packages at the same revision.

## Setup

Use Linux x86-64-v3 with GCC, Git, Make, curl, tar and xz. The Makefile
fetches the MIT-licensed peer at the commit above and builds its library with
the upstream Zig build and pinned imgz dependencies. It replaces only the
command entry point with `peer.zig`. It uses Zig 0.16.0 from PATH or fetches
the checksum-verified Linux toolchain. Both sides target x86-64-v3, with
ReleaseFast on Zig and release on Hirsel. The optional AVX-512 assembly
stays off.

To prepare the peer before an offline run, run this from the checkout on the
target machine and keep the resulting directory under the same home.

```sh
dir="$HOME/.cache/hirsel-bench-peers/odiff"
mkdir -p "$dir"
make -C "$dir" -f "$PWD/tools/perf/portable/workloads/odiff/Makefile" binaries
```

Setup checks the cached binary and photograph against their recorded digests
and requires the same driver source. The bundle's `--emit-evidence` path
captures the Hirsel build in the whole_stack_v1 sidecar.

## Inputs and checks

`corpus.c` draws original images and text. The photograph is sampled from
the pinned peer's `images/water-4k.png`. Both sides receive the same straight
RGBA8 bytes. The base is 1920 × 1080 except for `uhd` at 3840 × 2160.

| Pair | Change |
| --- | --- |
| hd, uhd | None |
| ui | Three buttons and one text line |
| edges | Text and circular strokes shifted half a pixel |
| quiet, noisy | Identical color noise on the photograph, with thresholds 0.042 and 0.012 |
| alpha | Transparent and half-transparent edges, changed alpha and color |
| ignore | The shifted edges with two inclusive rectangles suppressed |
| layout | Thirteen more columns and seventeen fewer rows |

The four variants of each pair combine counting or drawing a transparent
mask with antialiasing off or on. The single-thread kernel starts after
reading both buffers and stops before hashing. It includes comparison,
output initialization and painting. Hirsel reuses the caller's output
storage. Zig uses the normal allocation behavior of `diff.diff`, which
calls `diff.compare` after the layout check.

Each file job reads both files, decodes them, compares, draws over a
copy and encodes a PNG. Hirsel encodes as the `image_diff` command does,
with unfiltered rows at level two. The peer writes unfiltered rows at
level one. It calls `saveImageWithFormat` with a Linux memory file as
its sink, because its separate `encodePngAlloc` API would bypass band
selection. The PNG inputs have adaptively filtered rows. Serial jobs use
one CPU on both sides. Zig's Linux CPU count follows affinity, so the
upstream PNG band selector falls back to one encoder. Parallel jobs
allow concurrent decode and the peer's band encoder. The JPEG threshold
is zero to select the accurate DCT. The jobs compare the decoded input
digests and decode each output PNG back to RGBA. PNG byte lengths and
phase times are reported separately. Writing to disk, output
verification and hashing are outside the measured interval.

Every sample of every row checks the digest of its answer against the
pinned one, and file rows also check the digests of both decoded inputs.
The pinned answers cover result kind, count, exact binary64 percentage,
ordered lines and columns, and all RGBA bytes. In the setup directory,
`make -f .../odiff/Makefile verify` compares the complete answers of
both sides, for looking into a digest that differs. For more
differential checks, generate independent batches there. The generator
accepts a nonzero seed and a pair count.

```sh
./corpus 716261949 20000 > pairs
./peer batch pairs 1 zig.answer
./hirsel batch pairs 1 hirsel.answer
cmp zig.answer hirsel.answer
```
