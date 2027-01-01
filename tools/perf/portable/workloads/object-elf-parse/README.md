# ELF64 object parsing

The six rows measure the work a pack verifier or symbol reader asks of an
ELF reader. The files are synthetic parser inputs. No command executes them.

| Row | Work on each valid image |
|---|---|
| `header` | Read the ELF64 file header. |
| `sections` | Read the header and every section header, resolving section names. |
| `symbols` | Scan the sections and visit each symbol and its name, including symbol zero. |
| `symbols-owned` | Do the same work with an owned list of symbols and strings in Hirsel. |
| `full` | Visit the symbols and also read all program headers, RELA tuples, dynamic entries, ordered dependency names and the GNU build ID. |
| `full-owned` | Run the full parse with an owned list of symbols and strings in Hirsel. |

## Implementations

The [Hirsel driver](hirsel/main.hirsel) depends on the [MIT-licensed](hirsel/LICENSE)
[object package](https://github.com/hirsel-lang/object/tree/1f1f638129d606b8d107524d7bfa872ebdcbdeb5)
pinned in [hirsel.hdata](hirsel/hirsel.hdata). The build uses
`--release --target-cpu x86-64-v3`. In config epoch 2, `symbols` and `full` use
`object.elf.visit_symbols`. Each symbol borrows a validated name for the
callback. The `-owned` rows use `object.elf.parse_symbols` and include
allocation and release of its list and names, as the original rows did.
For `sections`, `symbols` and `full`, `object.elf.section_table` decodes
the section headers once and `section_name_view` borrows each validated
name. The `-owned` rows keep `parse_sections` and `section_name`. Both
paths use the same section decoder and accumulate the same fields.

The [Rust driver](peer.rs) uses gimli-rs/object 0.41.1 at
`7b4437848e7a6fb622a1437a756ad56eeffb17b9`. The [Makefile](Makefile)
checks the [crate hashes](crates.sha256) for object and memchr 2.8.4 and
the Git revision in the object archive. It builds the driver with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
The header row calls `FileHeader64::parse`. The other rows use
`ElfFile64::parse` and the crate's table accessors and iterators. Rust uses
borrowed tables and names in both comparisons. Both drivers visit the fields
and resolve names in the timed passes.

## Corpus and oracle

[corpus.rs](corpus.rs) draws from one SplitMix64 stream seeded with
`0x454c4636`. The 32 little-endian images total 64 MiB. The first 14
target x86-64, the next 14 AArch64. Each group cycles through relocatable
objects, PIE and static executables from 64 KiB to 16 MiB. The two 4 MiB
objects each have 50,000 named symbols and 50,000 RELA entries. PIE
images name two dependencies and carry `DF_1_PIE`. The four malformed
files have bad magic, a section table extending eight bytes past EOF,
a section-name table overlapping the symbol string table with only its
null byte addressable, or a GNU note one byte short of its descriptor.
The last case preserves the section headers so parsing reaches the note.

Setup verifies [every image hash](corpus.sha256), runs the Rust oracle
and compares its output with [answers.txt](answers.txt), then compares the
entire Hirsel output with the Rust output. Each valid file contributes four
SHA-256 digests and field checksums. Before hashing, the Hirsel driver checks
that both symbol APIs yield identical canonical bytes and field checksums
for `symbols` and `full`. The last four images must each return the same
Hirsel error from the full parse through both symbol APIs. Hirsel and Rust
report different error types, so
the common answer records acceptance or rejection. The [laws](hirsel/laws.hirsel)
also check the specific Hirsel errors and a hand-built AArch64 object.

The canonical stream starts with the public ELF64 header fields from
OS ABI through section-name index. Class and byte order are fixed.
Numbers are little-endian 64-bit words, including sign-extended addends.
Byte strings have a 64-bit length prefix. Program headers precede the
section scan in the full row. Each section includes its index, ELF fields
and name, followed by any requested table entries in file order. Symbol
records start with the name, then name offset, binding, type, other,
section index, value and size. RELA records contain offset, type, symbol
index and addend. Dynamic records contain tag, value and any referenced
name up to the null terminator. The build ID comes last.

## Running the workload

Run `bash hirsel-perf/run --rows object-elf-parse` in a bundle. To check
the oracle alone from the repository root, use a scratch directory.

```bash
w=$PWD/tools/perf/portable/workloads/object-elf-parse
out=$(mktemp -d)
"$HIRSEL" build "$w/hirsel" --release --frozen --package-store core/vendor \
  --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

[workload.json](workload.json) pins both engines to the same core. Each
process loads the 28 valid images before enabling counters. Timed passes
add the XOR of each record's fields and the length and first byte of
each byte string to a wrapping checksum. The expected total comes from
the peer's per-image checksums. Startup, file I/O, generation, canonical
serialization, SHA-256 and result printing stay outside the measured window.

## Symbol traversal comparison

This diagnostic comparison used the shared AMD EPYC 7401P, logical CPU 19,
Hirsel `56636494c48b` and rustc 1.99.0. The original owned driver was the
workload at that Hirsel revision. All four paths used the same corpus
and compiler flags as above. Each row ran in both orders, with one warmup
set and five measured sets. The programs controlled `perf stat -D -1`
through acknowledged FIFOs. All 48 samples matched the exact guards
and reported 100% counter coverage. The table shows medians per pass
over the 28 images, with 12 passes per sample.

| Row | Symbol API | Wall ms | Instructions:u | Cycles:u |
|---|---|---:|---:|---:|
| Symbols | Original owned | 44.167 | 160,807,264 | 51,279,541 |
| Symbols | Visitor | 14.003 | 69,160,810 | 16,614,853 |
| Symbols | Owned | 37.547 | 135,995,288 | 43,419,612 |
| Symbols | Rust | 5.976 | 25,667,296 | 7,091,063 |
| Full | Original owned | 48.738 | 178,077,228 | 56,304,872 |
| Full | Visitor | 18.473 | 86,995,090 | 21,569,422 |
| Full | Owned | 42.058 | 153,827,712 | 48,458,293 |
| Full | Rust | 7.666 | 32,156,604 | 9,078,326 |

The median paired cycle speedups against the original owned driver were
3.09× for symbol traversal and 2.61× for full parsing. The new owned path
also improved by 1.18× and 1.16× respectively. The visitor still took
2.34× Rust's median cycles for symbols and 2.38× for full parsing.

## Original admission smoke run (config epoch 1)

These are diagnostic measurements only. The shared i9-13900 started at
1.21 one-minute load, above the mine's idle threshold. The run did not
establish drift or freshness. In particular, section times varied by
roughly a factor of two. Both drivers first matched all 112 digest and
checksum pairs and all four refusals.

The builds used Hirsel `6ceb70bdeb91` and rustc 1.99.0 with the flags above.
Each row had one warmup pair and five measured pairs, alternating which
engine ran first on logical CPU 0 (P-core) with ASLR disabled. Both drivers
controlled `perf stat -D -1` through acknowledged FIFOs. All 48 processes
reported 100% P-core counter coverage and no E-core counts.

Each value is a median divided by the number of passes per process. One
pass visits all 28 valid images. Ranges include every measured pair.

| Row | Engine | Passes | Wall µs | Range µs | Instructions:u | Cycles:u |
|---|---|---:|---:|---:|---:|---:|
| Full | Hirsel | 12 | 6,816.09 | 6,772.75–6,893.98 | 186,995,843 | 35,158,453 |
| Full | Rust | 12 | 1,412.11 | 1,405.63–1,414.33 | 32,156,640 | 7,439,554 |
| Header | Hirsel | 20,000 | 0.551 | 0.548–0.553 | 12,387 | 2,902 |
| Header | Rust | 20,000 | 0.254 | 0.253–0.255 | 4,515 | 1,335 |
| Sections | Hirsel | 512 | 20.965 | 11.284–24.046 | 287,317 | 110,462 |
| Sections | Rust | 512 | 1.957 | 1.951–3.468 | 53,875 | 10,184 |
| Symbols | Hirsel | 12 | 5,921.86 | 5,810.87–6,213.52 | 167,180,908 | 30,268,469 |
| Symbols | Rust | 12 | 1,019.03 | 1,006.38–1,030.69 | 25,667,220 | 5,373,139 |

The median gap was 4.90 ms for the symbol scan and 5.40 ms for the
full parse. A separate `hirsel prof exec` run on another
host sampled the same binary for 384 full passes (3,199 cycle samples,
92.85% coverage, no lost samples). The original
[`parse_symbols`](https://github.com/hirsel-lang/object/blob/39a8afc0f8e8b5d73548d9ba3f51a493733ac227/elf_tables.hirsel#L68)
took 61.2% of sampled cycles including callees and
21.9% directly. [Reading names](https://github.com/hirsel-lang/object/blob/39a8afc0f8e8b5d73548d9ba3f51a493733ac227/elf_tables.hirsel#L119)
called `object.cstring`, which validated and copied
each name. That function accounted for 29.2% including callees. Releasing
the list of symbols took another 15.3%.
