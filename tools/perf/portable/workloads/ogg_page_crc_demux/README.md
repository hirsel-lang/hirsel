# Ogg page CRC-32 scan, demux and mux

Run `bash hirsel-perf/run --rows ogg_page_crc_demux` on Linux x86-64-v3.
Append `/scan`, `/demux-small`, `/demux-large` or `/mux` to select a row. Setup
builds both drivers and verifies the full corpus before any row runs.

The Hirsel driver calls `media_container.ogg` (`read`, `header`, `next`,
`open_stream`, `demux`, `write_page`) from
[hirsel-lang/realtime](https://github.com/hirsel-lang/realtime) at
`95266d1efeef2225556932c1f76eb533d7cdffd9`, held in [vendor](vendor/).
[The peer](peer.c) calls `ogg_sync_pageseek`, `ogg_sync_pageout`,
`ogg_stream_pagein`, `ogg_stream_packetout`, `ogg_stream_packetin`,
`ogg_stream_pageout`, `ogg_stream_flush` and `ogg_page_*` from
[xiph/ogg libogg 1.3.6](https://github.com/xiph/ogg/tree/be05b13e98b048f0b5a0f5fa8ce514d56db5f822).
The [Makefile](Makefile) verifies [the archive digest](sources.sha256) and
builds `libogg` and `peer.c` together with
`clang -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -flto`. Setup needs GNU Make,
clang, curl, tar, sha256sum and cmp.

## Inputs

[corpus.c](corpus.c) generates every Ogg stream, packet table and malformed
control deterministically from SplitMix64 seed `0x4f474753` using its own
textbook bitwise RFC 3533 CRC-32 (`0x04c11db7`, unreflected), independent of
both `media_container.ogg` and `libogg`. The three valid streams total
**15,759 pages** and **66,535,985 bytes (63.45 MiB)**:

| Stream | Pages | Bytes | Packets | Profile |
|---|---:|---:|---:|---|
| `small.ogg` | 12,800 | 7,559,575 | 51,181 | Low-latency Opus-style audio (200 B..1 KiB pages, 1–6 packets/page) |
| `continued.ogg` | 536 | 34,916,545 | 117 | Maximum-lacing 64 KiB pages with 100 KiB..512 KiB multi-page continued packets, 255-byte lacing runs and exact 255-multiple zero-byte terminators |
| `muxed.ogg` | 2,423 | 24,059,865 | 15,354 | Multiplexed 4-serial-number interleaved streams mixing small and multi-page continued packets |

`base.bin` holds 4 valid baseline streams (1-page, 2-page continued, 2-page
normal, 3-page normal) accepted by both drivers, and `bad.bin` holds 128 fixed
malformed controls across all 6 fault classes: 22 bad `OggS` captures, 21
non-zero versions, 22 invalid flags/BOS/EOS sequences, 21 single-bit CRC-32
corruptions, 21 sequence-number gaps and 21 truncated headers/lacing/payloads.

## Checks

Each driver checks every parsed page header (`flags`, `granule`, `serial`,
`sequence`) against the generator's expectations, compares every reassembled
logical packet byte-for-byte with `*.pkts`, re-muxes every stream from its
packet table and checks exact byte-for-byte equality (including page CRC-32)
against the original `*.ogg` files, and classifies all 4 baseline streams plus
all 128 malformed controls. `make check` requires `peer.verdicts` and
`hirsel.verdicts` to be byte-for-byte identical and verifies
[corpus.sha256](corpus.sha256).

`libogg` natively validates `OggS` capture, truncation, CRC-32, `version > 0`,
serial mismatch and sequence gaps (`ogg_stream_packetout == -1`), but does not
reject reserved header flag bits (`> 7`), `BOS+continued` (`0x03`/`0x07`),
duplicate BOS, pages after EOS or EOS with a trailing 255 lace. `peer.c`
applies those RFC 3533 invariants around `ogg_sync_pageseek` and
`ogg_stream_pagein` inside `classify_stream` for the 128 negative controls.

[The package tests](hirsel/laws.hirsel) independently verify bitwise CRC-32 and
RFC 3533 framing round-trips, multi-page exact 255×510 zero-byte terminator
reassembly, 4-way multiplexed stream demuxing and every refusal boundary.

## Timing

Each engine preloads all immutable `*.ogg` buffers and `*.pkts` arrays before
opening the FIFO-delimited measurement window (`perf.ctl`/`perf.ack`). Disk
I/O, corpus generation, oracle hashing and startup stay outside the window:

* `scan`: page header + CRC-32 validation over all 15,759 pages (66,535,985 B).
* `demux-small`: 4 passes of full packet reassembly over `small.ogg` (51,200 pages, 30,238,300 B).
* `demux-large`: full packet reassembly over `continued.ogg` + `muxed.ogg` (2,959 pages, 58,976,410 B).
* `mux`: packet-to-page framing + CRC-32 sealing over all 3 streams (15,759 pages, 66,535,985 B).

```bash
mkdir -p "$out"
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release \
  --package-store vendor --frozen --target-cpu x86-64-v3 --grant Args \
  --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

[Raw ABAB pairs](measurements.tsv) were collected on 2026-12-29 on bazelbox-03,
an i9-13900, physical P-core CPU 0, Linux 7.0.0-22-generic, perf 7.0.14, with
Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead` and clang 21.1.8. Pair 0
warmed up; even pairs ran Hirsel first and odd pairs ran libogg first. The
table shows medians across pairs 1–5. `cpu_core` counters ran 100.00% of the
window and `cpu_atom` stayed `<not counted>`. The host was shared during the
run: instruction and branch counts are deterministic, while cycles varied by up
to 20% and kernel wall time by up to 145% within a row, so read cycles and wall
time as indicative.

| Row | Engine | Instructions | Cycles | Branches | Branch misses | Kernel ns |
|---|---|---:|---:|---:|---:|---:|
| scan | Hirsel | 396,387,119 | 134,969,635 | 22,634,937 | 54,183 | 42,310,774 |
| scan | libogg | 221,127,315 | 136,144,211 | 9,008,523 | 49,942 | 44,371,520 |
| demux-small | Hirsel | 238,675,894 | 92,719,027 | 20,770,268 | 399,435 | 29,617,460 |
| demux-small | libogg | 140,155,159 | 84,733,848 | 11,136,454 | 324,678 | 27,656,831 |
| demux-large | Hirsel | 364,560,438 | 136,228,620 | 22,328,763 | 35,952 | 41,021,985 |
| demux-large | libogg | 199,891,609 | 155,010,617 | 8,729,705 | 33,791 | 64,441,870 |
| mux | Hirsel | 458,177,187 | 189,976,475 | 34,801,039 | 214,962 | 120,374,488 |
| mux | libogg | 245,084,007 | 196,561,163 | 14,151,546 | 157,680 | 116,566,633 |

## Compiler findings

`media_container/ogg.hirsel:crc_bytes` accounted for **95.9%** of sampled
cycles on `scan`, **68.9%** on `demux-small`, **77.4%** on `demux-large` and
**68.5%** on `mux` (AVX2 `memcpy` took 14.8% on `demux-large` and 16.6% on
`mux`). Hirsel executes 1.70x–1.87x more instructions and 1.87x–2.56x more
branches than libogg despite using slicing-by-16 vs libogg's slicing-by-8
because of two compiler gaps inside `crc_bytes`:

* **Subrange word-load and subtraction checks in `while hi - at >= 16`**:
  `crc_bytes` emits a loop-invariant `len < 8` check, two per-step bounds
  checks (`at <= len - 8` and `at + 8 <= len - 8`) and a checked-subtraction
  underflow branch (`hi - at`) on every 16-byte iteration — 5 branches per
  iteration instead of 1. Recorded as another origin of
  [subrange-word-loop-check](../../../mine/veins/subrange-word-loop-check/).
* **Unfolded indexed `u32` table loads into `xor`**: each of the 15
  `^ CRC[offset + ((word >> shift) & 255)]` lookups in `crc_bytes` emits a
  separate 32-bit load into a register followed by a 64-bit register `xor`
  (`mov disp(%base,%idx,4), %reg32; xor %reg64, %acc64`) instead of folding the
  indexed load directly into `xor disp(%base,%idx,4), %acc32`, plus
  `mov + shr + movzbl` per byte instead of high-byte extraction. Recorded as
  new open vein [x64-xor-table-load](../../../mine/veins/x64-xor-table-load/).
* **Secondary detail**: on `--target-cpu x86-64-v3`, `list.word_be` emits
  `mov + mov + bswap` instead of `movbe` (2 loads per 16 bytes, ~2% of `scan`
  instructions; not broken out into a separate vein).
