# Equivalent source forms

Build once on a measurement host with the shared kit. Run the binary in
a writable output directory. Set `source` to the final path of this
run's raw JSONL and record the benchmark commit alongside the results.

```bash
set -euo pipefail
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
export HIRSEL="$HIRSEL_CACHE_DIR/compiler-kit/hirsel"
run=$(mktemp -d "$HOME/.cache/hirsel-scratch/variants.XXXXXXXX")
revision=$(head -1 "$HIRSEL_CACHE_DIR/compiler-kit/revision")
"$HIRSEL" build tools/perf/variants --release --locked -o "$run/variants"
(cd "$run" && ./variants "$revision" "${source:?set the final raw.jsonl path}")
```

The command replaces `raw.jsonl` and `variants.jsonl` atomically, each
in the run directory. Archive the raw file first. To publish leads, copy
the second file to a temporary file in `discovery-inputs` and rename it
to `variants.jsonl`, even when empty. Join by ID. An ID names the two
source forms in left-to-right order, independent of which was faster.

## What stays fixed

* [count_below](../portable/workloads/vector/reduce/main.hirsel) counts
  unsigned words below an invariant limit with wrapping addition. Compare
  `x < limit` to `limit > x`, an early `continue` for `x >= limit`, and
  the same predicate in a helper. The oracle counts the complement.
* [r_u32](../../../compiler/hirsel-source/syntax_wire.hirsel) checks a
  little-endian word and advances a cursor with a sticky success flag.
  Compare the local checked read to the helper and to one span guard.
  With the span guard fixed, compare cursor increments to `start + i * 4`.
  The observable result is an ordered base-31 checksum modulo 2³²,
  or `None` if the request does not fit. The oracle uses the words
  before encoding. This isolates a reader inside the compiler.

Generate the PCG stream with `std.rand.new(seed, words)` outside timing.
Each arm warms once and scans the same input once per sample. Check every
returned digest after the clock stops. The two nanosecond arrays share
pair indices. Nine pairs alternate AB and BA. Report each arm's median
in ps per word, the median paired right/left ratio and its relative
median absolute deviation (MAD) in parts per million.

Screen for at least eight pairs in the same direction and a slower/faster
ratio of at least 1.15 whose excess exceeds four times the largest relative
MAD of the arms and paired ratio. Recheck candidates with a second seed,
length, threshold and byte alignment, starting BA. Emit a lead only if
the same direction passes both times. These observations measure kernels.
They establish neither application frequency nor end-to-end savings.

The differential law covers empty and short inputs, unsigned boundaries,
ties, vector tails, unaligned reads, trailing bytes and truncation.

```bash
"$HIRSEL" test tools/perf/variants --all --release --locked --test-timeout 300 \
  --exact local/perf_variants@1/main/source_forms_preserve_results
```
