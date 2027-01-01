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

The runner invokes `make check` in its setup directory with the bundle's
compiler. The driver, both CLIs, the Hirsel warm benchmark and the corpus all
stay in that directory. The check verifies all 115 fixture SHA-256 entries
and compares `hsed` with uutils/sed under `LC_ALL=C.UTF-8`.
The frozen `answers.txt` receipt contains 1,056 valid script/input comparisons
(16 scripts across 64 cold files and two warm files) plus 32 malformed cases.
Every valid case has exact stdout bytes and exit status 0. Every malformed case
has a nonzero exit from both implementations.

## Timed rows

`startup` launches a fresh process for each of the 64 cold files in each of
501 rounds, giving 32,064 launches per engine. The driver checks every exit
and compares stdout byte for byte with the output verified in setup for that
file. It reports the median and p95 of the individual launch times. The
measured script is `script00`, while all scripts remain covered by the oracle.

`warm-compile` times 16 calls to `sed.compile`. The peer starts one CLI process
per script with an empty input. For `warm-execute`, Hirsel loads the files and
compiles a program per script and input before the timer, then executes each
script on both 100,000-line files. The peer executes the same 32 combinations
once each, including CLI startup, script compilation and file reading. These
rows compare the Hirsel API with a CLI. They cannot isolate the peer's regex
engine cost.

Each warm row reports total nanoseconds divided by 16 scripts. Both engines
start and stop the hardware counters around their measured work, then hash
the results. The runner verifies the script count, byte count and digest of
each sample against both the pinned answer and the other engine.

## Earlier measurements

`measurements.tsv` and the profile below predate epoch 2. Earlier warm rows
used inconsistent timing windows and ran the peer execution twice to compute
its digest and size separately. Those measurements cannot serve as a baseline
for the current rows.

A two-second `hirsel prof exec` capture of the warm execution binary recorded
1,977,785,734 sampled user cycles and 7,361,927,907 sampled instructions with
zero lost samples. The top attributed functions were `sed.execute`,
`regex.scan_behind`, `regex.scan_ahead`, `std/string/piece`,
`sed.selected`, `std/list/scan_byte_hits` and `sd.rewrite`. The capture was
marked degraded because 14 stacks failed to unwind and compiler remarks were
missing. No IR or assembly evidence establishes a distinct compiler codegen
defect, so no vein or defect probe is filed.
