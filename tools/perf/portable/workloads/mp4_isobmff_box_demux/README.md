# MP4/ISOBMFF Box Demux, Sample-Table Indexing, CMAF/fMP4 and Muxing

Compares `hirsel.ai/media_container@1` (`mp4.hirsel`, `mp4_init.hirsel`, `mp4_vod.hirsel`,
`mp4_tables.hirsel`, `mp4_sidx.hirsel`, `mp4_faststart.hirsel`, pinned at
`hirsel-lang/realtime` commit `95266d1efeef2225556932c1f76eb533d7cdffd9`) against
`axiomatic-systems/Bento4` v1.6.0-641 (`dc264854d1f76c370b65b18d9f303a95f7f21ab1`,
`AP4_File`, `AP4_AtomSampleTable`, `AP4_MovieFragment`, `AP4_TrunAtom`, `AP4_SidxAtom`,
and `AP4_SegmentBuilder`), built with
`clang++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -flto`.

## Corpus and Parity Oracle

Generated deterministically from SplitMix64 seed `0x4d503431` and frozen by
[`corpus.sha256`](corpus.sha256) (196 files):

- **40 VOD MP4 clips (`clip0.mp4`–`clip39.mp4`, 60,088,155 bytes, 878,825 samples across 80 tracks):**
  20 `moov`-first and 20 faststart `mdat`-first clips pairing H.264 (`avc1`) or AV1 (`av01`) video
  with AAC (`mp4a`) or Opus (`Opus`) audio, each with 10,000+ samples per track, dense
  `stts`/`ctts` (v0 unsigned and v1 signed)/`stsc`/`stsz` (fixed and variable)/`stco`/`co64`/`stss`
  tables, edit lists (`elst`), and split `mdat` boxes.
- **24 CMAF/fMP4 fragmented streams (`clip40.mp4`–`clip63.mp4`, 41,190,354 bytes):**
  `ftyp`/`moov`/`mvex`/`trex`, v0/v1 `sidx`, and 16–24 `moof`/`mfhd`/`traf`/`tfhd`/`tfdt`/`trun`/`mdat`
  fragments with mixed `trex`/`tfhd`/`trun` default-inheritance combinations, v0/v1 `trun` CTOs,
  and 64-bit decode times. Total across all 64 valid clips: **101,278,509 bytes (96.59 MiB)**.
- **24 fMP4 mux queues (`mux_queue.bin`, 28,281,632 sample payload bytes):**
  single-track video and audio fragment queues muxed via `write_init`/`write_fragment`/`write_sidx`
  and Bento4 `AP4_SegmentBuilder`/`AP4_SidxAtom`.
- **128 malformed negative controls (`bad0.mp4`–`bad127.mp4`):**
  64 VOD and 64 fMP4/SIDX inputs covering zero/overflow 64-bit `largesize`, truncated boxes,
  truncated `trun` sample counts, OOB `mdat`/`stco`/`co64` offsets, invalid `sidx` reference counts,
  and excessive/cyclic container nesting.

`make check` verifies exact byte-for-byte verdict equality across all 8 oracle pairs:
generator vs Bento4 vs Hirsel across all 64 valid clips + 128 rejected controls,
Hirsel `faststart` `moov`-relocation on all 20 `mdat`-first clips cross-verified by Bento4,
and self-demux + cross-demux parity across all 24 muxed fMP4 streams.

## Timed Rows

All timed loops preload immutable clip buffers and sample queues in memory and wrap only the
kernel loop in the `perf stat --control=fifo` window:

- **`vod`** (1 pass, 878,825 samples): `video_probe` + `vod_samples` vs `AP4_File(moov_only)` +
  `AP4_AtomSampleTable::GetSample` across all 40 VOD clips (`crc = 3330651266`).
- **`fmp4`** (12 passes, 494,284,248 bytes): `read_init` + `read_sidx` + `read_fragment` vs
  `AP4_File` + `AP4_SidxAtom` + `AP4_MovieFragment`/`AP4_TrunAtom` with direct `mdat` skip
  across all 24 CMAF clips (`crc = 2482088749`).
- **`mux`** (4 passes, 113,126,528 payload bytes): `write_init` + `write_fragment` + `write_sidx`
  vs `AP4_SegmentBuilder` + `AP4_SidxAtom` into pre-allocated buffers (`crc = 2783712072`).

## Measurements (Pinned Physical P-Core ABAB)

Recorded in [`measurements.tsv`](measurements.tsv) on Intel Core i9-13900 (`x86-64-v3`,
`taskset -c 8` physical P-core, `cpu_core` `100.00%` running, `cpu_atom` `<not counted>`,
6 interleaved pairs with pair 0 warmup, medians of pairs 1–5):

| Row | Units | Hirsel insns | Bento4 insns | Insn ratio (H/B) | Hirsel cycles | Bento4 cycles | Cycle ratio (H/B) | Hirsel ns | Bento4 ns | Wall ratio (H/B) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vod` | 878,825 samples | 323,378,411 | 750,121,131 | 0.431× | 110,139,201 | 499,811,264 | 0.220× | 25,931,053 | 117,701,065 | 0.220× |
| `fmp4` | 494,284,248 bytes | 167,611,283 | 299,753,206 | 0.559× | 84,750,375 | 407,048,187 | 0.208× | 19,874,247 | 98,115,587 | 0.203× |
| `mux` | 113,126,528 bytes | 31,397,502 | 89,917,900 | 0.349× | 56,475,867 | 86,319,597 | 0.654× | 21,664,740 | 28,558,428 | 0.759× |

## Compiler Findings

Profiling Hirsel on `vod`, `fmp4`, and `mux` (`hirsel prof exec --pmu instructions`) and
disassembling the hot loops identified two compiler codegen gaps:

1. **`x64-u32-bswap-wide` (new vein):** On every big-endian `u32` word read (`list.word_be` in
   `mp4_tables/visit_samples` line 308) and write (`list.put_word_be` in `mp4/write_fragment`
   line 333), Hirsel widens the 32-bit byte swap to 64-bit `bswap %r64` followed by `shr $0x20`
   instead of 32-bit `bswap %r32` (or `movbe` on `x86-64-v3`). Isolated repro:
   `tools/perf/mine/veins/x64-u32-bswap-wide/` (1.182× instructions, 1.220× cycles vs GCC).
2. **`reserved-push-loop` (existing vein):** `mp4/write_fragment` checks `list.capacity(out) < prefix`
   before the `trun` sample loop, yet each of the four `list.put_word_be` calls per sample still
   reloads `len`/`cap`/`ptr` from the list header and branches on remaining capacity.

## Limitations

- Single-threaded in-memory parsing and muxing; file I/O, network transport, and elementary-stream
  codec decoding are excluded from the timed window.
- Faststart `moov` relocation is verified for byte-exact metadata/sample parity across all 20
  `mdat`-first clips in `check`, while `vod` times `video_probe` + `vod_samples` directly so both
  engines execute an identical API contract.
