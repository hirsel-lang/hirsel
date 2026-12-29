# Apple property lists

Run `bash hirsel-perf/run --rows plist-binary-xml-codec` from a portable bundle.
The five rows decode and encode binary and XML property lists and destroy
independently owned binary trees. Each sample handles 64 documents.

## Reproduce the comparison

The [package](package/plist.hpkg) comes from
[formats at 8bc6c678](https://github.com/hirsel-lang/formats/tree/8bc6c678f0c3eb2ca3e281c1b7a1635d5e52f3dd/packages/plist).
To regenerate it, put the unmodified `packages/plist` and `packages/xml` directories
in a workspace containing those two members. Run `hirsel lock . --offline`
and `hirsel pack packages/plist --frozen -o plist.hpkg` from its root.
The [lock](hirsel.lock) pins both package roots.

The [Makefile](Makefile) checks the source archive for
[rust-plist 1.11.0](https://github.com/ebarnard/rust-plist/tree/4c6c22204cdf655e1c5bf5ea9d59118d8fb77330)
and the checksums of the non-Serde dependencies from its Cargo.lock. It compiles
the libraries directly with rustc and links the Rust 2024 driver with
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
The first build needs network access to GitHub and any uncached crates.

For a standalone check, use a scratch directory outside the checkout.

```bash
w=$PWD/tools/perf/portable/workloads/plist-binary-xml-codec
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

## Corpus and checks

[The generator](peer.rs) starts SplitMix64 at `0x504c4953`. The 64 binary inputs
total 6,666,363 bytes and their XML counterparts total 10,052,994 bytes.
The deepest path reaches depth 24 with the root at zero. Dictionaries contain
ordered arrays, escaped ASCII, repeated Unicode strings including surrogate
pairs on the binary wire, booleans, 1/2/4/8-byte integers, large unsigned
integers, reals, data blobs and dates on both sides of the Cocoa epoch.

Each binary root also has an eight-byte UID. Both writers must refuse XML
serialization of that tree. The [Hirsel oracle](hirsel/oracle.hirsel) checks
the entire binary tree against the XML tree extended with the expected UID.
Rust deduplicates scalar objects and emits binary64 reals. In the timed
binary input the generator changes the exactly representable 1.25 object
to binary32, padding with four fill bytes to preserve all offsets. Hirsel
also reads every original Rust binary and requires exact equality.

Each writer must reproduce its own canonical bytes after a round trip.
Hirsel compares every value by type, array order, key, payload and floating
point bits. Rust reads both Hirsel encodings and compares with the generated
values, then reconstructs its canonical encodings. Both readers must reject
a reference cycle, an out-of-range offset table, a truncated trailer,
160 nested arrays in each format, invalid base64 and an impossible leap day.
[Input hashes](corpus.sha256) and [canonical hashes](answers.sha256) cover
each blob separately. The [laws](hirsel/laws.hirsel) also exercise a fixed
pair from rust-plist, UID identity, malformed objects and the Hirsel depth
boundary.

## Timing

Both drivers read and decode the inputs and reference encodings before
enabling counters. Decode retains the resulting trees and encode retains
the new output buffers until after the clock and counters stop. Drop clears
a preloaded vector of trees and retains the outer allocation. The drivers
validate every result outside the window, decoding new output buffers before
comparison. They fold a type tag and payload for every node, visiting sorted
dictionary keys and ordered array elements. Drop computes the fold before
clearing the vector. The binary fold is `5378594029148088336` and the XML
fold is `14251116132484379782`.

## P-core comparison

The [samples](measurements.tsv) were collected on an Intel
Core i9-13900. CPU 10 ran with the performance governor. Both executables
targeted x86-64-v3. The Hirsel compiler kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead` and rustc was 1.93.1.
Each row used one warm-up pair and five measured pairs. The starting engine
alternated between pairs. The table gives independent medians for the full
64-document pass. Wall time comes from each driver's monotonic clock.
The perf control and acknowledgment FIFOs bracketed the same operation.
Both user counters ran at 100% on cpu_core and cpu_atom reported
`<not counted>` throughout.

| Operation | Hirsel instructions | Rust instructions | Hirsel cycles | Rust cycles | Hirsel ms | Rust ms |
|---|---:|---:|---:|---:|---:|---:|
| `decode_binary` | 32,570,565 | 37,507,459 | 10,031,635 | 15,548,207 | 3.231 | 4.594 |
| `encode_binary` | 25,398,000 | 53,824,287 | 8,682,975 | 21,248,357 | 3.089 | 5.668 |
| `decode_xml` | 225,828,193 | 359,331,174 | 56,338,582 | 85,600,995 | 11.961 | 17.268 |
| `encode_xml` | 43,007,890 | 115,352,322 | 14,272,028 | 27,479,398 | 4.207 | 6.517 |
| `drop` | 2,806,636 | 6,601,128 | 1,031,420 | 1,500,591 | 0.196 | 0.287 |

## Four byte equalities in XML decoding

The Rust XML writer wraps base64 lines. The Hirsel reader tests for space,
line feed, tab and carriage return between runs of data. A release capture
with `hirsel prof exec ./hirsel --set host.prof.cpu_hz=199 --out xml.hprof -- decode_xml` locates
`hirsel.ai/plist@1/plist/strip_base64_spans`. Use `hirsel prof annotate`
with that path and `--code` to see the three branches at
[xml_codec.hirsel line 128](https://github.com/hirsel-lang/formats/blob/8bc6c678f0c3eb2ca3e281c1b7a1635d5e52f3dd/packages/plist/xml_codec.hirsel#L128).
The full program tests 32 and 10 separately and ORs with 4 before testing 13.
The profiler marked this capture degraded. Only source attribution and
disassembly are used here.

The [reduction](../../../mine/veins/x64-sparse-byte-equalities/) isolates the
four comparisons. Hirsel at 0x7258 tests 32, the range 9 through 10, and 13
with three conditional jumps. GCC 15.2 at 0x1293 subtracts 9 and guards
an unsigned range of 0 through 23 before testing bit membership with `bt`.
This requires recognizing a set of equalities in source. The existing
`x64-bitmap-test` reduction starts with an explicit mask and shift.

Each pass visits all 256 bytes sixteen times and folds the retained bytes
in order. Replacing 13 with 14 in the C predicate changes all three outputs.
The `vh` and `vc` records compare the release Hirsel program with GCC
`-O3 -march=x86-64-v3 -ffp-contract=off`. Each size has seven interleaved
pairs. The [baseline](../../../mine/veins/x64-sparse-byte-equalities/baseline.hdata)
uses the difference of the outer medians at 257, 4,353 and 8,449 passes
to remove startup. The linearity column gives the smaller adjacent delta
divided by the larger.

| Counter | Hirsel per byte | GCC per byte | Hirsel / GCC | Linearity H / GCC |
|---|---:|---:|---:|---:|
| Instructions | 14.93530 | 9.15747 | 1.630942 | 1.000000 / 1.000000 |
| Cycles | 3.93825 | 3.93789 | 1.000092 | 0.999995 / 0.999308 |

The reduction exposes extra instructions. Cycles are at parity on this
processor with the dependent multiply in the fold. The ratio includes
loop control and register moves as well as the comparisons.
