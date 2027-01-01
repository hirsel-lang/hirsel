# SCALE compact wire codec

Run `bash hirsel-perf/run --rows scale-compact-wire-codec` from a portable
bundle. The four rows decode ledger batches, size and encode them, round-trip
compact integer pairs and reject malformed batches.

## Sources and reproduction

[Hirsel SCALE 1.1.2](https://github.com/hirsel-lang/scale/blob/16b6fefbee9cda646b777d5d64d8ec12fba8b33e/src/scale.hirsel)
supplies the scoped reader, writer, compact codes, wide integers and vector
codecs. At that revision run `hirsel pack . --frozen -o /tmp/scale.hpkg`
in the upstream checkout to reproduce [the archive](package/scale.hpkg).
The [lock](hirsel.lock) pins its package root and [package.sha256](package.sha256)
pins the archive to `fc4678b58a6668a4c8d25808f3dd8d4977926f1531f4dff816132f0406559036`.

The [Rust driver](peer.rs) uses
[parity-scale-codec 3.8.0](https://github.com/paritytech/parity-scale-codec/tree/0972cd7582288e38f6070ff4564f2d050f0dd1ad)
with bitvec and depth tracking. The [Makefile](Makefile) fetches missing
sources, checks [their SHA-256 digests](sources.sha256) and builds directly
with rustc. The driver and parity use
`--edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

From the Hirsel checkout on x86-64-v3 Linux, set `HIRSEL` to the shared compiler.

```bash
w=$PWD/tools/perf/portable/workloads/scale-compact-wire-codec
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

Linux CI discovers [the package laws](hirsel/laws.hirsel) through
`ci-check portable-laws` with `--frozen --package-store core/vendor`.

## Frozen corpus and oracle

SplitMix64 starts at `0x5343414c`. Each of 256 batches has 1,536 entries.
Each entry holds a compact unsigned 64-bit nonce and 128-bit magnitude,
fixed-width u128 credit and i128 debit, a Boolean and a single-byte
`OptionBool`. Boundary cases include 63/64, 16,383/16,384, the transition
at 2³⁰ and both unsigned maxima. The other pairs cycle through all four
modes, including little-endian payloads of 4 through 8 or 16 bytes.
Each batch adds a UTF-8 label, 31,400 payload bytes, 1,017 through 1,024
bits in Lsb0 order with zero padding, and a binary tree. The batch index
modulo 49 gives its depth. At each fork one child is a leaf and a random bit
chooses which child continues.

* `values.bin` contains 31,453,032 bytes of independently serialized input
  fields. Lengths and counts use little-endian u32. Both compact fields
  expand to their full widths. The dump preserves the 128-bit sign bits,
  option tags, packed words, preorder node tags and every u64 leaf.
  SHA-256 is `2ed4b3daad72ffc3fcfd95a40bd07e75cb76471b36fdd1ba128e640ad4a7b00d`.
* `canonical.bin` contains 25,162,856 bytes of parity-encoded batches
  including a little-endian u32 frame size per batch. SHA-256 is
  `aa77767e8901939a914fdf6fd6b6c795cd88da9a07df7872d3c72d1654a9970e`.
* `compact.bin` contains the same 393,216 pairs as 256 framed SCALE vectors
  in 3,149,056 bytes.
* `malformed.bin` contains 256 frames in 42,288 bytes. There are 32 each
  with overlong compact u64, zero-extended compact u128, trailing data,
  short payloads, malformed UTF-8, invalid Boolean, invalid option tag or
  depths 49 through 80. The last group contains complete trees.

[The Hirsel driver](hirsel/main.hirsel) decodes parity's bytes, compares
every field against the dump, checks each pair against its ledger entry,
and verifies each size against its encoding. Parity decodes both Hirsel
outputs, compares them with regenerated native values and re-encodes them.
Both decoders must refuse every negative frame. Three byte comparisons
cover the two encodings and the ordered rejection vector. [Eight SHA-256
checks](answers.txt) pin all four inputs and the outputs of both drivers.

## Matched counters

With an idle P-core under the performance governor, run
`make -C "$out" -f "$w/Makefile" CPU=4 measure`. Each driver preloads its
frames and reserves the output container before enabling perf through the
control and acknowledgment FIFOs. Startup, corpus generation, file I/O,
field dumps and hashes are outside the measured windows.

* Decode retains all the results. Hirsel counts the outer read in its
  depth budget of 49. Parity counts 48 boxed descents.
* Encode starts from decoded values. The pinned library's opaque
  [Writer](https://github.com/hirsel-lang/scale/blob/16b6fefbee9cda646b777d5d64d8ec12fba8b33e/src/scale.hirsel#L183)
  creates its own byte list. Both drivers therefore preallocate the final
  framed output and time the size pass, owned per-batch encoding, length
  check and copy into that output. Per-batch allocations are included.
* Compact decodes and re-encodes each pair vector, including disposal
  of the temporary pairs and encoded bytes.
* Reject appends one outcome byte per input over 128 passes. Both drivers
  check all 32,768 outcomes after disabling counters.

### Earlier measurements with SCALE 1.1.0

The [raw readings](measurements.tsv) and profile below used
[SCALE 1.1.0](https://github.com/hirsel-lang/scale/blob/996300c810237fc71a490be8ee8eb08de904afe0/src/scale.hirsel)
on test host 5 on 2026-12-29,
Linux 7.0.0-22-generic, perf 7.0.14, Intel Core i9-13900, CPU 2. It and
its sibling 3 were idle before measurement, and the sibling was 2% busy
during it. The governor was `performance`. All four user events ran at 100%
on cpu_core with cpu_atom reporting `<not counted>`. Each row ran six interleaved pairs in Hirsel then parity
order. Pair 0 warmed up. The tables give independent medians over pairs
1 through 5, with Hirsel divided by parity.

| Row | H cycles | Parity cycles | Ratio | H instructions | Parity instructions | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| Decode | 90,726,549 | 31,542,351 | 2.876 | 245,391,441 | 88,034,098 | 2.787 |
| Size and encode | 62,192,790 | 43,358,285 | 1.434 | 236,504,318 | 94,221,155 | 2.510 |
| Compact | 45,648,808 | 20,081,128 | 2.273 | 187,155,579 | 97,705,809 | 1.916 |
| Reject | 34,897,361 | 31,715,742 | 1.100 | 122,025,228 | 128,117,581 | 0.952 |

| Row | H branches | Parity branches | Ratio | H misses | Parity misses | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| Decode | 35,501,466 | 11,750,399 | 3.021 | 237,370 | 30,820 | 7.702 |
| Size and encode | 43,771,819 | 16,824,746 | 2.602 | 70,603 | 10,578 | 6.675 |
| Compact | 31,126,486 | 14,809,346 | 2.102 | 61,033 | 3,939 | 15.495 |
| Reject | 19,440,522 | 26,548,593 | 0.732 | 141,994 | 167,194 | 0.849 |

Both releases targeted x86-64-v3. The shared Hirsel kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead`. The release and its
`--prof-markers` twin compared byte for byte, SHA-256
`c611d1228c5e14d6f00a46030ef5f849320acb9b7eb1d00d0a4aefbcf7873152`.
Rustc 1.99.0 (`b940084d7eb6a299eb4bfeb8e34901bc051e7ac4`, LLVM 23.1.1)
produced peer SHA-256
`8d4b4aedbfb777a84cac596a3326c4328883780d7de065bde6db3a95885f718d`.

## Where the instructions go

SCALE 1.1.0 reads a compact by loading words and masking them. Like parity
it holds a 128-bit magnitude in place, where 1.0.1 built a 16-byte list for
each one. Shares below are user-mode instruction samples of this binary,
attributed through its DWARF.

* **Decode** spends 32% in `entry`, 11% pushing entries in `array`, 9% in
  `compact`, 8% in `option_bool` and 6% in each of `compact_u128` and
  `boolean`. This kit does not inline a function that takes a
  `mut Reader`, so each of the six fields is a call that also [copies the
  unchanged view back](../../../mine/veins/unchanged-view-copied-back/).
* **Size and encode** spends 17% in `put_compact`, 16% in `put_integer` and
  13% in `put_words`. Every put checks the byte budget and the list's
  capacity. Parity's encoder checks only the capacity.
* **Compact** spends 16% in `compact`, 14% in `compact_u128`, 11% in
  `put_integer` and 10% in `put_compact`. Neither side allocates per
  magnitude.
* **Reject** spends 28% in `node` and 21% in the scoped `read` that charges
  each level of the tree. Hirsel executes fewer instructions than parity
  here.

## Three compiler reductions

SCALE 1.0.1 and the kit of that time led to three reductions. The addresses
are from that binary.

* [Shift and tag](../../../mine/veins/x64-shift-or-tag/) isolates
  `(x << 2) | 1`. Hirsel shifts, copies and ORs at `0x13cd1`. Parity
  emits one scaled `lea` at `0x16872`, as does GCC in the reduction.
* [Length tag](../../../mine/veins/x64-compact-length-tag/) isolates
  `(width - 4) * 4 + 3` at `0x187c5`. For widths 5 through 12 Hirsel
  drops the narrowing guard but keeps the bias, subtraction, shift and
  addition. GCC folds the arithmetic into a scaled address with offset 7.
* [Trailing zero bytes](../../../mine/veins/x64-byte-zero-scan/) isolates
  the reverse scan at `0x187a8`. Hirsel loads and widens a byte, tests a
  register and branches. GCC uses `cmpb` on memory and also unrolls the
  bounded scan. Its ratio includes both effects.

[Raw reductions](reductions.tsv) were taken on test host 3, CPU 4, governor
`performance`, with kit `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1` and
GCC 15.2.0 `-O3 -march=x86-64-v3 -ffp-contract=off`. Each reduction uses a loop-carried rotate and add. Seven pairs alternated the
starting arm at 10,003, 16,010,003 and 32,010,003 iterations. All 63
pairs printed identical final words. Whole-process counters include the
pinning wrapper. The miner's `veins.evaluate` verified ordered output,
linearity and ratios for all three reductions. The smaller adjacent
median difference divided by the larger exceeded 0.998 for each counter
and arm. The ratios divide Hirsel's outer median difference by GCC's.
They describe the reduction loops only.

| Reduction | H instructions/iteration | GCC instructions/iteration | Instruction ratio | Cycle ratio |
|---|---:|---:|---:|---:|
| Shift and tag | 8 | 6 | 1.333334 | 1.036070 |
| Length tag | 11 | 7 | 1.571429 | 1.711344 |
| Trailing zero bytes | 45.996 | 28.498 | 1.614024 | 1.091702 |
