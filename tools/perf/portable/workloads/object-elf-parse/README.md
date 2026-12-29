# ELF64 object parsing

The four rows measure the work a pack verifier or symbol reader asks of an
ELF reader. The files are synthetic parser inputs. No command executes them.

| Row | Work on each valid image |
|---|---|
| `header` | Read the ELF64 file header. |
| `sections` | Read the header and every section header, resolving section names. |
| `symbols` | Do the section scan and read every symbol with its name, including symbol zero. |
| `full` | Also read all program headers, RELA tuples, dynamic entries, ordered dependency names and the GNU build ID. |

## Implementations

The [Hirsel driver](hirsel/main.hirsel) uses the ELF modules from
[hirsel-lang/object](https://github.com/hirsel-lang/object/tree/39a8afc0f8e8b5d73548d9ba3f51a493733ac227)
under its [MIT license](hirsel/LICENSE). The three `elf*.hirsel` files
are verbatim. [object.hirsel](hirsel/object.hirsel) contains the original
declarations from `Endian` through `default_limits` and the range and
string helpers from `extent` onward. This subset omits format detection
and its archive dependency. The build uses `--release --target-cpu x86-64-v3`.

The [Rust driver](peer.rs) uses gimli-rs/object 0.41.1 at
`7b4437848e7a6fb622a1437a756ad56eeffb17b9`. The [Makefile](Makefile)
checks the [crate hashes](crates.sha256) for object and memchr 2.8.4 and
the Git revision in the object archive. It builds the driver with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
The header row calls `FileHeader64::parse`. The other rows use
`ElfFile64::parse` and the crate's table accessors and iterators. Hirsel
returns owned records and strings. Rust exposes borrowed tables and names.
Both drivers visit the fields and resolve names in the timed passes.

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
SHA-256 digests and field checksums. The last four must each return an
error from the full parse. The two APIs report different error types, so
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
