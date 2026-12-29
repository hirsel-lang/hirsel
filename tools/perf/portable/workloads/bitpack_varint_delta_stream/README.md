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

## Rerun on 29 December 2026

Test host 4, an Intel Core i9-13900, P-core CPU 0, and shared compiler kit
`1af6fe6e6c1e7445b58a7b16ed99ea2d4a27f993`. One warm-up pair and five measured
pairs alternated order on the same core. The host was shared and its one-minute
load was not retained in the scratch receipt, so these remain smoke observations.
Each cell is the median of the five measured samples, **Hirsel / peer**. The
instruction and cycle counters are `instructions:u` and `cycles:u` from the
FIFO-controlled window. Wall time is the reported `kernel_ns`.

| Row | ms | Million instructions | Million cycles |
|---|---:|---:|---:|
| bits-pack | 6.692 / 3.471 | 121.81 / 18.22 | 69.36 / 32.57 |
| bits-unpack | 15.844 / 4.614 | 261.06 / 39.22 | 106.88 / 36.23 |
| delta-pack | 9.805 / 4.611 | 146.99 / 24.76 | 74.53 / 37.37 |
| delta-unpack | 24.937 / 5.571 | 334.64 / 33.06 | 139.39 / 41.70 |
| quant-pack | 5.162 / 2.443 | 122.15 / 20.84 | 54.12 / 28.18 |
| quant-unpack | 6.113 / 2.154 | 196.09 / 25.58 | 52.82 / 26.60 |
| quat-pack | 56.533 / 12.107 | 563.70 / 95.60 | 289.97 / 71.52 |
| quat-unpack | 13.063 / 7.788 | 341.10 / 87.98 | 109.23 / 46.91 |
| varint-pack | 33.673 / 13.502 | 476.74 / 122.20 | 232.55 / 74.41 |
| varint-unpack | 19.960 / 15.197 | 432.86 / 172.96 | 162.67 / 88.01 |

### Unpack loop profile

The kernel rejected direct `perf record` and `perf annotate` because
`kernel.perf_event_paranoid=2`. The source-line counts below came from
`hirsel prof annotate` on scratch copies of the Hirsel executable, repeated 50
times with `host.prof.cpu_hz=500`. They are retained-cycle attributions and are
not additive. The peer totals are the measured `cycles:u` medians for the peer
loop. Hirsel uses `stream.hirsel:230-252`; Yojimbo's bits loop is
`peer.cc:147-157`, and the plain C++ delta loop is `peer.cc:204-210`, called by
`peer.cc:316-319`.

| Work in the hot loop | Hirsel source and retained cycles | Peer loop |
|---|---|---|
| bounds and reader entry | `stream.hirsel:232`, 152,270,702 cycles | `SerializeBits` / `SerializeInteger`, included in 36,227,713 cycles (`bits-unpack`) |
| eight-byte load and bounds path | `stream.hirsel:245`, 65,894,392 cycles | `memcpy` load at `peer.cc:184`, included above |
| variable shift | `stream.hirsel:250`, 72,247,752 cycles | `word >>= pos % 8`, `peer.cc:185` |
| low-bit mask | `stream.hirsel:250`, included in 72,247,752 cycles | `word & ((1ULL << width) - 1)`, `peer.cc:187` |
| bounded integer model | `bounded.hirsel:62-63`, 126,120,515 and 67,253,690 cycles | `read_delta` range and value path, `peer.cc:204-210`, included in 41,698,278 cycles (`delta-unpack`) |
| symbol failure and range checks | `model.hirsel:58-59,65-66`, 97,488,757, 14,953,599, 34,104,426 and 14,641,321 cycles | `require` checks in `peer.cc:182` and `peer.cc:209`, included in the loop totals |
| result stores, list bookkeeping and loop branch | `main.hirsel:171-177`, no separate source attribution in this profile | `put` and the `for` body, `peer.cc:149-156` and `peer.cc:316-319` |

The remaining gap is therefore concentrated in the checked word load, variable
shift/mask and bounded-symbol path. The smallest Compiler Core repairs are to
carry the readable span through `compiler/hirsel-compiler/lower_bounds.hirsel`
so `list.word_le` can drop a proven bounds check, and to reuse a dominated shift
count in `compiler/hirsel-compiler/lower_facts.hirsel` instead of checking it at
every read. This lane changed neither compiler nor bitpack library code.
