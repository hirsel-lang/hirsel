# ARM64 Mach-O objects and BSD archives

Run `bash hirsel-perf/run --rows macho_archive_object_parse` from an unpacked
portable bundle on x86-64-v3. To verify the corpus and oracle alone from the
repository root, use a temporary output directory on the build host.

```bash
(
    set -eu
    w=$PWD/tools/perf/portable/workloads/macho_archive_object_parse
    out=$(mktemp -d)
    trap 'rm -rf -- "$out"' EXIT
    cd "$w"
    "$HOME/.cache/hirsel/compiler-kit/hirsel" build hirsel --release --frozen \
        --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
        --dir "$out" -o "$out/hirsel"
    make -C "$out" -f "$w/Makefile" check
)
```

The [lock](hirsel.lock) pins the archive produced by `hirsel pack
compiler/hirsel-macho-input --frozen --package-store core/vendor` from this
revision. The [Makefile](Makefile) uses cached or downloaded crates, checks
[each SHA-256](crates.sha256) and checks the published revision of
[Goblin 0.10.6](https://github.com/m4b/goblin/tree/cec6e6eba5bdcec78ec79edc80b3a1f44856039a).
It builds Goblin and the driver directly with `rustc --edition 2024
-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

## Inputs and comparison

[The generator](corpus.rs) consumes SplitMix64 from seed `0x4d414348`.
Setup checks all 16,509,184 input bytes against the [140 file digests](corpus.sha256).
It compares both implementations with the [frozen answers](answers.txt).

* Eight ARM64 relocatable objects each have 16 `LC_SEGMENT_64` commands,
  64 sections, 16 relocation records, `LC_SYMTAB`, `LC_BUILD_VERSION` and
  16,384 symbols split evenly across external definitions, locals, debug
  symbols and imports. A ninth object has 80 symbols.
* Each large `__.SYMDEF SORTED` archive contains four objects at 64-byte
  boundaries with BSD `#1/N` names and 16,384 sorted ranlib entries.
  A third archive holds the small object as `runtime.o`. Hirsel also checks
  `archive` against its object and regenerates this archive byte for byte
  through `bsd_archive`.
* The 128 negatives comprise 16 of each defect. The object cases change the
  magic, command length, section offset or string table offset. The archive
  cases truncate the first header, misalign the ranlib byte count, point an
  entry beyond the archive or swap adjacent sorted entries.

[Hirsel](hirsel/oracle.hirsel) and [Rust](peer.rs) independently encode the
parsed results in file order. Each byte string carries a little-endian u64
length. The object digest covers CPU, subtype, file type, command kinds and
extents, section names and metadata including relocation spans, all section
bytes, every symbol's name and fields, and the defined and imported names.
The archive digest covers member names and bytes and each symbol's resolved
member name. Setup also compares Goblin's `Archive::parse` extraction and
summary with its ordered `Member::parse` and `Index::parse_bsd_symdef` results.

Rejection is a consumer contract. Goblin can yield an empty slice for a
section outside the file, so the Rust consumer requires the declared length.
Both consumers check sorted ranlib order explicitly. The negative oracle
compares accept or reject for each file, without comparing diagnostic text.

## Measurement

| Row | Work per pass | Passes | Inputs per sample |
|---|---|---:|---:|
| `object` | Parse, walk sections, classify definitions and imports | 12 | 108 |
| `archive` | Scan members, resolve all index entries, check order | 16 | 48 |
| `reject` | Run the same readers and count refusals | 1,024 | 131,072 |

Both drivers preload immutable buffers and use an acknowledged perf FIFO
around the loop. The monotonic clock spans just the loop. Inputs, process
startup, SHA-256, canonical serialization and the runtime round trip are
outside it. A guard over sizes, name bytes and counts keeps the work observable.
Hirsel returns owned names and member payloads. Goblin borrows slices from
the input. The ratios therefore include the cost of the different public APIs.

### Parser changes

Baseline `hirsel prof exec` captures at 999 Hz attributed 2,147 of 2,148 object
samples, 1,755 of 1,757 archive samples and all 2,216 rejection samples.
No samples were lost. Sampling was throttled and some stacks were incomplete,
so the profiles guide investigation only. Allocation and freeing together
accounted for about 46% of sampled object cycles. Archive samples showed
copying (23%), terminator scans (14%) and repeated member header parsing (10%).

The parser reserves result storage after checking table bounds, uses a
bounded byte search for each ranlib terminator and reuses the first decoded
name at each member header offset. Every symbol still gets its own bounds
check. The profiles did not isolate a compiler defect.

An optimized archive capture on CPU 10 of a second i9-13900 used 4,800
passes and the same sampling rate. It attributed 11,541 of 11,545 samples
with zero lost and throttling reported. `member_end` accounted for four
samples (0.03% of sampled cycles). The largest remaining costs were
`move_bytes` (31%), `index` (25%) and `list_one_block` (18%). These profiles
came from different hosts. Only the interleaved runs below compare speeds.

### Pinned comparison on 2026-12-29

[Raw samples](measurements.tsv) were collected on test host 3, Intel Core
i9-13900, Linux 7.0.0-22, perf 7.0.14, CPU 11, powersave governor. The host
was shared (one-minute load 7.17 to 7.56). CPU 11 was idle before the run.
Its sibling 10 was busy before collection and active for about 15% of the
collection interval. Wall times include scheduling noise. All four user
events ran at 100% on `cpu_core` with `cpu_atom` reporting `<not counted>`.

The original parser at `bc40edfcb00` and the optimized parser used the same
driver and Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead`. Rust was
1.99.0 (`b940084d7`). Each row rotated through all six execution orders twice.
Triple 0 warmed up each engine. Each ratio divides the optimized Hirsel
median of triples 1–11 by the corresponding independent median. Lower is
better. The portable manifest defaults to five measured pairs without the
original parser.

| Row | Denominator | Instructions | Cycles | Kernel time |
|---|---|---:|---:|---:|
| object | Goblin | 1.322063 | 1.077621 | 1.050241 |
| archive | Goblin | 1.172595 | 0.993676 | 1.097571 |
| reject | Goblin | 0.900173 | 0.872426 | 0.888824 |
| object | original Hirsel | 0.982628 | 0.955882 | 0.959389 |
| archive | original Hirsel | 0.456075 | 0.571998 | 0.600543 |
| reject | original Hirsel | 0.674232 | 0.683927 | 0.697631 |

Archive branch misses rose from a median 2,928 to 135,655 per sample while
instructions fell from 737,878,292 to 336,527,893. Archive cycles were close
to Goblin's, but elapsed time remained higher.

| Executable | SHA-256 |
|---|---|
| baseline | `7756074b4f08a03200c61becd7ad5b89d140662f1b814847f91b69004b525e4b` |
| hirsel | `cb4318ae3c802843ab5af12f8dfb9ad1a3a266e4a6afeff4ec1442b34a0f361f` |
| peer | `1cf99eb13594a5c80c109cc0a6e1279eb797e311796194dece03470ca99cc871` |
