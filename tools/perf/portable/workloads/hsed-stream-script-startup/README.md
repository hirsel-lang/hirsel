# hsed script compilation and startup

This workload compares the pinned pure-Hirsel `hirsel-lang/htools` `hsed` and
`hirsel.ai/sed` implementation at
`14064d78132d327f61bf002ec36dae50c2792147` with `uutils/sed` 0.3.0 at
`3b464d115afddedf2271ff7b3d9564aa2103d752`.

The vendored Hirsel sources are the exact `packages/sd`, `packages/sed` and
`tools/hsed` consumers from that htools revision. The peer is built with
`cargo build --release --bin sed`. Current rustc rejects global `-C lto=fat`
for proc-macro crates, so the Makefile uses the equivalent release-profile
`CARGO_PROFILE_RELEASE_LTO=fat` with `RUSTFLAGS='-C target-cpu=x86-64-v3
-C codegen-units=1'`.

## Corpus

`driver.cpp` freezes a SplitMix64 corpus with seed `0x48534544`.

- 64 cold-start files contain 128 structured log or source-code lines and exactly 8,192 bytes each.
- The warm input is two 8.4 MB files with 100,000 lines each, for 200,000
  structured log and source-code lines in total.
- 16 valid scripts cover line-number and regular-expression ranges, global ERE
  substitutions with backreferences, ASCII and UTF-8 `y///` transliteration,
  quiet `p` and `=` filters, nested blocks, `d` and `q` exits, and `i`/`a`/`c`
  actions.
- 32 malformed scripts cover unterminated expressions, bad addresses,
  unclosed blocks, invalid flags and unequal translation strings.

`corpus.sha256` records all generated inputs and scripts. Fixture generation is
outside every timed window.

## Oracle

`make check` rebuilds the peer, regenerates the corpus, checks all 115 fixture
SHA-256 entries and compares `hsed` with uutils/sed under `LC_ALL=C.UTF-8`.
The frozen `answers.txt` receipt contains 1,056 valid script/input comparisons
(16 scripts across 64 cold files and two warm files) plus 32 malformed cases.
Every valid case has exact stdout bytes and exit status 0. Every malformed case
has a nonzero exit from both implementations.

## Timed rows

`startup` alternates fresh direct process launches over the 64 cold files, with
501 launches per implementation and a complete stdout and exit check on every
launch. The measured script is `script00`, while all scripts remain covered by
the oracle.

`warm-compile` times `sed.compile` for all 16 scripts. `warm-execute` compiles
once outside the timer and times single-threaded line-by-line `sed.execute` over
both 100,000-line warm files. The peer rows use the matching script and input
sequence. Input loading, fixture generation, oracle comparison and hashing are
outside the scored windows.

## Profile note

A two-second `hirsel prof exec` capture of the warm execution binary recorded
1,977,785,734 sampled user cycles and 7,361,927,907 sampled instructions with
zero lost samples. The top attributed functions were `sed.execute`,
`regex.scan_behind`, `regex.scan_ahead`, `std/string/piece`,
`sed.selected`, `std/list/scan_byte_hits` and `sd.rewrite`. The capture was
marked degraded because 14 stacks failed to unwind and compiler remarks were
missing. No IR or assembly evidence establishes a distinct compiler codegen
defect, so no vein or defect probe is filed.

## Paired receipt

`measurements.tsv` records a pinned-core ABAB run with `cycles:u`,
`instructions:u`, the driver monotonic wall-time fields and the hybrid PMU
check. `cpu_atom` was `<not counted>` on every arm.

| row | order | engine | driver ns | cycles:u | instructions:u | run wall s |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| startup | A1 / A2 | Hirsel | 266,348 / 266,796 median | 13,475,590,613 / 13,483,560,439 | 9,574,459,322 / 9,574,055,102 | 8.83 / 8.85 |
| startup | B1 / B2 | uutils/sed | 631,727 / 633,762 median | 49,158,287,859 / 49,307,112,201 | 67,078,243,775 / 67,078,304,775 | 20.59 / 20.66 |
| warm-compile | A1 / A2 | Hirsel | 213,016 / 220,267 | 11,541,989 / 11,400,889 | 21,144,995 / 21,144,990 | 0.02 / 0.01 |
| warm-compile | B1 / B2 | uutils/sed | 634,007 / 633,920 | 23,390,399 / 23,325,581 | 32,339,939 / 32,342,730 | 0.01 / 0.01 |
| warm-execute | A1 / A2 | Hirsel | 440,534,734 / 439,441,171 | 2,078,838,401 / 2,079,360,939 | 8,109,555,558 / 8,109,555,547 | 0.52 / 0.52 |
| warm-execute | B1 / B2 | uutils/sed | 1,082,758,297 / 1,089,450,485 | 4,743,264,485 / 4,780,499,766 | 15,843,519,550 / 15,843,625,622 | 1.09 / 1.09 |

The startup row performed 32,064 fresh launches per arm, and the warm rows
kept the input and digest equal across the pair. The external wall column is a
coarse receipt from `/usr/bin/time`; the driver nanosecond field is the scored
wall-time value.
