# Ogg page CRC-32 scan, demux and mux

Run `bash hirsel-perf/run --rows ogg_page_crc_demux` on Linux x86-64-v3.
Append `/scan`, `/demux-small`, `/demux-large` or `/mux` to select a row. Setup
builds both drivers and verifies the full corpus before any row runs.

The Hirsel driver calls `media_container.ogg` (`read`, `header`, `next`,
`open_stream`, `demux`, `write_page`) from
[hirsel-lang/realtime](https://github.com/hirsel-lang/realtime) at
`8eceef0da2aad58bd56ef5cdf511970174caa93c`, held in [core/vendor](../../../../../core/vendor/).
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
"$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel \
  --package-store ../../../../../core/vendor --frozen --target-cpu x86-64-v3 --grant Args \
  --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

[Raw ABAB pairs](measurements.tsv) were collected on 2026-12-29 on test host 3,
an i9-13900, physical P-core CPU 14, Linux 7.0.0-22-generic, perf 7.0.14, with
Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead` and clang 21.1.8. Pair 0
warmed up; even pairs ran Hirsel first and odd pairs ran libogg first. The
table shows medians across pairs 1–5. `cpu_core` counters ran 100.00% of the
window and `cpu_atom` stayed `<not counted>`. Cycles varied by up to 1.3% within
a row, except Hirsel's `demux-large` and `mux` (7%).

| Row | Engine | Instructions | Cycles | Branches | Branch misses | Kernel ns | Cycles / libogg |
|---|---|---:|---:|---:|---:|---:|---:|
| scan | Hirsel | 122,507,176 | 40,468,978 | 8,271,099 | 63,344 | 11,213,518 | 0.300 |
| scan | libogg | 221,127,312 | 134,868,527 | 9,008,520 | 49,124 | 36,770,881 | 1.000 |
| demux-small | Hirsel | 127,620,206 | 42,985,821 | 14,790,864 | 423,546 | 13,674,267 | 0.569 |
| demux-small | libogg | 140,156,470 | 75,480,351 | 11,136,729 | 311,707 | 22,647,488 | 1.000 |
| demux-large | Hirsel | 118,444,421 | 53,159,196 | 9,459,780 | 36,276 | 15,414,605 | 0.356 |
| demux-large | libogg | 199,891,607 | 149,169,638 | 8,729,703 | 33,349 | 54,326,091 | 1.000 |
| mux | Hirsel | 187,945,496 | 77,732,162 | 20,972,032 | 198,517 | 23,467,279 | 0.440 |
| mux | libogg | 245,084,027 | 176,527,357 | 14,151,544 | 137,410 | 63,151,833 | 1.000 |

`media_container` at `95266d1e` looked 16 bytes up in tables per step and took
0.99× (`scan`), 1.09× (`demux-small`), 0.88× (`demux-large`) and 0.97× (`mux`)
of libogg's cycles in the first recorded run. The current version folds pages
64 bytes at a time with carry-less multiplication, so both engines compute the
same checksum with different methods: libogg 1.3.6 has only the table method.
The fold needs PCLMULQDQ, which `x86-64-v3` does not include; libogg does not use it.

## Compiler findings

In a local profile, `media_container/ogg.hirsel:crc_from` takes about 91% of
`scan` cycles, 43% of `demux-small`, 49% of `demux-large` and 35% of `mux`. Its
helper `crc_block` takes another 21% of `demux-small`, where short pages leave
more bytes to the tables. `memcpy` takes about 38% of `demux-large` and 31% of
`mux`.

* **Vector sums moved through integer registers and the stack**: in the loop
  `while to - at >= 64`, each sum's halves go to integer registers and back for
  every `simd.clmul`, and the products and reversed input are stored on the
  stack. A repro takes 2.7 times the cycles of gcc's code. Recorded as
  [x64-carryless-lanes-spilled](../../../mine/veins/x64-carryless-lanes-spilled/).
* **Range tests on every load**: the same loop tests each of its four loads
  although its condition covers them. Recorded as an origin of
  [subrange-word-loop-check](../../../mine/veins/subrange-word-loop-check/).
* **Table loads not folded into `xor`**: each of the 15 `^ CRC[...]` lookups in
  `crc_block` loads into a register before the `xor`. Recorded as
  [x64-xor-table-load](../../../mine/veins/x64-xor-table-load/).
