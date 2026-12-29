# hsd streaming replacement and startup

This workload compares the pinned pure-Hirsel `hirsel-lang/htools` `hsd`
implementation at `56a8c88634271b14dcbdb763565fdabba43bf228` with
`chmln/sd` 1.1.0 at `4a7b216552d64134c0fa17a59b9d557d89019f0f`.
The Hirsel source is vendored unchanged under `hirsel/packages/sd` and
`hirsel/tools/hsd`, with two small workload-only adapters for direct library
fold and chunk-feed checks.

## Corpus

`driver.cpp` freezes a SplitMix64 corpus from seed `0x48534431`.

- 32 cold-start files are 4,096 bytes each.
- Four source and log files are 4 MiB each. `large.txt` is their deterministic
  16 MiB concatenation for the warm rows.
- The rows contain fixed-string `foo`, mixed-case `foobar`, capture records of
  the form `name-123`, bounded replacement controls, and `boundary-token`
  occurrences at 64-byte, 4 KiB and 64 KiB boundaries.
- `corpus.sha256` records every generated input digest.

## Oracle

`make check` builds the peer and three release Hirsel binaries, regenerates the
corpus, checks every input digest, then runs the independent C++ oracle.
Literal, capture-group, bounded-limit and case-folded rewrites are compared
byte-for-byte. The three direct `sd.feed` chunk widths produce one identical
SHA-256 output. Invalid regular expressions and missing paths must exit
nonzero for both CLIs. `answers.txt` records the input and expected output
SHA-256 values.

The bounded peer invocation uses `-A` because sd 1.1.0's default line mode
applies `-n` per line while hsd's block path applies it to the whole file.
That explicit mode makes the API contract identical.

## Timed rows

`startup` launches each CLI once for each of the 32 4 KiB files and measures
spawn through the successful in-place rewrite. `warm-literal` and `warm-regex`
run eight 16 MiB replacements per driver call. The Hirsel arm keeps the
matcher and output buffer alive across the eight calls. `stream-64`,
`stream-4096` and `stream-65536` measure a 16 MiB fixed-string feed with the
named producer chunk size. Corpus generation, digesting and oracle work stay
outside each perf window. Every row reports exact unit, byte and digest
checks against the peer.

The peer is built with `cargo build --release -p sd-cli`. Its release profile
supplies fat LTO and the Makefile supplies `-C target-cpu=x86-64-v3` and
`-C codegen-units=1`. Current rustc rejects `-C lto=fat` on proc-macro crates,
so the equivalent Cargo release-profile setting is used instead of passing
that flag globally.

## Profile note

A two-second `hirsel prof exec` capture of the warm literal loop attributed
most replacement work to `std/list/pair_block`, `std/list/find_prepared`, and
`sd.emit`. The capture had incomplete unwind coverage and no compiler remarks.
It is useful evidence for a later literal-search codegen vein, but it does not
establish a specific missed optimization by itself. No vein is admitted from
that profile without a paired compiler-vs-C control and a positive defect
probe.
