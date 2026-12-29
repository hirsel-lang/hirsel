# hcsv CSV startup and streaming queries

This workload measures the pinned pure-Hirsel `hcsv` command against `xan` 0.61.0. Setup builds `hcsv` from `hirsel-lang/htools` commit `78df9dd3cb5a00d5d79f29f4d7dde977092fb2be` and builds the peer from `medialab/xan` commit `b2018678d390cb301c097698861e8184738a7fd3`. The Hirsel package archive is [`package/csv_ops.hpkg`](package/csv_ops.hpkg), rooted at `sha256:07b04fd2d816e25ed80b334c3716740c3c112565756dd17dba0d3e7ac34017cf`. The exact source files are mirrored under [`source`](source) and checked by [`sources.sha256`](sources.sha256).

The peer build uses `RUSTFLAGS='-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1'` as requested. On toolchains that reject global LTO flags for build scripts, the Makefile retries with release-profile fat LTO and the same x86-64-v3 target so the final `xan` binary has the requested optimization settings. The codeload tarball is pinned by SHA-256 `70295c30bbd9a6d5e5d0c5848d57b84f2e0c01a22896e0a4e99fa639ef174aab`.

## Corpus and oracle

`peer generate` uses SplitMix64 seed `0x48435356` to freeze 64 RFC 4180 files with 128 rows and 12 mixed columns, a 23,888,602-byte warm table with 250,000 rows and 16 columns, and 32 negative files. Quoted commas, doubled quotes, numeric integer and float columns, and sparse null cells are present in both fixture classes. [`corpus.sha256`](corpus.sha256) records all 97 fixture digests.

`peer verify` compares byte-for-byte output for `count`, `headers --just-names`, `select`, `slice`, and both numeric and string `filter` predicates on every small fixture and on the warm table. It compares count, min, max, and sum summaries for `stats c1` and `stats c2` against the peer. The 32 malformed, missing-column, unknown-operator, and missing-path cases all require non-zero exit from both engines. [`answers.sha256`](answers.sha256) records the generated answer transcripts.

## Timed rows

Cold rows launch 501 fresh processes over the 64 small fixtures. Warm rows stream the 23.9 MB table once after it is resident in page cache. Each pair is pinned to one P-core, uses `HIRSEL_NO_RESIDENT=1`, and records `cpu_core=100.00%` with `cpu_atom=<not counted>` in [`measurements.tsv`](measurements.tsv).

| Row | hcsv wall | xan wall | hcsv instructions | xan instructions | hcsv cycles | xan cycles | hcsv IPC | xan IPC |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| cold-select | 0.915 ms/launch | 9.848 ms/launch | 582,965/launch | 20,782,328/launch | 527,009/launch | 15,592,130/launch | 1.106 | 1.333 |
| cold-count | 0.868 ms/launch | 9.855 ms/launch | 363,574/launch | 19,070,357/launch | 375,566/launch | 14,623,678/launch | 0.968 | 1.304 |
| warm-select | 152.4 ms | 81.8 ms | 987,986,973 | 356,978,558 | 360,714,540 | 140,164,079 | 2.739 | 2.547 |
| warm-filter | 386.8 ms | 213.9 ms | 2,488,312,254 | 1,043,735,731 | 1,019,658,501 | 417,438,061 | 2.440 | 2.500 |
| warm-stats | 95.5 ms | 92.6 ms | 704,222,162 | 498,359,712 | 232,561,846 | 197,671,977 | 3.028 | 2.521 |

The measured rows show Hirsel ahead on cold startup and Xan ahead on warm streaming. No compiler vein was filed because this landing records the workload and parity oracle without changing compiler codegen.
