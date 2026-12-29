# SCALE compact wire codec

Run `bash hirsel-perf/run --rows scale-compact-wire-codec` from a portable
bundle. The four rows decode ledger batches, size and encode them, round-trip
compact integer pairs and reject malformed batches.

## Sources and reproduction

[Hirsel SCALE 1.0.1](https://github.com/hirsel-lang/scale/blob/8043aa7c8338ab2f774eaa56b212b330d05f5d0e/src/scale.hirsel)
supplies the scoped reader, writer, compact codes, wide integers and vector
codecs. At that revision run `hirsel pack . --frozen -o /tmp/scale.hpkg`
in the upstream checkout to reproduce [the archive](package/scale.hpkg).
The [lock](hirsel.lock) pins its package root and [package.sha256](package.sha256)
pins the archive to `8ba59e26dcee8028ec63fd7949307a5e90086c4db49347befd707b3811c630d5`.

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
  [Writer](https://github.com/hirsel-lang/scale/blob/8043aa7c8338ab2f774eaa56b212b330d05f5d0e/src/scale.hirsel#L162)
  creates its own byte list. Both drivers therefore preallocate the final
  framed output and time the size pass, owned per-batch encoding, length
  check and copy into that output. Per-batch allocations are included.
* Compact decodes and re-encodes each pair vector, including disposal
  of the temporary pairs and encoded bytes.
* Reject appends one outcome byte per input over 128 passes. Both drivers
  check all 32,768 outcomes after disabling counters.

[Raw readings](measurements.tsv) were collected on bazelbox-03 on 2026-12-29,
Linux 7.0.0-22-generic, perf 7.0.14, Intel Core i9-13900, CPU 4 in
`hirsel_perf.slice`. CPU 4 and its sibling 5 were idle before measurement.
The governor was `performance` and an exit trap restored `powersave`.
All four user events ran at 100% on cpu_core with cpu_atom reporting
`<not counted>`. Each row ran six interleaved pairs in Hirsel then parity
order. Pair 0 warmed up. The tables give independent medians over pairs
1 through 5, with Hirsel divided by parity.

| Row | H cycles | Parity cycles | Ratio | H instructions | Parity instructions | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| Decode | 226,039,658 | 33,900,356 | 6.668 | 697,917,550 | 88,034,099 | 7.928 |
| Size and encode | 115,409,363 | 43,971,369 | 2.625 | 421,917,174 | 94,221,155 | 4.478 |
| Compact | 153,550,069 | 20,510,922 | 7.486 | 604,949,676 | 97,705,808 | 6.192 |
| Reject | 57,268,259 | 32,024,150 | 1.788 | 167,720,215 | 128,117,577 | 1.309 |

| Row | H branches | Parity branches | Ratio | H misses | Parity misses | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| Decode | 122,710,151 | 11,750,400 | 10.443 | 339,998 | 30,244 | 11.242 |
| Size and encode | 86,209,435 | 16,824,746 | 5.124 | 283,137 | 11,167 | 25.355 |
| Compact | 124,784,553 | 14,809,345 | 8.426 | 166,534 | 3,604 | 46.208 |
| Reject | 27,161,488 | 26,548,589 | 1.023 | 164,654 | 160,299 | 1.027 |

Both releases targeted x86-64-v3. The shared Hirsel kit was
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`. The release and its
`--prof-markers --emit-evidence --json` twin compared byte for byte,
SHA-256 `27817f532a53c08a2ae0a490b79fc13c6fa928bc293b981d53d66e0aca26a076`.
Rustc 1.99.0 (`b940084d7eb6a299eb4bfeb8e34901bc051e7ac4`, LLVM 23.1.1)
produced peer SHA-256
`67389586e26c2dd9a318ce12f51e52063076ab8761731b485bca2349ee9c8195`.

## Profiles and x86-64-v3 assembly

The 199 Hz `hirsel prof exec` captures resolved full DWARF but throttled
after just 23, 25, 11 and 6 samples in row order. For a closer look, each
row ran 144 more times for Hirsel and 24 for parity on CPU 4 with the same
governor and FIFO window, using `perf record -D -1 -e cpu_core/cycles/u -c 100003`.
All invocations matched the scored digests. Resolve the file offsets from
`perf script -F ip,sym,dso,dsoff` with the twin's DWARF and inspect
`objdump -d --no-show-raw-insn` on each release. Sample skid and throttling
limit precision. The counts below are sampled addresses.

* **Decode** mapped 8,570 of 8,820 samples to Hirsel. Of those, 1,360
  were in `span`, 1,056 in `tag`, 842 in `compact_bytes` and 824 in
  `entry`. The scoped sequence calls `entry` directly at `0x1673b`.
  Calls at `0x18141` and `0x181fd` read the fixed-width integers through
  16-byte spans. At `0x16d8b` and `0x17c94` the reader copies three
  unchanged view words back, matching [the existing view
  reduction](../../../mine/veins/unchanged-view-copied-back/). Parity
  had 130 of 346 samples in the batch decoder and 80 in the compact pair
  decoder. Its fixed integers use four word loads at `0x26cf1..0x26d15`.
* **Encode** had 1,244 of 3,382 samples in `put_compact_bytes` and 240 in
  `put_compact`. The first trims high zero bytes and reconstructs short
  values in a byte loop at `0x18740`. Parity had 139 of 340 samples in
  the pair encoder. It holds a native u128 in two halves and uses
  `lzcnt` at `0x16a2b` and `0x16a33` to determine width.
* **Compact** mapped 4,821 of 4,824 samples to Hirsel, including 931 in
  `compact_bytes`, 651 in `list_reserve` and 220 in `free_list`.
  At `0x193c0..0x19403` even a short value becomes a 16-byte owned list
  with a capacity test on each push. Parity had 61 of 143 samples in
  pair encoding and 57 in decoding. Its decoder dispatches on the low
  two bits at `0x16cd0..0x16ce2` and returns native scalar values.
  Per-magnitude allocation follows from the chosen library representation.
* **Reject** mapped 1,909 of 1,910 samples to Hirsel, including 454 in
  `tag`, 292 in `node` and 269 in the scoped read helper. The node frame
  reserves `0x250` bytes and the helper recurses at `0x170ab`. Parity had
  42 of 187 samples in boxed decode and 36 in node decode. Both reserve
  `0x30` bytes plus saved registers. The box helper checks depth at
  `0x17de4` before allocating and descending. Representation, allocation
  order and error cleanup differ across the two implementations.

### Three compiler reductions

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

[Raw reductions](reductions.tsv) use the same host, P-core, governor and
kit with GCC 15.2.0 `-O3 -march=x86-64-v3 -ffp-contract=off`. Each
reduction uses a loop-carried rotate and add. Seven pairs alternated the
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
