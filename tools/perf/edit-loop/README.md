# Compilation benchmarks

Use `edit-loop compare` to measure the time between launching a compiler and getting its result. It covers new applications, two unchanged invocations, a one-body edit, the next unchanged invocation and undo. The optional compiler workload also separates the first edit after the unchanged builds from a subsequent edit. [Edit to running result](#edit-to-running-result) measures the full build and application run for archived Hirsel projects.

## Run a comparison

Start in the Hirsel checkout on a quiet Linux x86-64 host. Choose one idle logical CPU from `taskset -pc $$`, preferably a performance core with an idle sibling. Set `CPU` to its number. Use an installed Hirsel kit with a sibling `revision` file, the normal shared cache, Git, GNU tar and coreutils. For external comparisons put rustc with edition 2024 support, Go and GCC on `PATH`. The data structures use Go 1.27. The compiler-only selection needs no peer toolchains.

Build the runner once. The examples use the public [benchmarks repository](https://github.com/hirsel-lang/benchmarks) beside the Hirsel checkout, under the name `hirsel-public-benchmarks`. Set `BENCHMARKS` to a different absolute path if needed.

```bash
set -euo pipefail
REPO="$PWD"
BENCHMARKS="${BENCHMARKS:-$(dirname "$REPO")/hirsel-public-benchmarks}"
export HIRSEL="$(readlink -f "${HIRSEL:-$HOME/.cache/hirsel/live/hirsel}")"
export HIRSEL_CACHE_DIR="${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}"
mkdir -p "$HOME/.cache/hirsel-scratch"
RUN="$(mktemp -d "$HOME/.cache/hirsel-scratch/compare.XXXXXXXX")"
HIRSEL_MAX_JOBS=8 "$HIRSEL" build tools/perf/edit-loop --release --frozen \
  --package-store core/vendor --grant Exec=host -o "$RUN/edit-loop"
cd "$RUN"
```

Run the full comparison with Cargo on `PATH`, or pick a smaller example below. Omit `--cargo` to skip Cargo project builds. Choose a new relative output directory each time. The runner prints the path to its Markdown report.

```bash
taskset -c "${CPU:?choose one allowed CPU}" ./edit-loop compare "$HIRSEL" full \
  --benchmarks "$BENCHMARKS" --compiler "$REPO" --cargo
```

```bash
# One pass through all generated programs, without other repositories.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" generated --rounds 1

# Change the tariff used by eight route modules and the entry point.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" tariff --workload producer --cargo

# Change one generic reduction used by 16 sensor layouts.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" windows --workload generic --cargo

# Five release rounds for one of the paired workloads.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" heap-release \
  --benchmarks "$BENCHMARKS" --workload heap --mode release

# Include Cargo beside the direct rustc invocations in all three modes.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" tiny-cargo --workload tiny --cargo

# A single pass through the large Hirsel workspace.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" compiler-only \
  --compiler "$REPO" --workload compiler --rounds 1
```

To measure the same compiler workload across restarts, prefix the command with the two resident settings below. The runner passes them to each compiler process. This disables resident reuse while keeping the shared cache and the same sequence of edits.

```bash
HIRSEL_RESIDENT_MAX=0 HIRSEL_RESIDENT_IDLE_MS=100 \
  taskset -c "$CPU" ./edit-loop compare "$HIRSEL" compiler-restart \
  --compiler "$REPO" --workload compiler --rounds 1
```

The default is five interleaved rounds. Each round rotates workload and compiler order. `--mode` selects `release`, `dev` or `check`. `--workload` selects a single name from the rows below. Omitting both repository arguments runs the generated programs. The full compiler case can take several minutes per round on one CPU. One round checks the workflow and yields a single observation per cell.

With `--cargo`, every paired workload includes a project build. Each trial wraps the same Rust files in a dependency-free 2024 edition crate with its own target directory. An offline lockfile is prepared before timing. The timed commands use one job and Cargo's normal profiles with `cargo build --release`, `cargo build` or `cargo check`. The Hirsel compiler workspace has no peer implementation.

| Workload | Source and purpose |
|---|---|
| `tiny` | Compiler and linker startup on a small input-dependent program |
| `sibling-1024`, `sibling-4096` | A large, unchanged sibling with 1,024 or 4,096 reachable units next to a small edited function |
| `collapse-4096` | Deliberately collapsible control for optimizers that can eliminate the chain |
| `fanout` | Sixteen imported modules with branch-heavy functions |
| `producer` | A shared parcel tariff called directly by eight delivery routes and the entry point. The edit changes the price per unit from 17 to 18 cents |
| `generic` | A four-sample window, a generic map and a weighted reduction over 16 distinct sensor records. The edit changes one weight in the shared reducer |
| `heap`, `hashmap`, `btree`, `unionfind`, `dlist`, `radix`, `rbtree`, `rtree`, `skiplist` | All nine data structures in the pinned repository, each with a driver, a solution and ten checked output cases. Add `--benchmarks PATH` |
| `compiler` | Hirsel's production compiler and two local dependencies. Add `--compiler PATH` |

The repository paths supply Git objects. They need the public benchmarks commit `49c4c9606b81f23d52507e10edcbda78b29d22c6` and the Hirsel commit `3ee359bca18610de052950159d6cc17b50f50893` respectively. The runner reads committed inputs without editing the checkouts. It creates a three-package workspace for the compiler with its test-only dependencies removed. Setup, locking, Go standard library preparation, result checks and hashing happen outside the timer.

The `producer` program prices one parcel of size `x`, the argument count. Each route `i` from 1 to 8 prices two more of sizes `x + i` and `x * i + 3`. If `x > 4 * i`, the route adds a parcel of size `floor(x / 2) + i`. The tariff charges 125 cents per parcel plus the unit price and a five-cent surcharge for each unit over 24. Only the unit price changes. For 0, 1, 17 and 129 arguments the fixed totals in cents are 3145, 3910, 19609 and 141211 before the edit and 3205, 4015, 20476 and 147624 after it.

The `generic` program computes a weighted energy total from 136 channels. Record `FrameN` contains N unsigned 64-bit readings for each N from 1 to 16. Its four ticks start at `x + 4 * (N - 1)`, where `x` is the argument count. At tick `t`, channel `i` from 1 through N reads `(t * (2 * i + 1) + N) % 1024`. Each frame contributes the sum of its squared readings. The four weights are 5, 9, 13 and 17. The edit raises the last weight to 18 in `main/weighted`.

Choose **Generic windows · 16 sensor layouts** in the viewer. In each trial's entry file, `forecast` explicitly calls `map_window` and `weighted` for every record type. All 16 results contribute to stdout. The probe law checks fixed totals independently by advancing one channel at a time.

The 16 source instantiations keep the edit within Hirsel's 32-row limit for named rechecks. The comparison requires all 32 rows to name this trial's `main/weighted` with reason `body_changed` and cause `OwnInputChanged`. An omitted row fails the edit. The metrics give the same name for multiple instances and omit type arguments. Use the calls in `forecast` to identify the layouts. Native member counts can differ because optimizers may inline or combine calls.

## Read the comparison

Open the [local viewer](viewer.html) in a browser and choose `full/report.json`. It reads the file locally and checks each compiler's command times against the reported median and p95 in every mode. Choose a program, build mode, step group and statistic. The data structure and generated groups give each program equal weight by taking the median of its per-program statistics. **Hirsel clocks** shows a dash when any readings for a clock are missing from the selection.

### Compare two runs

Open the earlier report as run A. Choose **Compare runs**, then **Open second report** for run B. Both files stay in the browser. The other tabs continue to show A. Choose a different second file to replace B, or **Open report** to start over.

The comparison starts with Hirsel body edits, preferring release builds. Choose a workload, mode, compiler or step to narrow the rows. **Slower first** and **Faster first** sort by relative change in command median. A positive percentage means B took longer. Expand a row to inspect the source expression and digest, individual round times, p95 and available compiler clocks and phases. Phase times can overlap.

Each row matches a program, mode, tool, command step, recorded source file hashes, edit sequence, probes, options and applicable fixture revision. Older reports use the entry file when the edit path is absent. Fresh package IDs change generated manifests, locks and the rustc crate name, so the comparison ignores those values. Identifiers embedded in Go imports can also change the actual source bytes. Those commands are excluded when their hashes differ. Peer tool versions must match. The Hirsel revisions can differ.

Hirsel samples with different cache outcomes, body rechecks or native compilation counts get separate rows. For example, a new app that compiled every native member cannot share a median with one that reused every member. A fraction such as `n = 1/5` means only one of the five rounds did this work. Missing work evidence, unmatched inputs, different machines, pinned CPUs or run settings withhold the change. The viewer keeps the available observations visible. Rounds are unpaired, and differences in load, cache history and trial order can affect these descriptive comparisons.

### Inspect one run

**Hirsel body checks and native compilation** follows the selection on every tab. Compare rechecked bodies with compiled native members. One body edit can affect multiple members. The viewer separates command wall times for full compilation, partial compilation and reuse of all members within each program, mode and step. Select **Show individual rounds** to match the counts and wall time to a trial. The generated Markdown gives the same breakdown for new apps, edits and undo. The chart and original timing tables keep every round.

The members row in `metrics.cache` counts misses as compilations and hits as reuse. Reusing all members can still require a link. An executable hit restores the whole image. Check mode shows checks and check hits without native counts. Omitted body details leave aggregate counts intact. **Unknown** marks insufficient evidence, **Dropped** indicates lost metrics, and a dash marks an unavailable or inapplicable count. None of these readings measures OS cache state.

Choose **Shared tariff · 8 routes** and include the edit to see the reported work. Hirsel must recheck exactly `tariff/total`. Go must build all ten packages on the first invocation and the edit, then reuse them on the unchanged commands and undo. Body and package counts measure different units. Each trial records the entry point in `main_file` and the file patched and hashed for each sample in `edit_file`. Earlier reports edited the entry point directly.

Expand **Hirsel wall vs phases** on any tab to compare the time from launch through exit with the compiler's reported phases. The table shows each selected Hirsel program, mode and command separately, even for a sequence or group. **Pairs** counts rounds with a complete phase sum. The viewer subtracts that sum from command wall time in each round before taking the median or p95. If any round lacks a complete sum, the wall time remains and the other two columns show a dash.

This difference can include startup, coordination with a resident compiler and result delivery. Overlapping phases can make it negative. The difference alone cannot tell you how much time a command spent waiting. The viewer counts combined lowering and code generation once and excludes nested stages and optimizer passes from the phase sum.

Before comparing hosts or revisions, check the range of history sizes reported at open. Expand **History opens and reads** to match each round to its raw stage elapsed time, bytes, count and user instructions. Different amounts of retained history can change the work even for the same source. Compare matching roles and parent stages. For example, an open by a publisher and an open by a request can report similar bytes with very different costs. Reads within restore and proof loading appear separately. Stage times may overlap each other and the reported phases. Never add them to the phase sum or to command wall time.

**Previous settlements** shows earlier saves reported by the resident compiler. The workload, step and round identify the command carrying the receipt. Other requests may have run since the save began. The total covers reopening history and executing the settlement steps. It excludes the initial slot reservation and requests served between steps. Keep these observations separate from the reporting command’s timings. They cannot establish how long a client waited.

**SMT activity** shows how many selected commands have readings for every logical CPU sharing the pinned core. Expand it to compare each command's wall time with the busy percentage and raw busy / total ticks for each sibling. The range covers individual readings, including available readings from partially covered commands. **Hirsel vs Go** shows the commands in the selected release sequence. **Dev vs release** shows the two modes for the selected Hirsel step. Every timing contributes as usual, including those without sibling data.

The runner reads the Linux `thread_siblings` mask once with `head`. On cores with siblings it runs one `grep` over `/proc/stat` immediately before each compiler command and one after it. These processes add time between commands and can give background work more time to finish. Both reads sit outside the command timer, so the activity window is slightly wider. Small tick counts give coarse estimates. A busy sibling suggests possible contention but cannot establish a slowdown.

In `hirsel-compile-comparison/v2`, `trials[].samples[].smt[]` records the sibling `cpu` and `ticks.busy` / `ticks.total` deltas. Busy sums user, nice, system, IRQ and soft IRQ. Total adds idle, I/O wait and steal. Guest time is already counted in user and nice. A reading with `missing` explains unavailable topology, no sibling, invalid or unavailable counters, or a window with no elapsed tick. Only a positive total can indicate 0% busy. The viewer also opens v1 comparisons and hides the SMT section for them.

Choose **Hirsel compiler workspace** to see both edits in each round below the chart. The first follows two unchanged builds. The next changes the same function again. **Replay failed** counts rechecked bodies with reason `replay_failed`. **Checkpoint reads** shows the compiler's `checkpoint_read` stage count. A dash means the count was unavailable. A missing stage tells you nothing about resident reuse. Older reports may have this evidence only in the original metrics files.

The next edit still requires exactly one rechecked body. If reopening a checkpoint causes additional rechecks, the run stops before writing a comparison. Inspect `resume_edit.metrics.json` and `edit.metrics.json` in the failed trial's directory with `hirsel prof builds`. The stage counts are in each file's `stages` array.

**Dev vs release** compares Hirsel's default and release builds on a new app or a body edit. Choose **Build phases** for the whole compiler or **Backend passes** for individual optimizations and emission. Both columns use the same scale. The viewer takes the median across rounds for each program, then the median across programs. It combines separate lowering and code generation clocks within each command. A missing reading in any selected round gives a dash. Pass times can overlap, so their sum cannot predict the savings from disabling passes.

The runner carries `--metrics` pass rows into `trials[].samples[].metrics.passes`. The viewer pairs dev and release by program, step and round. It counts a match when every reported optimizer pass has the same body visits, changed bodies and instruction counts before and after the pass. Equal counts do not prove identical code. Pairs without optimizer counts are excluded. Reports with only phase readings still support the phase view.

**Hirsel vs Go** compares release builds for all paired programs by default. When both groups are present, choose **Data structures** or **Generated programs** to limit the rows, ratio and win count to that group.

Choose one command or a sequence. **New app + first repeat** includes the first unchanged build. **Repeat 1 + Repeat 2** combines just the two unchanged builds before the edit (`noop` and `settled`). **Edit + changed repeat** includes the first build after the edit and its unchanged repeat. **All six commands** spans the new app through undo. For each program and compiler, the viewer sums command wall times within each trial, then takes the median across rounds. Setup, program checks and gaps between commands are excluded.

Each row shows the percentage difference from Go. The overall ratio is the geometric mean of the per-program Hirsel times divided by their Go times. A ratio below 1 means Hirsel took less time on that measure. The win count gives each program one vote and excludes ties.

Open `full/README.md` for milliseconds by workload and `full/report.json` for the raw nanoseconds, command arguments, identities, input hashes, expected answers, stdout and counters. Use identical machines, CPU affinity, workload selections and flags when comparing kits. The median uses the middle sample or the midpoint of the two middle samples. The nearest-rank p95 is the maximum below 20 samples.

- **New app** gives each trial a distinct application identity. Trials share toolchains and caches. Generated and data-structure builds require zero initial Hirsel native hits. The full compiler can reuse shared members and relink. Its results include the actual counts.
- **First check** requires evidence of new bodies or an unavailable saved revision. When a different compiler saved the previous state, Hirsel reports `compiler_changed` in place of `no_saved_revision`. Both require actual rechecking. The raw metrics retain that distinction so you can identify the first run after changing toolchains.
- **Unchanged 1 and 2** keep the exact argument vector and output paths. The first call may wait for cache publication. Either can encounter work from the previous request, so keep both. Direct `rustc -O` and GCC compile again even when the file has not changed.
- **One body** changes an expression with an observable result. A normal Hirsel edit must recheck the named body alone. The generic weight edit rechecks several instances of one function. For the compiler workspace the first edit after exact hits can restore less state. It has its own measurement before the steady edit. **Changed repeat** checks the new result again. **Undo** must recover the original source and, in executable modes, the original binary digest.
- **Release** runs Hirsel with `--release`, Go with `go build -v`, rustc with `-O` both directly and with a per-trial incremental directory, and GCC with `-O3` on the data structures. **Dev** pairs Hirsel's default build with incremental rustc and `-Cdebuginfo=2`. **Check** pairs `hirsel check` with incremental `rustc --emit=metadata`. These check modes have different semantics.
- **Cargo** times the whole project command, including its decision to reuse an unchanged crate. Each `cargo_fresh` value in the sample records Cargo's JSON artifact flag. The runner requires reuse on both unchanged builds and the changed repeat, and new work on the first build, edit and undo. The Cargo row appears in **All compilers** when selected. Both rustc rows always invoke rustc directly.
- **Validation** checks the program at every executable step. Generated programs use four argument counts. Data structures compare the ten unique rows with pinned answers after removing only the variable execution time. The compiler checks a one-function source and verifies its edited response. Go's verbose package list distinguishes new builds, hits and edits. Invalid runs exit with an error. Use only a complete `report.json` with `status` equal to `ok`.

The **Hirsel compiler clocks** table compares new apps and edits. Command wall measures launch through exit. Process wall and process CPU come from the compiler. Each cell gives the median milliseconds and the number of observations for that clock. A dash means the clock was absent. Rows without either process clock are omitted. The command measurements above still include every round.

A background cache writer can outlive the command that started it. A writer already running on another core can consume CPU there even though the runner and each foreground compiler are pinned to one CPU. When comparing two runs, check for changes in the gap between process wall and process CPU and read both unchanged invocations. The cost of the same cache write can move between them.

In `report.json`, `trials[].samples[].elapsed_ns` holds command wall time. The sample's `metrics.accounting` retains `process_wall_ns` and `process_cpu_ns` when reported. The corresponding `summary[]` fields give each clock's count, median and p95. Hits can omit process clocks. Look for settlement and publication details in `metrics.cache[].reason`, and for the compiler's save behavior and outcome in `metrics.execution.actual_save` and `metrics.execution.classification`.

For a `metrics.cache[]` row named `settlement`, `elapsed_ns` is the earlier save’s total. Each stage can report `_ns`, `_count` and `_bytes`. Repeated sections are combined by name. When the measured intervals form a valid breakdown, the named durations and `other_ns` partition that total. Incomplete or overlapping intervals can leave only counts, bytes and a total. A dash means no reading. Older receipts can supply just a reason.

`history_open_count` counts newly opened files. An existing handle can report zero opens alongside nonzero bytes. The publisher handoff includes a readiness handshake when needed. The generation transfer count measures pieces in the transfer attempt. Several stages can handle the same bytes, so their sizes cannot be summed to infer retained history.

Each Hirsel sample retains the reported `metrics.stages[]` rows in order. The viewer highlights `history_open` and its role variants and `history_read`. Use `within` to identify their parents. Rows carry `elapsed_ns`, `self_ns`, `cpu_ns`, `instructions_u`, `bytes`, `bytes_read`, `bytes_written` and `count` when available. An explicit zero count can accompany a nonzero duration. Missing values stay absent. Earlier reports may retain only stage names and counts on compiler edits. Use the original metrics files for missing evidence.

The runner keeps a separate log for each command under the trial directory. Cargo logs contain the JSON event stream from stdout. Other compilers' logs contain stderr. The runner also moves each original Hirsel `--metrics` file there after timing so the destination stays constant across invocations. Inspect a sequence with the built-in profiler. Set `READER` to a compatible version such as `ca19bb4c4e00` if the measured kit predates support for reading saved metrics.

```bash
trial=full/heap-release-hirsel-1
"${READER:-$HIRSEL}" prof builds "$trial"/{first,noop,settled,edit,repeat,undo}.metrics.json
trial=full/compiler-release-hirsel-1
"${READER:-$HIRSEL}" prof builds "$trial"/{first,noop,settled,resume_edit,edit,repeat,undo}.metrics.json
```

The profiler reports phase and cache evidence. End-to-end wall time in the comparison includes launching, waiting for a resident and writing the result. Phase sums can omit some of that work.

## Edit to running result

Measure a release build and the resulting program through exit on Linux. Each command must exit successfully and produce its exact expected stdout, including newlines. The [cases](targets.hirsel) exercise hjq rounding, Codebase history formatting against a local empty project, and the headless Ramshoot simulation with 254 bots. The simulation checks the full state, packet and combined digests along with the edited statistics.

### Run the archived projects

The following archives work together on Linux with shared kit `91d7929c4e9e58a0734936294d3ee3c21c240b7d`. Set `CHECKOUTS` to the directory containing the repositories, `BOX` to the selected host and `RUN` to an existing absolute scratch directory there. Stage these exact commits as uncompressed Git archives from Bash.

```bash
set -euo pipefail
stage_edit_archive() {
    local repo=$1 sha=$2
    git -C "${CHECKOUTS:?}/$repo" archive --format=tar "$sha" |
        ssh "${BOX:?}" "tee '${RUN:?}/$repo.tar' >/dev/null"
}
stage_edit_archive hirsel-hjq 4721934e5330c7930c1312a96c1076d43b8534d1
stage_edit_archive ramshoot 8cee99c351552339f559a0d692965769c6cf61b6
```

On that Linux host, start at the Hirsel repository root with the same `RUN` and an allowed CPU list in `CPUS`. The shared kit needs its sibling `revision` file. Use the existing package store and shared cache. The runner uses Git, GNU tar, grep and coreutils under `/usr/bin`.

```bash
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
"$HIRSEL" build tools/perf/edit-loop --release --locked --grant Exec=host -o "$RUN/edit-loop"
cd "$RUN"
taskset -c "$CPUS" ./edit-loop --json "$HIRSEL" hjq ramshoot > edit-loop.json
```

For hjq alone, stage just its archive and pass only `hjq`. Omitting targets requests all three, including `hirsel-codebase`. The runner reads each commit with `git get-tar-commit-id`, extracts each archive under a fresh directory, builds with `--locked`, and removes that directory on return. Keep the receipt and discard the staged files after measurement.

The Ramshoot archive pins all three digests in `determinism/determinism_laws.hirsel`. Its `determinism/README.md` traces the changes in packet framing and crate contacts and records the totals for all 120 ticks. The earlier scenario at `0ff216f19db4a19a887e34c2322737b662481799` has a stale lock on this kit.

Codebase is blocked on this kit. Its archive at `d71f59af76cf9b3dd43517fcc2ab8295853aa902` fails `--locked` before measurement. Commit `50120f9d58ef9fcc74baa97a0a8eda22ad7aba60` has the same lock. Both pin `hirsel.ai/s3@2` at 2.0.7, while the kit's Store requires 2.1.1 and `hirsel.ai/xml@2`. Keep the archived locks intact and select the supported targets explicitly.

### Read the receipt

Before the warm build, the runner appends a fixed-width comment derived from the fresh scratch directory name to the measured file. This gives each run distinct source bytes while keeping the shared cache enabled. The comment stays unchanged for the warm build and all five pairs. To reproduce a sample's file digest, append the row's exact `source_suffix` to the archived file, then apply the replacements through that sample in order.

Codebase initializes its data directory once, outside measurement. Each pair starts by rebuilding and executing the current source unchanged. The first control checks the original answer. Subsequent controls check the preceding edit. Each edit changes just the selected expression at the same site. The runner reverses the last replacement, removes the exact comment and checks the archived source and lock bytes before returning.

The `hirsel-perf-live/v1` rows compare the median edited wall time in ms with the median no-op wall time. Each row carries the commit and lock digest, the exact source fragments and oracles in execution order, the warm sample, and separate `noop` and `edit` distributions and samples. File and stdout digests are SHA-256. A changed kit, failed command or wrong answer aborts the batch.

- One `hirsel build --release --locked --json --report-phases` per turn supplies both the executable and the instrumentation. These diagnostic wall times include reporting overhead. No separate check, link, daemon or second diagnostic build runs.
- Monotonic `total_ns` adds build and start through stdout drain and process exit. Patch writes, JSON decoding and verification are outside timing. The median and nearest-rank p95 use paired totals. With five samples the p95 is the largest observation.
- `check_ns`, `lower_ns`, `emit_ns` and `link_ns` use the reported phases, with `codegen` mapped to emit. `unattributed_ns` is computed for every sample as `build_ns - sum(ns for every phase reported by the compiler)`. It therefore includes report overhead and any phase the JSON did not name, while `total_ns = build_ns + start_ns` still reconciles exactly. The per-sample value is computed before either median or p95 is taken. An absent named phase stays absent and is never fabricated as zero. Never derive unattributed time by subtracting independent phase medians.
- Body checks use `result.reused` and `rechecked`. Native units use `native.reused` and `compiled`. `lowering_hits` counts reused lowerings and `counters.relinked` counts rewritten link members. The CLI reports a whole executable hit separately and supplies no count of retained link members. A cached executable can skip all four phases.
- The `edit-loop/v2` workload requires each edit to recheck a changed body. See `report.invalidation.reasons.body_changed`. A complete executable hit, missing saved revision, signature change or instance change aborts the pair and the run. Reuse of native units remains valid, including when all units are reused. Unchanged controls can still hit complete images. The receipt is diagnostic and leaves `qualified` false.
