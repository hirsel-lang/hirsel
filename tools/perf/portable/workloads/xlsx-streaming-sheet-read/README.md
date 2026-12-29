# XLSX streaming sheet read

This workload compares Hirsel's Office Open XML reader with \`tafia/calamine\`
0.41.0. The three timed rows open preloaded workbooks, scan a dense numeric
ledger, and scan a shared-string catalog. Disk I/O, corpus generation, process
startup, oracle hashing, and result disposal are outside each perf window.

## Reproduction

The pinned package archives are in [package](package), and \`hirsel.lock\` pins
the workbook and XLSX package roots. The archives were packed from
\`hirsel-lang/documents\` commit \`e569dcabf7ea7c8061add3d8549ae99feb60d82b\`,
\`packages/xlsx/xlsx.hirsel\`, \`stream.hirsel\`, and \`sheet.hirsel\`. The Rust
peer is built directly from the codeload archive of calamine commit
\`9022e357094bf006bb6f66ea040ba362c52c95ce\`.

\`\`\`bash
w=$PWD/tools/perf/portable/workloads/xlsx-streaming-sheet-read
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
  --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
\`\`\`

\`Makefile\` verifies every source and package SHA-256 before compiling. It uses
\`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1
-C target-cpu=x86-64-v3\` for the peer. The package tests are discovered by
Linux CI through \`ci-check portable-laws\`.

## Corpus and oracle

\`corpus.rs\` freezes 16 workbooks from SplitMix64 seed \`0x584c5358\`. The valid
set contains three 50,000 by 16 numeric/date ledgers, three 12,500 by 16
shared-string catalogs with 100,000 distinct escaped UTF-8 strings, four
inline-string sparse grids, and six two-sheet workbooks with merged rectangles,
cached formulas, and mixed values. The archives total 24,597,306 compressed
bytes and 141,239,885 worksheet XML bytes. Thirty-two negative archives cover
relationship failures, out-of-grid addresses, unknown entities, excessive XML
nesting, and shortened deflate entries.

\`peer.rs\` compares ordered sheet catalogs and every cell in each full selected
range. Canonical records include one-based coordinates, empty, numeric, string,
boolean and error tags, and length-framed values. All 16 valid workbook grids
matched byte for byte. Hirsel and calamine rejected all 32 malformed archives.
\`answers.txt\` pins each workbook, negative archive, canonical grid, and
rejection-vector digest.

## Measurements

The scored rows use six interleaved pairs, with pair 0 as warmup and pairs 1
through 5 scored. Measurements ran on bazelbox-03, Linux 7.0.0-22, Intel Core
i9-13900, P-core 6, with the governor changed from \`powersave\` to
\`performance\` and restored by an exit trap. The shared kit was
\`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1\`; rustc was 1.99.0
(\`b940084d7eb6a299eb4bfeb8e34901bc051e7ac4\`). All four events reported
100% on \`cpu_core\`, with \`cpu_atom\` \`<not counted>\`.

| Row | Units | Hirsel cycles | Calamine cycles | Ratio | Hirsel instructions | Calamine instructions | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Open | 16 | 419,841,006 | 566,186,732 | 0.742 | 1,852,994,559 | 2,119,590,362 | 0.874 |
| Numeric | 800,000 | 2,366,420,342 | 850,037,341 | 2.784 | 9,087,707,318 | 3,245,977,881 | 2.800 |
| Strings | 200,000 | 659,920,521 | 220,673,914 | 2.991 | 2,144,852,432 | 824,336,346 | 2.602 |

The release binary and the \`--prof-markers --emit-evidence --json\` twin have
the same SHA-256
\`852e1cddf36fc5aadb52bf97e8385bc366b5e968c30949e422d9099e27913185\`.
The pinned peer binary SHA-256 is \`12e38db04121e55dea4e764f35bf1ee14a1f734e8a26b76dceb42b66556f7592\`.

## Mining

Release perf samples and Hirsel profiles were inspected against calamine.
The retained allocation peak was 570,389,236 bytes on the numeric scan and
164,340,424 bytes on the string scan. The hot code includes XLSX cell capture,
XML name interning, shared-string resolution, and owned cell-list cloning.

Two new isolated reductions are registered and evaluated in
\`tools/perf/mine/veins\`. \`x64-list-clone-shuffles\` records a stack-reversing
record copy where GCC uses direct AVX2 moves. \`x64-string-rechecks-length\`
records a string-length comparison repeated inside the equality helper.
The workload also reproduces the existing \`scalar-enum-drop-call\` and
\`x64-rc-share-cas-loop\` defects. Each has a matching entry in
\`defect_probes.hirsel\`, and the four three-size reductions passed
\`veins.evaluate\` with seven matched pairs per size.
