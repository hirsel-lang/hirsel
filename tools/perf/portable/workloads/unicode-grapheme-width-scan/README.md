# Unicode 18 grapheme boundaries and terminal widths

This workload exercises the `unicode_text` toolchain package used by diagnostics,
the LSP and terminal renderers. It compares extended grapheme iteration and
byte-offset recovery with Rust `unicode-segmentation` 1.14.0 at
`35ee5c10a5ff119d9e9197a475bd27fbe260978f`. Both release builds target
`x86-64-v3`. The library and driver use `rustc --edition 2018 -C opt-level=3
-C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

## Inputs and comparison

Run the portable runner with `--rows unicode-grapheme-width-scan` on one pinned
core. Setup fetches the pinned Rust revision and Unicode 18.0.0 files. From the
setup directory, `make -f /path/to/workload/Makefile check` repeats the comparison
with the built Hirsel driver. The `measure` target also compares all five timed
guards for one pass.

The Rust generator draws from a single SplitMix64 stream seeded with
`0x55415839`. It fills 32,768 independent 256-byte blocks with whole fragments,
padding an incomplete tail with spaces. The 8 MiB corpus mixes ASCII source,
combining stacks on Latin, Greek and Cyrillic letters, Hangul jamo, Indic
conjuncts, CJK, adjacent flags, emoji ZWJ sequences, tabs, CRLF and controls.
The next 65,536 draws select byte offsets modulo the corpus length. The
little-endian u32 table includes 27,872 offsets inside UTF-8 scalars.
`corpus.sha256` pins both files and all seven UCD inputs.

Rust checks `grapheme_indices(true)` against every break in all 853 official
`GraphemeBreakTest` cases. Hirsel receives only the hex-encoded input strings.
The Rust adapter backs up to the containing scalar before calling
`GraphemeCursor::next_boundary` and checks its answer against the forward cuts.
Both engines independently emit every half-open cluster range, narrow cluster
width, narrow and wide total, and the next boundary for every vector byte
including the end. On the corpus they emit the same range and width records
for 3,919,811 clusters, plus the next boundary and span columns for each query.
Setup compares the entire binary output with `cmp`.

Rust builds its terminal width table from UCD properties. It implements the
policy in `compiler/hirsel-unicode-text/width.hirsel`, including zero-width
scalars, ambiguous width, flag pairs, presentation selectors, ZWJ sequences
and four-column tab stops. The Rust crate itself supplies segmentation only.

## Timed rows

| Row | Work per pass | Unit |
| --- | --- | --- |
| `graphemes` | Iterate all ranges and sum both endpoints | byte |
| `next-boundary` | Recover the next cut at each random byte offset | query |
| `cluster-cells` | Iterate all clusters and sum their narrow widths | byte |
| `cells` | Measure the entire text once per ambiguity policy | byte across both scans |
| `span-cells` | Measure narrow columns in the containing block for each query | query |

Span query number *i* starts at the selected byte and covers *i* modulo 32
bytes, clipped at the block end. Nonempty spans expand to touched clusters.
Empty spans return the insertion column twice. Each engine preloads the
immutable text, offsets and tables. Only the scans and result sums run inside
the clock and perf windows. The runner compares sums, pass counts and units
on every sample after the full setup comparison.
