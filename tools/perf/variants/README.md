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

## Pass screen

The [checklist](../discovery/passes.tsv) also drives the broader C twin
screen. Use the same Linux CPU and scratch directory rules as above, with
the published live kit, GCC and Clang installed under `/usr/bin`.

```sh
run=$(mktemp -d)
taskset -c "$CPU" make -f tools/perf/variants/Makefile passes CPU="$CPU" RUN="$run"
```

By default this runs nine veins. Override `VEINS` with comma-separated
vein directory names. Each of the 52 switches changes one option on
`-O3 -march=x86-64-v3 -ffp-contract=off`. A leading `--` goes through
Clang's `-mllvm`. A GCC switch beside an LLVM name measures the closest
GCC analogue. A dash means no independent switch was used for this
toolchain, including mandatory lowering and passes coupled to other
optimizations. Switching off a phase can change decisions downstream.

First check each compiler against the vein's largest recorded answer.
Scale its iteration count toward 8 ms and require the enabled result on
every replay. Equal binary hashes leave both sample lists empty. Changed
binaries get a warmup and nine alternating pairs, timed from launch to
exit. The output `pass-trials.json` records compiler versions, geometry,
checksums and raw nanoseconds. Pass it as `TRIALS` to the
[coverage join](../discovery/README.md#optimization-checklist-and-port-coverage).
Discovery checks the switch and source digest, reuses the paired test
above and shows the largest resolved ratio of minimum disabled time to
minimum enabled time. This screens for sensitivity on the measured twins.
Only the separate matched-peer test checks attribution in the hot code.
Neither establishes how much Hirsel would gain.

## Two-kit score

From the repository root on Linux x86-64-v3, set `PREV` and `CURR` to
absolute kit executable paths ending in `/hirsel` with sibling `revision`
files. Use a single logical `CPU` with access to user performance counters.
Install Rust, GCC, perf and the native portable peers in
`$HOME/.cache/hirsel-bench-peers` as for the portable benchmarks. Use a
scratch directory outside the checkout.

```sh
run=$(mktemp -d)
taskset -c "$CPU" make -f tools/perf/variants/Makefile score-kit CPU="$CPU" RUN="$run" PREV="$PREV" CURR="$CURR" SHARDS="tools/perf/corpus/programs tools/perf/corpus/gccvect"
```

Omitting `SHARDS` includes every directory under `tools/perf/corpus` with
a ledger. Keep the same shards, sources and divisor when comparing runs.
Reuse `RUN` for repeated builds of the same suite to reuse unchanged Rust
peers. The runner compares the three `list` catalogs and uses the same
suggested rounds for all arms. The first run with 160 programs and 776
GCC probes took 13m19s to sample on one core. For a shorter comparison
between kits, `ROUNDS_DIVISOR=8` reduces each corpus round count by a
factor of eight, rounded down to at least one. This took 8m46s to sample
and 12m16s including builds. Fixed process costs then account for more of
the counter totals. On the same kit, the held-out GCC cycle ratio fell
from 1.971× to 1.570×. Use full rounds to compare with the baseline.

The [Makefile](Makefile) pins a pool of 20 portable workloads with
reproducible local inputs and native peers. Within each portfolio axis,
sort by SHA-256 of `20270101/<entry directory name>` without a newline.
Take at most two per axis and one per family, recording the 16 selected
entries in `portfolio`. Use the first manifest row with all its peers.
The portable judge checks the row's expected fields and equality fields.
Corpus rows must return the same digest on every run. Failed comparisons
appear under `wrong answer` and contribute no ratios.

`score.txt` uses the miner's three-arm rotation and independent minima
over three repetitions per arm. `perf stat` counts user cycles and
instructions over the process lifetime including setup. Time comes from
the workload's kernel timer or ps per element. Each triple gives previous
kit / peer, current kit / peer and current / previous. Lower is better.
Group ratios are geometric means. The combined portfolio gives each
workload equal weight by first averaging its peer ratios geometrically.
The three worst open and portfolio rows use current cycles relative to
the peer. A change in wall time alone never labels a kernel slower.
Only aggregate ratios and wrong answers are shown for held-out rows.
One ledger note beginning with `held-out` covers every alias. In
`gccvect`, an even last hex digit of the kernel name's SHA-256 also
selects a holdout. Discovery applies the same rules before ranking.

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

## Continuous representation mining

From the repository root on Linux x86-64, choose an idle CPU and a new
absolute output directory under the shared scratch directory. The [Makefile](Makefile)
uses the newer shared compiler, the normal shared cache and the existing
[Place call transport](../portable/workloads/place-call/). It runs the
same variants executable with `--mine`. This mode needs GCC, binutils and
the shared pack tools. It has no Clang dependency.

```bash
export RUN="$HOME/.cache/hirsel-scratch/representation-$(date +%s)"
make -f tools/perf/variants/Makefile mine RUN="$RUN" CPU="${CPU:?select an idle core}"
git rev-parse HEAD > "$RUN/revision"
```

Archive `mining.json`, `variants.jsonl`, the revision files and the image
directories named by the receipt. Each contains the generated sources,
build report, executable and disassembly. Publish leads through the same
`discovery-inputs` producer as the source-form measurements, using a distinct
file such as `representation.jsonl` so both sets remain available. Join on
`variants.<family>.<consumer>.<stream>.<form>`. These are owner leads.
Only a real consumer replay can establish an application benefit.

### Receipt version 1

[Mining, Measurement, Image and Sample](mining.hirsel) define the typed
JSON output. [Controls](controls.hirsel) defines the SQLite and admission
records. One run keeps its kit revision fixed. Each form has one release
build. `image.build_ns` is elapsed compiler invocation time including
linking. Read `artifact_hit` alongside it. A hit measures cached delivery.
Code and static sizes are the actual `.text.hirsel` and `.hirsel_atom_data`
section sizes. `extra_static_bytes` subtracts the first form of the same
series and includes object headers and alignment. `hot` counts instructions
attributed to kernel.hirsel within DWARF function extents, excluding literal
data. It records an excerpt, digest, calls and byte-vector compares.
The full disassembly includes helpers attributed to other source files.

Each form runs in a fresh process for each of nine small and nine large
samples. Arm order alternates. The timed interval covers only the kernel,
with input construction and Linux smaps_rollup reads outside it. Each
successful sample checks exit, digest and work against the [scalar oracle](oracle.hirsel).
`operations` counts visits, including 16 passes for tag scans.
`ns_per_op` is the large median divided by operations. The two
[paired deltas](../model/ablation.hirsel) compare with the first form
at the large and small sizes. Owner dispatch requires a changed hot
body and a resolved improvement of at least 15% at both sizes. The
vector and return comparisons also require the expected instructions.
Unstable timings remain Unknown. Alias, unwind and inline table controls
never generate speed leads against unlike work.

`rss_delta` and `pss_delta` are signed differences of separate process
medians in bytes. Divide by `large_rows - small_rows` to estimate marginal
bytes per input. Page rounding and process noise can yield a small negative
difference for constant space. `reservation_bytes` counts only the modeled
containers' logical ChargeV1 data reservations. Static tables and scalar
returns have zero such reservation. AWK reserves 16 slots regardless of
iteration count. No memory counter is used to calculate a logical budget.

### Inputs and controls

The [series](matrix.hirsel) use deterministic models of the compiler
consumers. The rates are controlled inputs for comparing forms.

* The same 256-row cycle drives each scan and static table. AddressPart
  marks every eighth value as having a base and varies its cost modulo
  seven. BindingKind includes mutable and deferred locals. ReadState
  includes open and changed reads. ItemKind visits every protocol code.
  Optional tag scans hold Some throughout. Niche scans exercise both
  absent states independently.
* Inverse stream 0 selects only known codes. Stream 1 keeps the full
  mixed byte including holes. The full-domain control uses tag 255 as
  data. The sparse u32 control has three cases and allocates no inverse
  table. The SQLite control replays the original three input sizes and
  GCC twin and retains the actual 8-byte stride and 0/2/4 load evidence.
* ReadState returns compare a direct helper with one kept out of line by
  a cold recursive edge. Markdown follows call-result-copied-into-enum.
  Stream 0 never constructs Code, 1024 constructs one per 1024 events,
  2 alternates and 1 always constructs it. The alias retains the original
  value, the unwind control forces a logged destruction every 1024 rows.
  The split form stores a tag and common payload for every row, with the
  remaining three words in a side table. AWK compares Count and set_number
  with numeric slots alone or a fresh owning overwrite every 31 steps.
  The drop witness reports the exact overwritten index in order.
* Physics varies a cold field from one to eight words. Stream 0 reads
  just the hot field. Stream 1 reads it and one cold word. Compare
  Columns, List and separate lists within the same stream and width.
  Native column_row uses row stride. Compare streams separately to see
  the cost of projecting one additional field.
* The bounded Place sends typed lists and four byte lanes between a caller
  and a target in the same pack. Each Place has a 1 MiB cap. The target
  measures a nested 8192-byte budget inside the 65536-byte entry. It checks
  exact and one-byte-short admission, maximum rows, growth from 128 to
  256, the refund on drop and an oversized reserve with unchanged contents.
  The caller checks every mutated value and the ordered effect digest.
  Separate from the rows admitted under the 8 KiB Place cap, `admission.rss_delta`
  and `admission.pss_delta` measure native memory growth from `small_rows`
  (131,072) to `large_rows` (1,048,576), about 8.0, 1.0 and 16.0 bytes per
  element for bare, wrapped and optional lists respectively, with native
  width matching the charge in the observed `PhysicalAlso` cases.
  `admission` records LogicalOnly when capacity falls while both marginal
  RSS and PSS for both arms are within 5% of one byte per row. PhysicalAlso
  requires more than two bytes per row on both counters. Inconclusive
  measurements remain Unknown. These are bounded model results, without
  any change to charging or transport.
