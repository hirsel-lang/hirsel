# XLSX streaming sheet read

This workload compares Hirsel's Office Open XML reader with `tafia/calamine`
0.41.0. The three timed rows open preloaded workbooks, scan a dense numeric
ledger, and scan a shared-string catalog. Disk I/O, corpus generation, process
startup, oracle hashing, and result disposal are outside each perf window.

## Reproduction

The pinned package archives are in [package](package), and `hirsel.lock` pins
the workbook and XLSX package roots. The archives were packed from
`hirsel-lang/documents` commit `aa40e12d2bda386f951fb39ca32ff85e067eb415`,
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
through 5 scored. Measurements ran on bazelbox-05, Linux 7.0.0-22, Intel Core
i9-13900, with the governor left at `powersave`. The box was shared, so each run
took a P-core with both threads idle and counted only if the other thread stayed
at most 2% busy. All 54 runs met that rule. The shared kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead`; rustc was 1.99.0
(`b940084d7eb6a299eb4bfeb8e34901bc051e7ac4`). All four events reported
100% on `cpu_core`, with `cpu_atom` `<not counted>`.

| Row | Units | Hirsel cycles | Calamine cycles | Ratio | Hirsel instructions | Calamine instructions | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 16 | 291,565,276 | 565,903,829 | 0.515 | 1,265,851,497 | 2,119,590,436 | 0.597 |
| Numeric | 800,000 | 1,549,198,071 | 852,402,045 | 1.817 | 5,838,741,817 | 3,245,977,903 | 1.799 |
| Strings | 200,000 | 408,538,062 | 220,413,984 | 1.854 | 1,323,100,819 | 824,336,357 | 1.605 |

The same runs timed the reader this one replaced (documents commit
`e569dcabf7ea7c8061add3d8549ae99feb60d82b`), built with the same kit:

| Row | Cycles before | Cycles now | Ratio | Instructions before | Instructions now | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 380,971,032 | 291,565,276 | 0.765 | 1,632,380,815 | 1,265,851,497 | 0.775 |
| Numeric | 2,184,850,870 | 1,549,198,071 | 0.709 | 8,357,152,567 | 5,838,741,817 | 0.699 |
| Strings | 589,950,536 | 408,538,062 | 0.692 | 1,960,527,262 | 1,323,100,819 | 0.675 |

The reader keeps a small state for each open element where it kept the path as
text, reuses one set of buffers for all cells, and adds each finished cell in
order. The XML reader (3.0.2) checks a tag against the last tag of the same shape
and copies only its attribute values.

The release binary and the `--prof-markers --emit-evidence --json` twin have
the same SHA-256
`936a57a73144405381b969e97cb0d1ebd55cbcbe7d1e330980a782b000e0faec`.
The pinned peer binary SHA-256 is `a5b684c939e132d46884dbafc17b53f0bf443eeba80f2c262c4615e1906147c7`.

## Mining

Release perf samples and Hirsel profiles were inspected against calamine.
The retained allocation peak was 559,609,648 bytes on the numeric scan and
173,287,760 bytes on the string scan. The hot code includes XML tag comparison,
XLSX cell capture, number rendering, and owned cell-list cloning.

Two reductions found in the earlier reader are registered and evaluated in
`tools/perf/mine/veins`. `x64-list-clone-shuffles` records a stack-reversing
record copy where GCC uses direct AVX2 moves. `x64-string-rechecks-length`
records a string-length comparison repeated inside the equality helper.
The workload also reproduces the existing `scalar-enum-drop-call` and
`x64-rc-share-cas-loop` defects. Each has a matching entry in
`defect_probes.hirsel`, and the four three-size reductions passed
`veins.evaluate` with seven matched pairs per size.
