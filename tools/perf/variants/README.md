# Matched peers and equivalent source forms

Build once at the repository root on the measurement host. Use a new
writable directory for each run. Keep the benchmark commit with its results.

```bash
set -euo pipefail
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
export HIRSEL="$HIRSEL_CACHE_DIR/self-host/hirsel"
if [[ "$HIRSEL_CACHE_DIR/compiler-kit/hirsel" -nt "$HIRSEL" ]]; then
    HIRSEL="$HIRSEL_CACHE_DIR/compiler-kit/hirsel"
fi
run=$(mktemp -d "$HOME/.cache/hirsel-scratch/variants.XXXXXXXX")
revision=$(head -1 "$(dirname "$HIRSEL")/revision")
"$HIRSEL" build tools/perf/variants --release --locked --grant Exec=host -o "$run/variants"
git rev-parse HEAD > "$run/revision"
```

## Matched peers on Linux x86-64

Set `CPU` to one idle core. Stage the unchanged [GCC twins](../mine/veins/)
listed in [peers.json](peers.json). Each entry pins the SHA-256 of
`main.hirsel`, one zero byte and `twin.c`, the middle iteration count and
its expected checksum from the vein baseline. The target reads unsigned
LEB128 indices. The control scans length-prefixed records without a
five-byte decode loop.

```bash
cp tools/perf/variants/peers.json tools/perf/mine/veins/vein.hdata "$run/"
cp -r tools/perf/mine/veins/{short-loop-early-exit,loop-bounded-counter-overflow} "$run/"
(cd "$run" && taskset -c "${CPU:?select an idle core}" ./variants --peers "$HIRSEL")
```

The runner builds Hirsel in release mode using the shared cache. GCC and
both Clang arms compile the same C file at `-O3 -march=x86-64 -ffp-contract=off`.
Only the ablation adds `-fno-unroll-loops`. The external tools live under
`/usr/bin`. Missing Clang leaves the Hirsel/GCC comparison available.
Package tests have no process grant and use captured data shapes.

Each arm gets the same argument for one warmup and nine timed runs.
Order reverses every round. Runtime measures launch through exit, including
input generation and output. Every run must print the exact decimal u64
line and exit zero. The outcome vocabulary is `Ok(n)` or `Trap(cause)`.
Traps require empty stdout and identical exit codes, using the differential
oracle's status convention. Signals, bad checksums and partial output
invalidate the arm. Traps never yield speed claims.

The single Hirsel build records its cache status. C compile time includes
linking and uses five alternating rounds with stable executable hashes.
Separate Clang builds write YAML optimization records. Each must reproduce
the timed executable's hot instructions. GNU objdump isolates the configured
symbol without addresses or raw bytes. Attribution requires the baseline
alone to report `!Passed loop-unroll/FullyUnrolled` at the pinned line,
matching other successful passes, different instruction hashes and a change
from shifts by 7, 14, 21 and 28 to a variable shift. Both roles use this test.

### Reading ablations.json

The file is an array of [PeerReceipt](../model/ablation.hirsel) records (version 1).
Join on `case_id`, `mechanism` and `role`. Check the kit revision, geometry,
iterations and flags before reusing a result. The `artifacts` directory holds
the disassembly and YAML for each case. Absent optional fields mean missing
data. Each comparison names its baseline and variant. Signed deltas subtract
the baseline from the variant, using arm medians for times and whole
executable bytes for size. Paired ratios divide variant by baseline.

`Attributed` identifies an external Clang runtime effect only. `Unknown`
retains the evidence and reason, including for unchanged code. Read the
runtime and compile statuses independently. A resolved difference needs
all but one pair agreeing, relative MAD at most 5% and a median paired
ratio differing from unity by more than both 1% and four times the largest
relative MAD across both arms and their paired ratios. Hirsel build time is
a single observation, so only C comparisons have paired compile deltas.

## Equivalent source forms

Set `source` to the final path of this run's raw JSONL.

```bash
(cd "$run" && ./variants "$revision" "${source:?set the final raw.jsonl path}")
```

The command replaces `raw.jsonl` and `variants.jsonl` atomically, each
in the run directory. Archive the raw file first. To publish leads, copy
the second file to a temporary file in `discovery-inputs` and rename it
to `variants.jsonl`, even when empty. Join by ID. An ID names the two
source forms in left-to-right order, independent of which was faster.

### What stays fixed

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
"$HIRSEL" test tools/perf/variants --release --locked --test-timeout 300
```
