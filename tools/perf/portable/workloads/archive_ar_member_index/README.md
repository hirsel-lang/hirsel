# UNIX, GNU, BSD and Debian `ar` archive indexing, lookup, extraction and writing

Run `bash hirsel-perf/run --rows archive_ar_member_index` in a Linux x86-64-v3
bundle. The [driver](hirsel/hirsel.hdata) uses [archive 1.1.0 at
9a0f7028f6d](https://github.com/hirsel-lang/archive/tree/9a0f7028f6d187d2f05172f998960c75ef3d147e)
from the included package.
[libarchive 3.8.12](https://github.com/libarchive/libarchive/tree/68acf70c1fb6e490e45bbd0c29590945c29a069d)
is built offline from the 34 checksum-pinned upstream ar-only C sources in
[sources/libarchive-3.8.12-ar.tar.gz](sources/libarchive-3.8.12-ar.tar.gz)
with `clang -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -flto` and zero external
libraries. Setup needs clang, GNU Make, tar, coreutils, diffutils, taskset
and GNU `ar`.

## Corpus and answers

[peer.c](peer.c) generates 128 archives (`99,551,413` bytes, `139,302` regular
file members) from SplitMix64 seed `0x41524348`:

* `gnu.bin` (`66,447,207` bytes): 64 GNU `.a` archives (`89,881` regular files),
  including eight 4,096-member archives, GNU `/` symbol-table headers and dense
  GNU `//` long-filename tables (`>15`-byte names and odd-byte newline padding).
* `bsd.bin` (`24,011,736` bytes): 48 BSD `.a` archives (`49,373` regular files)
  with `__.SYMDEF SORTED` symbol tables and `#1/<len>` extended names.
* `deb.bin` (`9,092,470` bytes): 16 Debian `.deb` envelopes (`48` files:
  `debian-binary`, `control.tar*`, `data.tar*`).
* `cases.bin` (`17,825` bytes): 128 malformed negative archives plus 8 format
  boundary cases (136 total).

| Row | Units | Timed work |
| --- | ---: | --- |
| `index` | 139,302 members | Walk all 128 archives and skip bodies. Hirsel calls `ar.directory` (zero-copy body offsets, full name/UTF-8/path/pad validation); libarchive calls `archive_read_open_memory` + `archive_read_next_header`. |
| `lookup-one` | 128 lookups | Locate and read one target member at 75% depth in each archive. Hirsel indexes once before the window and runs `ar.find_member` + zero-copy `ar.member_data`; libarchive has no reusable directory handle so it re-opens and scans each archive from offset 0. |
| `lookup-all` | 4,096 lookups | Hirsel-only diagnostic: call `ar.find_member` + `ar.member_data` for all 4,096 members of the first 4,096-member GNU archive to expose the `O(N^2)` linear scan. |
| `extract` | 139,302 members | Materialize owned member lists across all 128 archives (`ar.read` vs `archive_read_next_header` + `archive_read_data`), folding metadata and body edge bytes and freeing each archive's table before advancing. |
| `write-gnu` | 89,881 members | Write all 64 preloaded GNU member tables into freshly allocated output buffers (`ar.write(..., Gnu, ...)` vs `archive_write_set_format_ar_svr4`). |
| `write-bsd` | 49,373 members | Write all 48 preloaded BSD member tables into freshly allocated output buffers (`ar.write(..., Bsd, ...)` vs `archive_write_set_format_ar_bsd`). |

Setup verifies [corpus digests](corpus.sha256), compares five full ordered
manifests (`peer.manifest`, `hirsel.dir.manifest`, `hirsel.read.manifest`,
`cross_peer.manifest`, `cross_hirsel.manifest`) against
[answers.sha256](answers.sha256), checks all 136 [verdicts](verdicts.tsv), and
verifies `ar t` and `ar p` on the Hirsel-written first GNU archive (`gnu0_hirsel.a`).
Each timed sample verifies its digest after the counter window; for writes,
both drivers decode all written archives outside the window and SHA-256 the
full ordered manifest.

## Work only one side does

* **Validation on read and write:** `ar.hirsel` enforces strict path safety
  (rejecting traversal, NUL, newline, backslash, colon and non-UTF-8), exact
  odd-byte `\n` padding, strict numeric header syntax, and `//` boundary
  offsets. `libarchive` skips those checks on read and write.
* **Reusable index vs streaming scan (`lookup-one`):** `ar.directory` returns a
  reusable `List[Span]` with zero-copy `ar.member_data` slices. `libarchive`
  only offers a sequential streaming reader, so `lookup-one` re-scans from the
  start of each archive.
* **BSD wire layout (`write-bsd`):** `ar.write(..., Bsd, ...)` emits 8-byte
  aligned `#1/<len>` headers for every member (`24,285,016` bytes), whereas
  `libarchive` writes inline 16-byte headers when names fit without spaces
  (`23,949,202` bytes).
* **Output allocation (`write-gnu`, `write-bsd`):** `ar.write` returns an owned
  `Bytes` per archive rather than writing into a caller-supplied buffer. Both
  drivers allocate one fresh output buffer per archive inside the timed window
  so both pay the same anonymous page-fault cost.
* **GNU `//` table construction (`write-gnu`):** `libarchive`'s
  `archive_write_set_format_ar.c` linearly scans its string table during GNU
  writing (`O(N^2)` on 4,096-member archives), whereas `ar.write` builds `//`
  in `O(N)`.

## Where the readers differ

[verdicts.tsv](verdicts.tsv) records all 128 malformed negative archives plus
8 format boundary cases:

* **Both refuse 63 malformed cases:** bad or truncated `!<arch>\n` magic (16),
  corrupt `` `\n `` header trailers (16), missing/duplicate/out-of-bounds `//`
  tables (11), empty all-space name (1), truncated bodies or missing odd-byte
  pads (8), `#1/len > size` and truncated `#1/` headers (10), and a valid
  member followed by a corrupt header (1).
* **Hirsel refuses, libarchive accepts (65 malformed cases):** truncated headers
  `< 60` bytes (16; libarchive treats short tail as `ARCHIVE_EOF`), non-numeric
  header fields (16; `ar_atol8`/`ar_atol10` stop at first non-digit), bad `//`
  references including mid-name offsets, `\0`-replaced pad byte, non-digit
  offsets and entries without `/` (9), wrong odd-byte pad byte (8), bad `#1/`
  lengths such as `#1/0` or `#1/12x` (4), and unsafe paths / NUL / non-UTF-8 /
  backslash / colon (12).
* **Format boundaries (8 cases):** `!<thin>\n` (Hirsel `directory` accepts as
  `External`, `read` refuses `Unsupported`; libarchive rejects open), empty
  `//` (Hirsel accepts; libarchive rejects), `/SYM64/` and `__.SYMDEF*` (both
  accept; Hirsel marks `SymbolIndex` and omits from `read`, libarchive emits
  as regular entries).
  [Package laws](hirsel/laws.hirsel) test hand-constructed GNU, BSD, `.deb` and
  malformed byte vectors against the spec.

## Smoke readings on 2026-12-29

[Six pairs per row](measurements.tsv) ran in alternating order on CPU 10
(P-core `0-15`) of an i9-13900, Linux `7.0.0-22-generic`, `perf 7.0.14`,
`powersave`, `clang 21.1.8` and Hirsel kit `243a7f4e4a1d802670a5996f8b933bb875595ead`.
Kit `243a7f4e4a1d` does not include `c987ede2e92`, `34ce586d276` or
`5c24fc10537`. All user counters ran 100.00% on `cpu_core` with `cpu_atom`
`<not counted>`. Host load was 7.70 (non-idle), so these are smoke readings,
not qualified idle-box verdicts.

### After optimizing `ar.hirsel` (`9a0f7028f6d`)

| Operation | Hirsel ms | libarchive ms | Hirsel instructions | libarchive instructions | Hirsel cycles | libarchive cycles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `index` | 22.790 | 35.416 | 235,020,983 | 309,866,595 | 99,388,298 | 153,134,028 |
| `lookup-one` | 3.961 | 26.059 | 56,288,176 | 226,373,363 | 17,169,072 | 113,236,614 |
| `lookup-all` | 20.547 | — | 218,923,321 | — | 91,920,696 | — |
| `extract` | 37.189 | 60.998 | 300,190,379 | 452,995,422 | 158,165,698 | 254,190,098 |
| `write-gnu` | 41.836 | 242.456 | 164,920,138 | 2,772,675,345 | 108,972,930 | 1,023,980,804 |
| `write-bsd` | 17.080 | 23.372 | 77,836,432 | 122,930,952 | 47,399,095 | 76,431,565 |

### What profiling at `613c03d5302` found and fixed

At `613c03d5302` (before `9a0f7028f6d`), Hirsel instructions were 255.9M
(`index`), 343.5M (`extract`), 190.4M (`write-gnu`) and 100.9M (`write-bsd`):

1. **Header formatting and unreserved output in `ar.write` (64–73% of user
   instructions on writes):** `ar.number_field` zeroed a 64-byte buffer, called
   `core/int/radix_digits`, and ran `list.append` + `list.fill` six times per
   60-byte header. Because `core/core/int.hirsel:331-358` (`radix_digits`) only
   specializes bases 10 and 16, octal `mode` formatting (`base = 8`) fell into
   the generic loop executing two hardware `div` instructions per digit
   (already tracked by `x64-mod-div-recomputes-quotient` and
   `x64-u64-divmod-narrow-check`). `ar.write` also started `out` at capacity 8
   and grew by doubling. Fixed in `9a0f7028f6d` by pre-computing exact output
   size (`list.with_capacity(total_out)`), formatting each 60-byte header into
   one `Inline[u8, 60]` buffer with inline decimal and bit-shift octal helpers,
   cutting `write-bsd` by 22.9% instructions and `write-gnu` by 13.4%.
2. **GNU `//` `Map[u64, Bytes]` allocation churn (`ar.directory` / `ar.names`):**
   `ar.names` cloned every `//` entry into a `Map[u64, Bytes]` and cloned again
   on lookup. Fixed in `9a0f7028f6d` by validating `//` into `[table_start, table_end)`
   and checking entry boundaries in `O(1)` (`offset == 0 || table[offset - 1] == 10`)
   plus `list.find_byte`, alongside non-overflowing `decimal_field`/`octal_field`
   parsers for `<= 16`-byte header fields (-8.1% instructions on `index`).
3. **Double name cloning in `ar.read`:** `ar.read` cloned every `record.name`
   from a freshly built `List[Span]` that was immediately dropped. Fixed in
   `9a0f7028f6d` with `list.with_capacity` and `for take record in records`
   destructuring `take record.name` (-12.6% instructions on `extract`).

### Proposal: optional name index for multi-lookup linkers (`lookup-all`)

`ar.find_member` performs an `O(N)` linear scan over `List[Span]`. Looking up
all 4,096 members of a single static library (`lookup-all`) takes 20.55 ms
(218.9M instructions, split 50/50 between `ar.find_member` and `same_bytes`).
No public index API was added to `ar.hirsel`; if linker consumers perform
repeated lookups over the same archive, adding an opt-in `ar.NameIndex`
(e.g., `ar.index(records) -> NameIndex` backed by `Map[Bytes, u64]` or a sorted
offset table) would reduce `lookup-all` from `O(N^2)` to `O(N)`.
