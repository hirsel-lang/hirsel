# Bit packing, deltas and varints

Ten single-threaded rows encode or decode 16,384 packets with 32 records each.
The Hirsel library is [bitpack](https://github.com/hirsel-lang/bitpack/tree/4b858f7e516a58a64594ba68a963a85dbf99d882)
1.1.3, packaged with `hirsel pack . --frozen` at that revision. The archive
and MIT license are in [package](package/). The lock pins the archive root.

## Reproduce

Run `bash hirsel-perf/run --rows bitpack_varint_delta_stream` in an unpacked
portable bundle. To run just the interoperability check from the repository root, use the following commands.

```bash
w=$PWD/tools/perf/portable/workloads/bitpack_varint_delta_stream
out=$(mktemp -d)
(cd "$w" && "$HIRSEL" build hirsel --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel")
make -C "$out" -f "$w/Makefile" check
```

The first build fetches [Yojimbo 1.17.1](https://github.com/mas-bandwidth/yojimbo/tree/15dd2488d17ff21d0b6d5c1579485ae80aa63b07)
into a new `upstream` directory in the setup. The Makefile checks the Git
revision and the SHA-256 of `serialize/serialize.h`. Only this self-contained
header is used. To build offline, stage a clean checkout at that revision in
`$out/upstream`. The C++ driver builds with
`g++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3`.

## Corpus and oracle

The peer generates the corpus during setup. Each record uses six consecutive
SplitMix64 outputs starting at seed `0x42495450`. The 64-byte little-endian
record contains the raw value, field width, signed bounded value, baseline,
updated value, coordinate and four quaternion components (all 32-bit), then
three 64-bit integers. Each wire file has a little-endian u32 byte count before
each packet, including the last. The five framed streams total 17,420,787 bytes.
[corpus.sha256](corpus.sha256) covers the input records, every framed stream,
decoded fields and the malformed cases. [laws.hirsel](hirsel/laws.hirsel)
checks independent small wire examples, rounding, latching and the digest.

| Rows | Peer | Encoding and comparison |
|---|---|---|
| `bits-*` | Yojimbo serialize | `WriteStream` and `ReadStream` use `BitWriter` and `BitReader` for 1–32 unaligned bits and one integer in [−32768, 32767] per record. Both sides pad to a byte with zeroes at packet end. The reader gets eight extra accessible bytes outside the counted payload, as its API requires. Each implementation reads the other's packets. |
| `delta-*` | plain C++ loop | One changed bit, followed on change by a selector for a five-bit signed offset or a full 16-bit biased value. Small magnitudes 1–16 store magnitude minus one above the low sign bit. The four generation choices are unchanged, positive step, negative step and replacement. |
| `quant-*` | plain C++ loop | Coordinates from −1 to 1 in steps of 1/128. Both sides round to the nearest 1/8, halfway toward the larger code. Hirsel builds the grid once with `float_spec`. Compare the five-bit integers on the wire, then every decoded binary32 bit. |
| `quat-*` | plain C++ loop | Unit rotations with up to two nonzero components, varying axes and signs. Normalize, drop the largest absolute component, flip its sign to positive and store its two-bit index. Encode the other three on [−1/√2, 1/√2] with 10 bits each, nearest with ties upward. Hirsel also checks adjacent rounding choices when maximum error exceeds half a step. The peer uses independent nearest rounding for this corpus. Compare all four reconstructed binary32 components including the positive square root. |
| `varint-*` | plain C++ loop | [DWARF 5 §7.6](https://dwarfstd.org/doc/DWARF5.pdf) ULEB128 and SLEB128 followed by another ULEB128 of a zigzag-mapped signed integer. A quarter of records on average use small magnitudes. Both readers reconstruct all three 64-bit values, including sign extension and inverse zigzag. |

Setup compares each packed byte and the decoded fields in order. It also checks
128 short buffers of one to three bytes and 128 spare bounded codes above 128.
Yojimbo's checked stream preserves the first refusal reason. Hirsel returns
`Truncated` or `OutOfRange` on the first attempt and `Truncated` on the next
one-bit read, with `is_failed` still true. The rejection checks run only in setup. All timed Yojimbo reads use the
checked stream interface.

Each sample preloads records and, for reads, peer packets. Output buffers are
reserved before the clock and the perf FIFO window. The kernel writes the
packet payloads or appends the decoded fields. Hirsel uses the public bitpack
writers and readers, including their validation. C++ writes fixed packet storage
and appends decoded fields to a reserved vector. Framing, byte comparison against
the setup files, FNV-1a reporting, corpus generation and process startup are
outside the window. A unit is one record, except that varint rows count each
of the three integers separately.

## Smoke on 29 December 2026

AMD EPYC 7401P, logical CPU 46, GCC 15.2, shared compiler kit
`243a7f4e4a1d802670a5996f8b933bb875595ead`. The kit predates `c987ede2e92`,
`34ce586d276` and `5c24fc10537`. One warm-up pair and five measured pairs
alternated order on the same core. Each cell gives the median **Hirsel / peer**
for the entire row, with `instructions:u` and `cycles:u` counted by FIFO-controlled
`perf stat`. These are smoke observations only. The shared host was busy and
idle-box, drift and freshness requirements were unverified.

| Row | ms | Million instructions | Million cycles |
|---|---:|---:|---:|
| bits-pack | 15.79 / 6.18 | 56.74 / 12.33 | 40.20 / 15.40 |
| bits-unpack | 36.86 / 13.52 | 187.36 / 32.46 | 84.34 / 25.28 |
| delta-pack | 23.92 / 7.46 | 93.39 / 18.76 | 60.98 / 19.02 |
| delta-unpack | 48.53 / 9.84 | 275.61 / 26.45 | 121.15 / 22.57 |
| quant-pack | 10.17 / 5.14 | 69.14 / 14.91 | 25.52 / 12.66 |
| quant-unpack | 29.52 / 5.65 | 135.39 / 19.00 | 69.59 / 10.39 |
| quat-pack | 104.52 / 16.85 | 500.49 / 88.81 | 267.63 / 44.93 |
| quat-unpack | 68.04 / 35.95 | 242.66 / 80.46 | 145.84 / 67.80 |
| varint-pack | 68.79 / 22.01 | 352.54 / 115.11 | 178.14 / 58.62 |
| varint-unpack | 90.55 / 46.34 | 465.13 / 164.96 | 195.65 / 88.14 |

### Profile and repairs

The largest gap was quaternion packing. A 199 Hz `hirsel prof exec` capture of
the original library at `e8cca472025e38f8f1a0e0277ccfeb9d079b186e` attributed
at least 240 million of 507 million retained cycles to
[`candidate_error`](https://github.com/hirsel-lang/bitpack/blob/e8cca472025e38f8f1a0e0277ccfeb9d079b186e/quat.hirsel#L134)
including its callees. A kept zero is exactly between two codes. Binary64
rounding can put the reconstructed error just above the half-step threshold,
triggering all eight corner checks. [8591031](https://github.com/hirsel-lang/bitpack/commit/8591031ba3c9966d8795651e48d52988765de815)
reuses each reconstructed component and skips a branch when even one component
cannot strictly improve the best maximum error. The first minimum still wins.
A separate alternating old/new run gave 1,064.10 / 500.49 million instructions
and 758.78 / 266.05 million cycles with identical output.

The signed varint reader called `br_read_u8`, `br_take` and `take_at` on each
octet. The same profiler attributed at least 145 million of 364 million retained
cycles to that chain. [4b858f7](https://github.com/hirsel-lang/bitpack/blob/4b858f7e516a58a64594ba68a963a85dbf99d882/varint.hirsel#L263)
reads directly at the bounded cursor, checking the failure latch on entry and
the end before every byte. Old/new varint unpack used 810.00 / 465.13 million
instructions and 242.85 / 180.99 million cycles.

Profiles cover whole processes, including preload and verification. The final
149 Hz quaternion profile had 34 attributable samples out of 43. The largest
self count in the library was [normalization and canonicalization](https://github.com/hirsel-lang/bitpack/blob/4b858f7e516a58a64594ba68a963a85dbf99d882/quat.hirsel#L125).
The peer does less validation and skips the adjacent-code search. The remaining
gap cannot be assigned to code generation from these samples.

## Two compilers on one host, 29 December 2026

Test host 5, an Intel Core i9-13900, P-core CPU 4. The programs built by compiler
kits `243a7f4e4a1d802670a5996f8b933bb875595ead` (old) and
`1af6fe6e6c1e7445b58a7b16ed99ea2d4a27f993` (new) and the peer ran in the same
alternating rounds, one warm-up and nine measured. The counters cover only the
timed window. The host was shared, with a one-minute load of about 80 at the start, so times
and cycles are smoke observations. The instruction counts repeat.

| Row | Million instructions, old / new / peer | Million cycles, old / new / peer | ms, old / new / peer |
|---|---:|---:|---:|
| bits-pack | 56.74 / 56.65 / 12.33 | 27.64 / 27.72 / 15.25 | 10.81 / 11.31 / 5.24 |
| bits-unpack | 187.36 / 185.02 / 32.46 | 61.20 / 60.00 / 16.08 | 22.35 / 23.70 / 7.42 |
| delta-pack | 93.39 / 91.82 / 18.76 | 37.69 / 37.85 / 18.65 | 12.75 / 15.40 / 6.22 |
| delta-unpack | 275.61 / 271.87 / 26.46 | 94.25 / 94.57 / 20.87 | 34.84 / 35.79 / 7.73 |
| quant-pack | 69.14 / 68.62 / 14.92 | 21.65 / 21.30 / 11.09 | 6.84 / 6.93 / 3.73 |
| quant-unpack | 135.39 / 133.94 / 19.00 | 53.80 / 42.70 / 6.64 | 19.04 / 14.97 / 2.84 |
| quat-pack | 500.49 / 497.52 / 88.81 | 240.27 / 242.49 / 50.95 | 93.62 / 91.51 / 19.11 |
| quat-unpack | 242.66 / 238.74 / 80.46 | 84.19 / 84.85 / 39.13 | 38.49 / 43.24 / 16.42 |
| varint-pack | 352.54 / 348.34 / 115.11 | 133.92 / 131.94 / 50.88 | 45.18 / 53.04 / 17.86 |
| varint-unpack | 465.13 / 301.45 / 164.96 | 157.09 / 109.96 / 79.05 | 54.80 / 40.11 / 30.64 |

The newer compiler needs 35 % fewer instructions for `varint-unpack`. Every
other row changed by less than 2 % in instructions. `quant-unpack` took 21 %
fewer cycles with almost the same instructions.

### Where the unpack rows spend their time

`hirsel prof annotate` at 500 Hz on scratch copies that repeat each loop 50
times, with the new kit. The numbers are retained cycles by source line. They
overlap and are not additive, so read them only against each other.

| Work | Source line | Million retained cycles |
|---|---|---:|
| `bits-unpack`: reader entry and its bounds check | `stream.hirsel:232` | 152 |
| `bits-unpack`: variable shift and low-bit mask | `stream.hirsel:250` | 72 |
| `bits-unpack`: eight-byte load and its bounds check | `stream.hirsel:245` | 66 |
| `delta-unpack`: bounded integer model | `bounded.hirsel:62-63` | 126 and 67 |
| `delta-unpack`: symbol failure and range checks | `model.hirsel:58-59,65-66` | 97, 15, 34 and 15 |

The peers do the same load, shift and mask, and check the range once per value.
Hirsel checks the word load and the shift count again on every read. The open
veins `masked-word-le-bounds-check` and `repeated-shift-count-check` hold these
two shapes.
