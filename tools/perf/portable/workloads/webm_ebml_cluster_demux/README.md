# WebM/EBML probing, cluster demuxing and muxing

Run `bash hirsel-perf/run --rows webm_ebml_cluster_demux` on Linux x86-64-v3.
Append `/probe`, `/demux` or `/mux` to select a row. Setup builds both drivers
and checks the full valid, remuxed and malformed corpus before any row runs.

The Hirsel driver calls `media_container.webm` and `media_container.webm_probe`
from [hirsel-lang/realtime](https://github.com/hirsel-lang/realtime) at
`8eceef0da2aad58bd56ef5cdf511970174caa93c`, held in [core/vendor](../../../../../core/vendor/).
[The peer](peer.cc) calls `mkvparser::Segment` and `mkvmuxer::Segment` from
[webmproject/libwebm 1.0.0.32](https://github.com/webmproject/libwebm/tree/f2a982d748b80586ae53b89a2e6ebbc305848b8c),
built with `clang++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -flto` against the
pinned [archive digest](sources.sha256). Setup needs GNU Make, `clang++`,
`curl`, `tar`, `sha256sum` and `cmp`.

## Inputs

[peer.cc](peer.cc) (`generate` mode) emits all valid and malformed WebM streams
and the raw multi-track mux queue directly from SplitMix64 seed `0x5745424d`
using its own EBML/VINT writer so expected metadata, cues and frame streams are
independent of both demuxers. The 64 valid clips total 68,180,296 bytes
(159,907 frames, 1,022 cues):

| Clips | Input |
|---|---|
| `clip_00`–`clip_23` | Dense multi-track Opus + VP8/VP9/AV1 clips with 20 ms SimpleBlocks stressing EBML VINT ID/size decoding and track dispatch |
| `clip_24`–`clip_43` | Laced SimpleBlock (Xiph, fixed-size, signed-delta EBML lacing, 4–16 frames/block) and BlockGroup (discard padding) clusters |
| `clip_44`–`clip_63` | VOD-indexed clips with SeekHead, Segment Info, Tracks and Cues seek tables (1,022 cues total; probed 64 passes = 65,408 cues) |

`mux_queue.bin` holds 20 pre-built multi-track video + Opus frame queues
totaling 17,665,167 payload bytes.

`bad_000`–`bad_127` cover 128 malformed WebM controls across invalid EBML magic,
zero-leading-bit VINT overflow, truncated element payloads, out-of-bounds
lacing sums (Xiph/fixed/EBML) and unknown-length cluster truncation.

## Checks

`make check` verifies [corpus.sha256](corpus.sha256) (all 195 generated files),
compares three-way verdict parity (`generator.verdicts`, Hirsel, `libwebm`)
across all 64 valid clips (EBML/Segment/Tracks metadata, Cue seek entries,
per-frame track number, keyframe/invisible/discardable flags, absolute
timestamp, discard padding and exact payload bytes) and all 128 malformed
refusals, and cross-demuxes both Hirsel's and `libwebm`'s remuxed outputs with
both demuxers against `mux_expected.verdicts`.

[The package tests](hirsel/laws.hirsel) verify independent hand-encoded EBML
VINT/SimpleBlock/BlockGroup/Cues streams, Xiph/fixed/EBML lacing, remux
round-trip invariants and malformed refusals.

## Timing

Each engine preloads all WebM container buffers or frame queues into memory
before opening the perf counter window (`FIFO` acknowledgement). Disk I/O,
corpus generation, oracle hashing and process startup sit outside the window.

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/self-host/hirsel" build hirsel \
  --package-store ../../../../../core/vendor --frozen --target-cpu x86-64-v3 --grant Args \
  --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on test host 5
(Intel i9-13900, physical P-core `CPU=14`, Linux 7.0.0-22-generic, `clang++`
21.1.8, Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead`, `x86-64-v3`).
Pair 0 warmed up; pairs 1–5 alternated engine order (ABAB). Every row recorded
`100.00%` P-core running time with `cpu_atom` uncounted.

| Row | Engine | Units | Instructions | Cycles | Branch misses | Kernel ns |
|---|---|---:|---:|---:|---:|---:|
| probe | Hirsel | 65,408 cues | 192,678,474 | 40,878,444 | 59,124 | 10,292,896 |
| probe | libwebm | 65,408 cues | 232,569,202 | 72,987,103 | 65,214 | 18,152,108 |
| demux | Hirsel | 68,180,296 B | 94,301,128 | 41,136,078 | 28,593 | 9,833,288 |
| demux | libwebm | 68,180,296 B | 269,323,875 | 112,984,206 | 85,366 | 29,920,123 |
| mux | Hirsel | 17,665,167 B | 70,722,287 | 24,813,179 | 147,086 | 9,787,975 |
| mux | libwebm | 17,665,167 B | 82,451,832 | 30,811,085 | 101,879 | 10,824,193 |

Hirsel leads `libwebm` on every row: `probe` (0.828× instructions, 0.560×
cycles, 1.76× faster wall time), `demux` (0.350×, 0.364×, 3.04×) and `mux`
(0.858×, 0.805×, 1.11×).

## Compiler findings

At `95266d1`, 75.9% of the instructions in `probe` and 33.3% in `demux` were in
`webm.read_vint` and the `std.cursor` calls below it. That revision is the
origin of two open veins:

* [cursor-vint-helper-call](../../../mine/veins/cursor-vint-helper-call/):
  small `std.cursor` helpers that take a `mut` cursor or return a `Result` of
  one stay calls, and each copies the cursor's header through the stack.
* [unchanged-view-copied-back](../../../mine/veins/unchanged-view-copied-back/):
  each of those calls copies unchanged `View[Bytes]` fields back to its caller.

The current revision decodes a VINT from one big-endian word without a cursor
and no longer makes those calls.

## Limitations

* `libwebm`'s `mkvmuxer` caps track numbers at `1..127` (`uint8_t` SimpleBlock
  track VINT); generated clips stay within `1..127`.
* `mkvparser::Block` does not expose a dedicated `IsDiscardable()` getter; the
  peer reads bit 0 of the raw SimpleBlock flags byte from the same in-memory
  slice so discardable flags are checked symmetrically.
* On `probe`, `video_probe` reads every top-level Segment element header in
  order, whereas `libwebm` uses `SeekHead` to jump directly to `Cues`.
