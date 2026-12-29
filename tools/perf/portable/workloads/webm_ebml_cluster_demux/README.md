# WebM/EBML probing, cluster demuxing and muxing

Run `bash hirsel-perf/run --rows webm_ebml_cluster_demux` on Linux x86-64-v3.
Append `/probe`, `/demux` or `/mux` to select a row. Setup builds both drivers
and checks the full valid, remuxed and malformed corpus before any row runs.

The Hirsel driver calls `media_container.webm` and `media_container.webm_probe`
from [hirsel-lang/realtime](https://github.com/hirsel-lang/realtime) at
`95266d1efeef2225556932c1f76eb533d7cdffd9`, held in [vendor](vendor/).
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
"$HOME/.cache/hirsel/self-host/hirsel" build hirsel --release \
  --package-store vendor --frozen --target-cpu x86-64-v3 --grant Args \
  --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

[Raw pairs](measurements.tsv) were collected on 2026-12-29 on `bazelbox-04`
(Intel i9-13900, physical P-core `CPU=2`, Linux 7.0.0-22-generic, `clang++`
21.1.8, Hirsel kit `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`, `x86-64-v3`).
Pair 0 warmed up; pairs 1–5 alternated engine order (ABAB). Every row recorded
`100.00%` P-core running time with `cpu_atom` uncounted.

| Row | Engine | Units | Instructions | Cycles | Branch misses | Kernel ns |
|---|---|---:|---:|---:|---:|---:|
| probe | Hirsel | 65,408 cues | 609,204,279 | 144,343,071 | 212,725 | 27,357,812 |
| probe | libwebm | 65,408 cues | 232,569,198 | 72,999,886 | 64,411 | 13,845,904 |
| demux | Hirsel | 68,180,296 B | 170,940,437 | 62,223,303 | 40,125 | 11,788,470 |
| demux | libwebm | 68,180,296 B | 269,323,869 | 112,243,801 | 85,361 | 22,891,588 |
| mux | Hirsel | 17,665,167 B | 70,839,585 | 25,891,550 | 147,326 | 7,938,370 |
| mux | libwebm | 17,665,167 B | 82,451,829 | 29,097,828 | 101,483 | 8,548,739 |

Hirsel leads `libwebm` on `demux` (0.635× instructions, 0.554× cycles, 1.94×
faster wall time) and `mux` (0.859× instructions, 0.890× cycles, 1.08× faster),
while trailing on `probe` (2.62× instructions, 1.98× cycles/wall time).

## Compiler findings

Instruction sampling (`hirsel prof exec --pmu instructions --report-frames`)
shows `hirsel.ai/media_container@1/webm/read_vint` plus its `std.cursor`
callees (`over`, `ebml_vint`, `remaining`, `take_be_n`, `peek_be`) account for
75.9% inclusive instructions in `probe` and 33.3% in `demux`:

* Direct inlining refuses every small non-recursive `std.cursor` helper taking
  `mut c: Cursor` or returning `Result[Cursor, ...]`, emitting four nested
  out-of-line calls and copying the `View[Bytes]` cursor header through the
  stack on every VINT decode. Extracted as new open vein
  [cursor-vint-helper-call](../../../mine/veins/cursor-vint-helper-call/)
  (7.96× instructions, 3.89× cycles vs GCC `-O3 -march=x86-64-v3`).
* Each non-inlined call to `std.cursor.ebml_vint` and `std.cursor.take_be_n`
  copies the unchanged `View[Bytes]` fields back to the caller on return,
  matching existing open vein
  [unchanged-view-copied-back](../../../mine/veins/unchanged-view-copied-back/)
  (origin attached).

## Limitations

* `libwebm`'s `mkvmuxer` caps track numbers at `1..127` (`uint8_t` SimpleBlock
  track VINT); generated clips stay within `1..127`.
* `mkvparser::Block` does not expose a dedicated `IsDiscardable()` getter; the
  peer reads bit 0 of the raw SimpleBlock flags byte from the same in-memory
  slice so discardable flags are checked symmetrically.
* On `probe`, part of Hirsel's instruction overhead is algorithmic inside
  `media_container/webm_probe.hirsel`: `video_probe` walks top-level Segment
  element headers sequentially and parses each `CuePoint` twice (once to count,
  once to fill), whereas `libwebm` uses `SeekHead` to jump directly to `Cues`.
