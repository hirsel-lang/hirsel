# XLSX streaming sheet read

This workload compares Hirsel's Office Open XML reader with `tafia/calamine`
0.41.0. The three timed rows open preloaded workbooks, scan a dense numeric
ledger, and scan a shared-string catalog. Disk I/O, corpus generation, process
startup, oracle hashing, and result disposal are outside each perf window.

## Reproduction

The pinned package archives are in [package](package), and `hirsel.lock` pins
the workbook and XLSX package roots. The archives were packed from
`hirsel-lang/documents` commit `c9d00216649d5639988ea4c56e04c2d5321251a2`,
`packages/xlsx/xlsx.hirsel`, `stream.hirsel`, and `sheet.hirsel`. The Rust
peer is built directly from the codeload archive of calamine commit
`9022e357094bf006bb6f66ea040ba362c52c95ce`.

```bash
w=$PWD/tools/perf/portable/workloads/xlsx-streaming-sheet-read
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
  --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

`Makefile` verifies every source and package SHA-256 before compiling. It uses
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1
-C target-cpu=x86-64-v3` for the peer. The package tests are discovered by
Linux CI through `ci-check portable-laws`.

## Corpus and oracle

`corpus.rs` freezes 16 workbooks from SplitMix64 seed `0x584c5358`. The valid
set contains three 50,000 by 16 numeric/date ledgers, three 12,500 by 16
shared-string catalogs with 100,000 distinct escaped UTF-8 strings, four
inline-string sparse grids, and six two-sheet workbooks with merged rectangles,
cached formulas, and mixed values. The archives total 24,597,306 compressed
bytes and 141,239,885 worksheet XML bytes. Thirty-two negative archives cover
relationship failures, out-of-grid addresses, unknown entities, excessive XML
nesting, and shortened deflate entries.

`peer.rs` compares ordered sheet catalogs and every cell in each full selected
range. Canonical records include one-based coordinates, empty, numeric, string,
boolean and error tags, and length-framed values. All 16 valid workbook grids
matched byte for byte. Hirsel and calamine rejected all 32 malformed archives.
`answers.txt` pins each workbook, negative archive, canonical grid, and
rejection-vector digest.

## Measurements

The scored rows use six interleaved pairs, with pair 0 as warmup and pairs 1
through 5 scored. Measurements ran on test host 5, Linux 7.0.0-22, Intel Core
i9-13900, with the `performance` governor. The box was shared, so each run took
a P-core with both threads idle and counted only if the other thread stayed at
most 3% busy. The shared kit was `1af6fe6e6c1e7445b58a7b16ed99ea2d4a27f993`;
rustc was 1.99.0 (`b940084d7eb6a299eb4bfeb8e34901bc051e7ac4`). All four events
reported 100% on `cpu_core`, with `cpu_atom` `<not counted>`.

| Row | Units | Hirsel cycles | Calamine cycles | Ratio | Hirsel instructions | Calamine instructions | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 16 | 280,374,336 | 565,320,674 | 0.496 | 1,176,982,930 | 2,119,590,512 | 0.555 |
| Numeric | 800,000 | 707,175,886 | 853,709,501 | 0.828 | 2,782,342,309 | 3,245,977,880 | 0.857 |
| Strings | 200,000 | 212,643,660 | 231,441,566 | 0.919 | 669,624,534 | 824,336,352 | 0.812 |

The reader this one replaced (documents commit
`86f3396e6275673635d4f7ef29698039d7babede`), built with the same kit, took these
median instructions over three runs:

| Row | Instructions before | Instructions now | Ratio |
| --- | ---: | ---: | ---: |
| Open | 1,215,592,695 | 1,176,979,629 | 0.968 |
| Numeric | 4,448,588,195 | 2,782,349,544 | 0.625 |
| Strings | 1,073,974,256 | 669,624,590 | 0.624 |

The XML reader (3.2.0) compares a whole `<c>` element with the last one read,
32 bytes at a time, and hands back the attributes and the text that differ. A
cell that holds only a value is read from that record without opening the
element, and any other cell takes the steps it always took. The shared strings
of a book are one text with the end of each entry, not a string apiece.

The release binary and the `--prof-markers --emit-evidence --json` twin have
the same SHA-256
`08df656bada90419ea746f0c03bc4d288cda75beed401b8be1cb997ba9206527`.
The pinned peer binary SHA-256 is `015046b18a0efa64932ebfbcc5003c53bc31f06ba0ece4c2bfc923d6f9b2364c`.

## Mining

Release perf samples and Hirsel profiles were inspected against calamine.
The hot code is the comparison of whole cell elements, inflating the sheet,
storing the cells and, on the string scan, looking up the shared strings.

Two reductions found in the earlier reader are registered and evaluated in
`tools/perf/mine/veins`. `x64-list-clone-shuffles` records a stack-reversing
record copy where GCC uses direct AVX2 moves. `x64-string-rechecks-length`
records a string-length comparison repeated inside the equality helper.
The timed scans no longer clone a cell list.
The workload also reproduces the existing `scalar-enum-drop-call` and
`x64-rc-share-cas-loop` defects. Each has a matching entry in
`defect_probes.hirsel`, and the four three-size reductions passed
`veins.evaluate` with seven matched pairs per size.
