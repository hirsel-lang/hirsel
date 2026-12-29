# XLSX streaming sheet read

This workload compares Hirsel's Office Open XML reader with `tafia/calamine`
0.41.0. The three timed rows open preloaded workbooks, scan a dense numeric
ledger, and scan a shared-string catalog. Disk I/O, corpus generation, process
startup, oracle hashing, and result disposal are outside each perf window.

## Reproduction

The pinned package archives are in [package](package), and `hirsel.lock` pins
the workbook and XLSX package roots. The archives were packed from
`hirsel-lang/documents` commit `86f3396e6275673635d4f7ef29698039d7babede`,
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
i9-13900, with the governor left at `powersave`. The box was shared, so each run
took a P-core with both threads idle and counted only if the other thread stayed
at most 2% busy. All 54 runs met that rule. The shared kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead`; rustc was 1.99.0
(`b940084d7eb6a299eb4bfeb8e34901bc051e7ac4`). All four events reported
100% on `cpu_core`, with `cpu_atom` `<not counted>`.

| Row | Units | Hirsel cycles | Calamine cycles | Ratio | Hirsel instructions | Calamine instructions | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 16 | 280,819,345 | 573,150,039 | 0.490 | 1,265,716,730 | 2,118,921,397 | 0.597 |
| Numeric | 800,000 | 1,139,453,988 | 853,987,918 | 1.334 | 4,567,645,916 | 3,245,977,405 | 1.407 |
| Strings | 200,000 | 341,652,290 | 228,691,233 | 1.494 | 1,106,603,677 | 824,335,278 | 1.342 |

The same runs timed the reader this one replaced (documents commit
`aa40e12d2bda386f951fb39ca32ff85e067eb415`), built with the same kit:

| Row | Cycles before | Cycles now | Ratio | Instructions before | Instructions now | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 292,739,688 | 280,819,345 | 0.959 | 1,265,852,548 | 1,265,716,730 | 1.000 |
| Numeric | 1,494,724,001 | 1,139,453,988 | 0.762 | 5,838,741,698 | 4,567,645,916 | 0.782 |
| Strings | 415,827,287 | 341,652,290 | 0.822 | 1,323,092,264 | 1,106,603,677 | 0.836 |

The XML reader (3.1.0) reads the text and the end tag of a `<v>` in one step, and
an element takes back the name of the last one that ended at its depth. A number
already spelled as General shows it, and text under a format that keeps it, are
copied without rendering. The book keeps a copy of its last selection only up to
16,384 cells, so these scans no longer copy theirs.

The release binary and the `--prof-markers --emit-evidence --json` twin have
the same SHA-256
`df3ccfc5038606ad6f7cfec4cc203378dc9850ad04ec3ecbb332a10e19cf903b`.
The pinned peer binary SHA-256 is `4ffd1a60dff3983c3f344e4179562818e3a3539e2669ca5c6f40d359f11339f4`.

## Mining

Release perf samples and Hirsel profiles were inspected against calamine.
The retained allocation peak was 290,809,568 bytes on the numeric scan and
99,687,680 bytes on the string scan. The hot code includes XML tag comparison,
XLSX cell capture, and releasing the cells.

Two reductions found in the earlier reader are registered and evaluated in
`tools/perf/mine/veins`. `x64-list-clone-shuffles` records a stack-reversing
record copy where GCC uses direct AVX2 moves. `x64-string-rechecks-length`
records a string-length comparison repeated inside the equality helper.
The timed scans no longer clone a cell list.
The workload also reproduces the existing `scalar-enum-drop-call` and
`x64-rc-share-cas-loop` defects. Each has a matching entry in
`defect_probes.hirsel`, and the four three-size reductions passed
`veins.evaluate` with seven matched pairs per size.
