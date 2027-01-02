# H.264 parameter sets, slice starts and RTP payload headers

Run `bash hirsel-perf/run --rows h264_nal_rbsp_parse` on Linux x86-64-v3.
Append `/sps`, `/pps`, `/slice`, `/rtp` or `/refuse` to select a row. Setup
builds both drivers and checks every unit before any row runs. It needs
`cargo`, GNU Make, `tar` and `sha256sum`.

The Hirsel driver calls `media_bits.h264` from
[hirsel-lang/realtime](https://github.com/hirsel-lang/realtime) at
`8eceef0da2aad58bd56ef5cdf511970174caa93c`, held in [core/vendor](../../../../../core/vendor/).
[The peer](peer.rs) calls
[h264-reader 0.10.0](https://github.com/dholroyd/h264-reader/tree/b2c5715d20ea40d47756129c86bbaf2ed0d39e90),
built with fat LTO, one codegen unit and `-C target-cpu=x86-64-v3` from the
crates in [crates.sha256](crates.sha256).

## Rows

| Row | Hirsel | Peer |
|---|---|---|
| `sps` | `parse_sps`, `sequence`, `coded_format` | `SeqParameterSet::from_bits` |
| `pps` | `parse_pps` with the SPS it names | `PicParameterSet::from_bits` |
| `slice` | `slice_start`: the first three codes of a slice header | the same three codes with h264-reader's `BitReader` |
| `rtp` | `parse_rtp`, then `stap_next` over a STAP-A | a function in `peer.rs` |
| `refuse` | `parse_sps` or `parse_pps` on a malformed unit | the same two h264-reader calls |

The two sides do not do equal work everywhere:

* h264-reader keeps every SPS and PPS field, including scaling lists and VUI.
  Hirsel checks those fields and keeps only what its callers use.
* h264-reader has no RTP parser, so `rtp` compares a library with a function
  written for this row. Both walk a STAP-A once.
* `SliceHeader::from_bits` reads the whole slice header, so `slice` does not
  use it.

## Inputs

[corpus.rs](corpus.rs) writes each unit and, beside it, the fields it was
written from. It uses SplitMix64 seed `0x48323634` and parses nothing.

| File | Units | Contents |
|---|---:|---|
| `sps.bin` | 8,192 | 17 levels, eight profiles, scaling lists, picture order types 0 to 2, cropping, VUI with and without HRD |
| `pps.bin` | 8,192 | One for each SPS; slice groups, transform extension, scaling lists |
| `slice.bin` | 4,096 | IDR and non-IDR slices |
| `rtp.bin` | 4,096 | Single, STAP-A and FU-A payloads; about 1 in 16 is malformed |
| `refuse.bin` | 6,144 | 512 units for each of 12 SPS and PPS faults |

Slices and RTP payloads are shorter than on a wire. No row reads far into one,
and each file then fits a 2 MiB L2, so the rows time parsing and not memory.

`make check` compares [the digests](corpus.sha256). Hirsel must return the
generator's fields for every valid unit and its error for every malformed one.
h264-reader must return the same fields and refuse all of `refuse.bin`; its
errors are not Hirsel's, so only the refusal is compared.
[The package test](hirsel/laws.hirsel) puts a captured packet through the driver
and expects the fields FFmpeg reports.

## Results

[Raw pairs](measurements.tsv) are from 2026-12-29 on test host 3 (Intel
i9-13900, P-core `CPU=14`, Linux 7.0.0-22-generic, rustc 1.99.0, Hirsel kit
`243a7f4e4a1d802670a5996f8b933bb875595ead`). The engine order alternates and
pair 0 warms up. Every sample has 100.00% P-core running time and `cpu_atom`
uncounted. Files are loaded before the counters start. The table has medians
per unit, with cycles relative to the peer. `cc76b87` is the realtime revision
before the word reader, built from the same driver.

| Row | Engine | Instructions | Cycles | Branch misses | ns | Cycles vs peer |
|---|---|---:|---:|---:|---:|---:|
| sps | Hirsel | 3,038.4 | 1,037.1 | 13.662 | 217.3 | 0.49× |
| sps | h264-reader | 6,243.4 | 2,108.5 | 21.705 | 442.2 | |
| sps | Hirsel, `cc76b87` | 8,424.1 | 2,346.2 | 26.025 | 489.3 | 1.11× |
| pps | Hirsel | 1,272.2 | 375.8 | 3.998 | 78.4 | 0.47× |
| pps | h264-reader | 2,815.7 | 802.1 | 6.810 | 168.1 | |
| pps | Hirsel, `cc76b87` | 2,855.3 | 824.8 | 8.440 | 173.3 | 1.03× |
| slice | Hirsel | 378.3 | 101.4 | 0.511 | 22.8 | 0.55× |
| slice | h264-reader | 707.5 | 184.4 | 1.742 | 42.4 | |
| slice | Hirsel, `cc76b87` | 953.4 | 257.1 | 1.948 | 57.4 | 1.39× |
| rtp | Hirsel | 205.3 | 58.9 | 0.435 | 12.4 | 3.40× |
| rtp | `peer.rs` function | 73.1 | 17.3 | 0.009 | 3.7 | |
| rtp | Hirsel, `cc76b87` | 207.9 | 58.7 | 0.426 | 12.5 | 3.39× |
| refuse | Hirsel | 1,283.7 | 454.5 | 6.012 | 101.0 | 0.49× |
| refuse | h264-reader | 2,773.2 | 927.6 | 9.021 | 206.8 | |
| refuse | Hirsel, `cc76b87` | 3,485.0 | 1,046.7 | 12.218 | 230.9 | 1.13× |

To repeat the measurement, with an optional older driver at `$out/before`:

```bash
mkdir -p "$out"
hirsel build hirsel --package-store ../../../../../core/vendor --frozen \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
  --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" CPU="$CPU" measure
```

## Where the time goes

The parser at `cc76b87` made one call per bit and tested the escape state at
every byte. The current one loads up to eight bytes into a word, drops escapes
during the load, and reads an Exp-Golomb code with one leading-zero count.

`rtp` is behind. `parse_rtp` returns a 64-byte `Result`. Each return fills the
words its variant does not use with zeros
([none-writes-payload](../../../mine/veins/none-writes-payload/)), and the
caller unpacks the rest.

The table is from realtime `53df376`, where `parse_rtp` walked a STAP-A to
validate it and `stap_next` walked it again. Without the first walk `rtp` takes
0.90× the instructions and 0.89× the cycles, 2.8× the peer's cycles (medians of
seven interleaved pairs on a busy test host 3). The other rows retire the same
instructions as before.

## Earlier results

Before `config_epoch` 2 this workload did not run h264-reader. Its peer was a C
program that returned constant SPS and PPS fields and always printed
`kernel_ns` as 1, and its counts included process startup. Do not compare with
those ratios.

`corpus.c`, `peer.c`, `answers.sha256`, `sources.sha256`,
`hirsel/h264.hirsel` and the vendored realtime revision
`95266d1` remain from that version. Nothing reads them.
