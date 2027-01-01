# hcsv CSV startup and streaming queries

This workload measures the pinned pure-Hirsel `hcsv` command against `xan` 0.61.0. Setup builds `hcsv` from `hirsel-lang/htools` commit `4c9f5d69bf9724413e99df16886a85807311df55` and builds the peer from `medialab/xan` commit `b2018678d390cb301c097698861e8184738a7fd3`. The Hirsel package archive is [`package/csv_ops.hpkg`](package/csv_ops.hpkg), rooted at `sha256:43522258f1b8f07da4476d96b4e2d8569fed45fa8265c5b5dec1080d8dedfe5f`. The CLI drops three obsolete `waits` markers. Setup compares the compiled source with its mirror under [`source`](source) and verifies [`sources.sha256`](sources.sha256).

The peer build uses `RUSTFLAGS='-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1'` as requested. On toolchains that reject global LTO flags for build scripts, the Makefile retries with release-profile fat LTO and the same x86-64-v3 target so the final `xan` binary has the requested optimization settings. The codeload tarball is pinned by SHA-256 `70295c30bbd9a6d5e5d0c5848d57b84f2e0c01a22896e0a4e99fa639ef174aab`.

## Corpus and oracle

`peer generate` uses SplitMix64 seed `0x48435356` to freeze 64 RFC 4180 files with 128 rows and 12 mixed columns, a 23,888,602-byte warm table with 250,000 rows and 16 columns, and 32 negative files. Quoted commas, doubled quotes, numeric integer and float columns, and sparse null cells are present in both fixture classes. [`corpus.sha256`](corpus.sha256) records all 97 fixture digests.

`peer verify` compares byte-for-byte output for `count`, `headers --just-names`, `select`, `slice`, and both numeric and string `filter` predicates on every small fixture and on the warm table. It compares count, min, max, and sum summaries for `stats c1` and `stats c2` against the peer. The 32 malformed, missing-column, unknown-operator, and missing-path cases all require non-zero exit from both engines. [`answers.sha256`](answers.sha256) records the generated answer transcripts.

## Timed rows

The driver passes fixture paths relative to the granted setup directory.
It enables counters around the same child launch loop used for wall time.
Each row verifies the completed launch count and warm rows also verify the
input byte count before normalization.

Cold rows launch 501 fresh processes over the 64 small fixtures. Warm rows stream the 23.9 MB table once after it is resident in page cache. Measurements were collected on 2026-12-29 on test host 5 (13th Gen Intel Core i9-13900, P-core `0` from `0-15`, governor `powersave`, kit `243a7f4e4a`, resident workspace checkers disabled). The release image and `--prof-markers --emit-evidence --json` evidence twin reproduced byte-for-byte (SHA-256 `56644bd6e580bfeaae1fa285d409765e901eef34ffcd109c659ad6ca6f86808f`). Every counter row records `cpu_core=100.00%` with `cpu_atom=<not counted>` across 3 interleaved ABAB pairs in [`measurements.tsv`](measurements.tsv); medians are reported below.

| Row | hcsv wall | xan wall | hcsv instructions | xan instructions | hcsv cycles | xan cycles | hcsv IPC | xan IPC |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| cold-select | 0.569 ms/launch | 7.860 ms/launch | 247,422/launch | 20,729,090/launch | 329,154/launch | 9,847,041/launch | 0.752 | 2.105 |
| cold-count | 0.547 ms/launch | 7.285 ms/launch | 147,138/launch | 19,018,908/launch | 293,492/launch | 9,201,896/launch | 0.501 | 2.067 |
| warm-select | 20.9 ms | 31.9 ms | 216,157,745 | 356,677,139 | 41,818,043 | 85,800,252 | 5.169 | 4.157 |
| warm-filter | 54.9 ms | 193.6 ms | 218,955,063 | 1,043,405,687 | 44,765,436 | 271,804,198 | 4.891 | 3.839 |
| warm-stats | 15.8 ms | 33.4 ms | 149,350,302 | 496,289,268 | 33,886,032 | 110,073,588 | 4.407 | 4.509 |

`hcsv` now leads `xan` across all five rows: 29.9x–31.4x fewer cycles on cold startup, and 2.05x (`warm-select`), 6.07x (`warm-filter`), and 3.25x (`warm-stats`) fewer cycles on warm streaming. No new compiler vein was filed because all five rows beat the peer cleanly at 4.4–5.2 IPC.
