# `git-line-diff`

Measures `git.repository.compare_text` from `hirsel.ai/git@1` (Myers and Histogram
separately, exact whitespace, no blank suppression, no readable placement, zero
context) against an independently written C twin (`peer.c`) of the same algorithm.

## Running

From an unpacked portable bundle:

```sh
bash hirsel-perf/run --rows git-line-diff
```

Or prepare and measure separately:

```sh
bash hirsel-perf/run --prepare --rows git-line-diff
bash hirsel-perf/run --measure --rows git-line-diff
```

## Equal work

Both engines read the same pre-generated binary pair file before the measurement
window, verify every pair once before the window, and then run `rounds` timed
passes inside a `perf_window` (with `instructions:u`, `cycles:u`, `branch-misses`,
`cache-misses` and monotonic `kernel_ns`).

Inside each comparison, both sides perform the same work:

- Start from the raw byte slices of `old` and `new`.
- Split lines into offset lists, run the full Myers or Histogram line comparison,
  slide change runs, and materialize the `LineChange` list.
- Allocate and free all offset arrays, scratch tables, and the output change list
  on every call (matching `git.repository.compare_text`, which consumers call).
- Compare lines of at most 32 bytes in one masked step. Hirsel first checks that both texts
  hold 32 bytes there; the twin loads its file with 32 spare bytes after it instead.
- Fold a cheap per-pair summary (`brief_sum`) inside each timed round and check
  that every round matches the checked pass.

Both sides target `x86-64-v3`: Hirsel is built with
`--release --frozen --target-cpu x86-64-v3`, and `peer.c` is built with GCC
`-O3 -march=x86-64-v3 -Wall -Wextra -Werror`.

## Inputs

`corpus.c` generates four deterministic binary corpora with fixed SplitMix64 seeds
(no downloads):

- `short.bin` (600 pairs, 5 to 30 lines): edge cases (identical, empty, single-line,
  all-changed, moved repeated lines, CRLF vs LF, missing final LF on either or
  both sides) plus 584 source-like pairs with scattered edits, moved blocks and
  re-indented blocks.
- `source.bin` (16 pairs, 2,000 to 4,500 lines): source-like files with scattered
  edits, moved blocks, re-indented blocks, and missing final LF cases.
- `large.bin` (2 pairs, ~3 MB each): one ~94k-line file with a handful of edits,
  and one ~94k-line file with roughly half its lines (~47k lines) inserted and a
  missing final LF.
- `repeats.bin` (16 pairs, 800 to 2,500 lines): repeat-heavy files exceeding
  Histogram's 64-occurrence cap, pure high-frequency inputs that force Histogram
  fallback to Myers, tied rarity-1 anchor runs, and isolated frequent-line matches.

The source-like line generator was calibrated against 529 non-law MIT `.hirsel`
files (412,197 lines) in `hirsel-lang/git`:

| Statistic | Measured MIT source | Generated `source.bin` |
|---|---:|---:|
| Mean line length (with LF) | 32.5 B | 30.7 B |
| Line length p25 / p50 / p99 | 17 / 24 / 98 B | 17 / 25 / 96 B |
| Per-file duplicate line share | 0.297 mean (0.306 median) | 0.297 mean (0.297 median) |
| Blank line share | 0.039 | 0.041 |

## Checks

- Before the timed window, both sides rebuild every pair's target bytes from
  unchanged spans of `old` plus inserted spans of `new`, and compute a 64-bit
  FNV-1a digest over the ordered zero-context unified tuples
  `(old_start, old_count, new_start, new_count)` of every pair.
- The runner requires `/rounds`, `/pairs`, `/units`, and `/digest` to match
  across both engines and every sample.
- During `setup`, both sides verify exact tuple-by-tuple equality on all eight
  `(algorithm, corpus)` combinations, then run two deliberate fault checks —
  one flipped byte in a tuple file and one flipped byte in an input file — and
  require both `hirsel` and `peer` to reject both faults.
