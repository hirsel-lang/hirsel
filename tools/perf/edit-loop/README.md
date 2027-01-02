# Compilation benchmarks

Start with `edit-loop ladder`. It times the loop a developer waits for, `build`, `test` and `run`, on programs from 1 to 256 services and on the real CompilerBench entry, in Hirsel, Go and Rust. Every claim about how fast Hirsel is to work with should come from a whole ladder. The other commands answer narrower questions:

- [`edit-loop compare`](#compare-single-commands) times one compiler command on one CPU and explains what it spent.
- [`edit-loop diagnostics`](#measure-diagnostics-and-recovery) times invalid edits and repairs.
- [`edit-loop --json`](#edit-to-running-result) times a build and a run of archived Hirsel projects.

## Climb the ladder

Use a quiet Linux x86-64 host with Git, Python 3, Go and Cargo on `PATH`, network access for the untimed package fetches, and an installed Hirsel kit with its `revision` file. Build the runner from the Hirsel checkout.

```bash
set -euo pipefail
REPO="$PWD"
export HIRSEL="$(readlink -f "${HIRSEL:-$HOME/.cache/hirsel/live/hirsel}")"
mkdir -p "$HOME/.cache/hirsel-scratch"
RUN="$(mktemp -d "$HOME/.cache/hirsel-scratch/ladder.XXXXXXXX")"
HIRSEL_MAX_JOBS=8 "$HIRSEL" build tools/perf/edit-loop --frozen \
  --package-store core/vendor --grant Exec=host -o "$RUN/edit-loop"
cd "$RUN"
```

While working on the compiler, take the quick form. It climbs three rungs once, with Hirsel alone.

```bash
./edit-loop ladder "$HIRSEL" quick --quick
```

Before saying anything about Hirsel's speed, take the whole ladder.

```bash
./edit-loop ladder "$HIRSEL" full --entry /path/to/compilerbench-leaderboards
```

The runner prints the headline and writes `full/README.md` and `full/report.json`. The headline names the worst ratio to each peer over every size and step, never an average. If a tool, size or step is missing, it opens with **Incomplete** and says which. A wrong answer, a failed test or a failed command voids the run: no ratio is printed, the exit status is 1, and `full/work` keeps the projects and logs.

`--rungs 1,16`, `--tools hirsel,go`, `--rounds N` and `--entry-revision REV` narrow or repeat a run. Each of the five default rounds runs every step but `cold`, which runs once.

### What it runs

Each rung is one program with 1, 4, 16, 64 or 256 services. A service is a module of its own with records, a sum type, generic helpers, maps, strings and a JSON or CSV document, which computes a report and folds it into one answer. Names, fields, rules and bodies come from the service's number, so no two services share a body. All services use the module `kit`. The Hirsel programs use the published `hirsel.ai/csv`, the Rust ones `csv`, `serde` and `serde_json`, and the Go ones Go's own library. The three versions of a rung answer the same questions and have the same unit tests, two for each service and one for `kit`. The expected answers come from a separate evaluator in `ladder_answers.hirsel`.

`compilerbench-entry` is the entry of each language in [compilerbench-leaderboards](https://github.com/hirsel-lang/compilerbench-leaderboards), read from Git objects at `--entry-revision` and never from the working tree. It runs the commands in each `fighter.json`. The questions, answers and edits come from that revision's own oracle. The report records the revision and the tree of each directory.

| Step | Before the three commands |
|---|---|
| `cold` | A clean copy of the project. The toolchain's cache has built and tested only hello world. Packages are fetched already |
| `leaf` | One number changed in one service and in its test |
| `shared` | One number changed in `kit`, which every service uses, and in its test |
| `test` | One number changed in one test |
| `still` | Nothing |

The entry defines one edit, in one job, so it has no `shared` or `test` step. Each tool has its own project and its own cache directory. Commands run as a developer types them, with the tool's default number of jobs. Edits come 1.1 seconds after the previous command, and each uses a number not seen before. Within a round the tools take turns in going first.

### What it reports

Times are given for the whole loop and for each command, with ratios to Go and Rust at every size. Under **Cost against size**, a line through the generated rungs splits each time into its value at the smallest rung and a slope for each 1,000 more functions. The functions are the bodies Hirsel checks, and the same sizes serve all three tools. They include library bodies: hello world checks 2, and the smallest rung already checks about 6,900, nearly all from `std` and `csv`. **Reached by main** is the count that the program uses.

**Hirsel work** comes from a second, untimed pass with `--metrics`: bodies reused and rechecked, proofs decoded, bodies lowered, bytes written to the executable and the growth of the cache directory. These counts do not depend on the load of the machine. Compare them first when a busy host makes times doubtful.

## Compare single commands

Use `edit-loop compare` to measure the time between launching a compiler and getting its result. It covers new applications, two unchanged invocations, a one-body edit, the next unchanged invocation and undo. Its programs are small, so it says what one command costs and why, and nothing about larger projects. The optional compiler workload also separates the first edit after the unchanged builds from a subsequent edit.

If the runner fails or stops, [inspect the validated steps and failed command](FAILED.md) in the output directory.

### Run a comparison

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
HIRSEL_MAX_JOBS=8 "$HIRSEL" build tools/perf/edit-loop --frozen \
  --package-store core/vendor --grant Exec=host -o "$RUN/edit-loop"
cd "$RUN"
```

Run the full comparison with Cargo on `PATH`, or pick a smaller example below. Omit `--cargo` to skip Cargo project builds. Choose a new relative output directory each time. The runner prints the path to its Markdown report.

```bash
taskset -c "${CPU:?choose one allowed CPU}" ./edit-loop compare "$HIRSEL" full \
  --benchmarks "$BENCHMARKS" --compiler "$REPO" --cargo
```

```bash
# One pass through the three generated peer workloads.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" generated --rounds 1

# Change the tariff used by eight route modules and the entry point.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" tariff --workload producer --cargo

# Change one generic reduction used by 16 sensor layouts.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" windows --workload generic --cargo

# Compare two ways to split 256 arithmetic steps in Hirsel.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" split-report --workload split --mode build

# Measure extra work in one helper with alternating program order.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" slope-report --workload slope --mode build --rounds 6

# Compare three edits independently on each of the nine data structures.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" edits \
  --benchmarks "$BENCHMARKS" --workload editkind --rounds 1

# Five build rounds for one of the paired workloads.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" heap-build \
  --benchmarks "$BENCHMARKS" --workload heap --mode build

# Include Cargo beside the direct rustc invocations in all three modes.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" tiny-cargo --workload tiny --cargo

# Add Silk and Cargo for one pass through all generated builds.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" generated-silk \
  --mode build --rounds 1 --silk --cargo

# A single pass through the large Hirsel workspace.
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" compiler-only \
  --compiler "$REPO" --workload compiler --rounds 1
```

With `--compiler`, **First** (`first`) starts each mode and round with a new compiler package ID (`local/<trial ID>`) over the same pinned compiler sources. Shared caches remain available. **First edit** (`resume_edit`) follows two unchanged commands. **Next edit** (`edit`) changes the same function again. Both edits keep the trial's package ID. The step names alone establish neither a cache miss nor a process restart.

To disable resident reuse while keeping the shared cache and the same sequence of edits, prefix the command with the two settings below. The runner passes them to each compiler process.

```bash
HIRSEL_RESIDENT_MAX=0 HIRSEL_RESIDENT_IDLE_MS=100 \
  taskset -c "$CPU" ./edit-loop compare "$HIRSEL" compiler-restart \
  --compiler "$REPO" --workload compiler --rounds 1
```

The default is five interleaved rounds. Each round rotates workload and compiler order. `--mode` selects `build` or `check`. `--workload` selects a single name from the rows below. With no workload or repository arguments the runner selects the three generated peer workloads. The full compiler case can take several minutes per round on one CPU. One round checks the workflow and yields a single observation per cell.

**Generated peer programs use fresh inputs.** Each workload, mode and round gets its own trial ID, module names, helper names and eight-digit literal. All compilers in that trial share the ID, literal, argument lists and expected answers. The six commands keep the same names. The edit increments the literal by one, and undo restores the original file. This keeps repeated runs from submitting identical source modules and identical edits to a shared compiler cache. Public data structures and the compiler keep their pinned inputs.

Each generated peer trial records `arm.id`, `generated.rate`, the template hashes in `generated.templates_sha256` and the actual file hashes in `inputs_sha256`. The generator replaces each `$` in template paths and source with the trial ID. It derives the initial literal from the first twelve hex digits of the ID as `10000000 + 2 * (value % 45000000)`. A collision within a run gets a new identity. The two values stay eight digits long, and no pair of edits in the run shares a value.

With `--cargo`, every paired workload includes a project build. Each trial wraps the same Rust files in a dependency-free 2024 edition crate with its own target directory. An offline lockfile is prepared before timing. The timed commands use one job and Cargo's normal profiles with `cargo build --release`, `cargo build` or `cargo check`. The Hirsel compiler workspace has no peer implementation.

With `--silk`, put [Silk](https://github.com/silk-lang/silk) on `PATH` and keep the same `SILK_HOME` across rounds and runs. The generated programs use a dependency-free `silk.toml` and one `.silk` file per module under `src/`. The runner invokes `silk build --release --offline --jobs 1`. You can combine `--silk` with `--cargo` or use either flag alone. A mixed run adds Silk only for generated executables. A check-only, data-structure-only or compiler-only selection rejects `--silk`.

| Workload | Source and purpose |
|---|---|
| `tiny` | Compiler and linker startup on a small input-dependent program |
| `producer` | A shared parcel tariff called directly by eight delivery routes and the entry point. The edit raises the price by one cent per unit |
| `generic` | A four-sample window, a generic map and a weighted reduction over 16 distinct sensor records. The edit changes one weight in the shared reducer |
| `heap`, `hashmap`, `btree`, `unionfind`, `dlist`, `radix`, `rbtree`, `rtree`, `skiplist` | All nine data structures in the pinned repository, each with a driver, a solution and ten checked output cases. Add `--benchmarks PATH` |
| `split` | Hirsel only. Run the same 256 steps in eight and sixteen helpers. Requires explicit selection |
| `slope` | Hirsel only. Run 32 and 512 steps in one helper. Requires explicit selection |
| `editkind` | Hirsel only. Compare a comment, a local checksum seed and the usual shared constant on all nine drivers. Requires `--benchmarks PATH` and explicit selection |
| `compiler` | Hirsel's production compiler and two local dependencies. Add `--compiler PATH` |

The repository paths supply Git objects. They need the public benchmarks commit `49c4c9606b81f23d52507e10edcbda78b29d22c6` and the Hirsel commit `3ee359bca18610de052950159d6cc17b50f50893` respectively. The runner reads committed inputs without editing the checkouts. It creates a three-package workspace for the compiler with its test-only dependencies removed. Setup, locking, Go standard library preparation, result checks and hashing happen outside the timer.

The `producer` program prices one parcel of size `x`, the argument count. Each route `i` from 1 to 8 prices two more of sizes `x + i` and `x * i + 3`. If `x > 4 * i`, the route adds a parcel of size `floor(x / 2) + i`. The tariff charges 125 cents per parcel plus the unit price and a five-cent surcharge for each unit over 24. Only the unit price changes.

The `generic` program computes a weighted energy total from 136 channels. Record `FrameN` contains N unsigned 64-bit readings for each N from 1 to 16. Its four ticks start at `x + 4 * (N - 1)`, where `x` is the argument count. At tick `t`, channel `i` from 1 through N reads `(t * (2 * i + 1) + N) % 1024`. Each frame contributes the sum of its squared readings. The four weights are 5, 9, 13 and the trial literal. The edit raises the last weight by one.

For 0, 1, 17 and 129 arguments, the generator pins reference answers at literal values 17 and 18. Both the tariff and the weighted sum vary linearly with that value. Given a reference pair `a, b`, the answer at `r` is `a + (r - 17) * (b - a)`. `tiny` applies XOR with `r` to the argument count. The trial's `probes` contain the exact expected stdout before and after the edit.

Choose **Generic windows · 16 sensor layouts** in the viewer. In each trial's entry file, `forecast` explicitly calls `map_window` and `weighted` for every record type. These names and the record types carry the trial ID as a suffix. All 16 results contribute to stdout. The probe law checks totals independently by advancing one channel at a time.

The 16 source instantiations keep the edit within Hirsel's 32-row limit for named rechecks. The comparison requires all 32 rows to name this trial's `main/weighted$` with reason `body_changed` and cause `OwnInputChanged`. An omitted row fails the edit. The metrics give the same name for multiple instances and omit type arguments. Use the calls in `forecast` to identify the layouts. Native member counts can differ because optimizers may inline or combine calls.

### Measure diagnostics and recovery

After building the runner above, choose a new output directory. The default is five rounds. Save stderr alongside the results so a compiler crash leaves its message.

```bash
taskset -c "$CPU" ./edit-loop diagnostics "$HIRSEL" refusals --rounds 5 2>refusals.err
```

Each round locks a two-member workspace. The invoice imports a discount from the rates package. Starting from a valid invoice, the runner introduces an unknown price, repeats the check without writing, shifts the name, then adds a type error in the shipping function. It fixes the name first, then repairs the type with a new shipping value. After checking that answer twice, it brings back the original unknown name and finally restores the initial invoice.

Each clock covers the direct process from launch to exit, including capture of JSON stdout. The runner uses `check invoice --locked --offline --json` with `HIRSEL_MAX_JOBS=1` and `HIRSEL_RESIDENT_MAX=0`. It keeps the shared cache. Source writes, locking and result validation sit outside the clock. Tracing and resident reuse can change how a refusal is produced.

A refusal requires exit 1 and the exact ordered errors, including the rule, message, type roles, module, line text, coordinates and byte range. Valid steps require exit 0 and no diagnostics. Repeated source must recover the same root. A mismatch, crash or response over 64 KiB stops the run, keeps [failure evidence](FAILED.md) and withholds the report.

Read `refusals/report.json` directly. Its `hirsel-check-diagnostics/v1` format keeps each step’s median and p95 in `elapsed_ns`, the expected edits in `run.steps` and individual commands in `trials`. Each `round-N/STEP.log` holds the corresponding stdout, capped at 64 KiB. These timings stay separate from the successful check comparisons.

### Split diagnostic

Use `--workload split` to run `split-8` and `split-16` together. The programs use fresh package and helper names. Both start with the argument count XOR 17. The edit changes 17 to 18 in the first helper. Each step computes `((y * 131) ^ salt) % 1000000007` with consecutive salts from 10000 through 10255. Eight helpers each run 32 steps and sixteen each run 16. The runner checks identical answers on 0, 1, 17, 129 and 257 arguments, including after undo. Check mode emits no executable.

The two trials keep `generated.rate` at 17 and record separate template hashes. They stay outside the peer comparisons and reject `--cargo` and `--silk`. In the viewer, choose **256 steps · Both splits** and open **Hirsel stage costs → Inspect individual commands → Back-end work** on a body edit. Compare each command’s IR before and after inlining alongside its back-end CPU. The January 1 budget uses the count before inlining. Shorter helpers may expose more work during inlining even when the incoming count falls.

### Cost per added IR operation

Use `--workload slope` for a pair of single-helper programs. Each uses the split diagnostic’s arithmetic, salts starting at 10000 and XOR edit from 17 to 18. The two sizes have different answers. For each size, the runner checks five argument counts against that size’s reference outputs before and after the edit and again after undo. Fresh identities and alternating order keep the trials separate. Both arithmetic diagnostics stay outside the three default workloads.

Choose **One helper · Both sizes** in build mode. The viewer pairs first builds and edits separately within each round. It checks the source templates, answers, compiler, flags, route and outer phases. Both commands must emit the same number of members. Each edit must recheck the changed helper alone and emit one member. The member cache misses, inline and encode body counts and direct encoding count must agree.

Each rate is `(reading at 512 steps − reading at 32 steps) / 4800`. The difference in measured IR operations before inlining must be exactly 4,800. User instructions and CPU ns each cover the outer back-end stages once. The viewer keeps signed differences and marks missing readings independently with a dash. The median and p95 controls leave these per-round rates unchanged. Inspect individual commands for actual clocks, including any front-end work that varied across first builds.

The January 1 service budget uses measured incoming operations `I` and emissions `M`. It gives `max((1845 I + 4200 M) / 5, 1200 I / 20)` CPU ns. At equal emissions the difference works out to 369 CPU ns per added operation. This reference depends on the observed volume and covers only back-end service.

### Compare changes to the same drivers

Use `--workload editkind` to measure how much work a small source change triggers. It uses the same pinned Hirsel drivers and implementations as the data structure comparison. This diagnostic needs executable output and rejects `--mode check`, `--cargo` and `--silk`. The edits have only been verified for Hirsel.

Each round runs 27 trials. Each driver gets three separate package IDs and directories. Reusing an executable after undo can leave the previous edit in saved body history, so every trial starts from the original files in a new package. Shared caches stay available. Compare **Repeat 2** with **Edit** inside each trial. The six commands build the original, repeat it twice, edit, repeat the edited build and undo. Timing covers each command through exit. An earlier save can still be settling.

| Change | Edit in `driver.hirsel` | Expected work and output |
|---|---|---|
| Comment (`-trivia`) | Lowercase one letter in the opening comment | All checked bodies and native members reused. Zero rechecks, zero emissions and identical answers |
| Local seed (`-local`) | Start one case’s checksum at 1 instead of 0 | Only that case function rechecked. Only its checksum changes, by one in the low word for R-tree |
| Shared constant (`-shared`) | Change the usual `mix64` constant from `0x9E3779B97F4A7C15` to `0x9E3779B97F4A5003` | Only `mix64` rechecked. Its callers can cause several member emissions. Cases use the ordinary edited reference answers |

Every edit must miss the executable cache, link a changed image and report a `direct_encode` count equal to native member misses. The two semantic edits must emit code and identify the edited body with `body_changed` and `OwnInputChanged`. The runner checks source and executable digests on repeats and undo. It runs `all 128 1 0` after every command, checking all ten case records against a pinned digest after sorting and removing only the measured `ns` field. The local references use the original C results with the chosen checksum incremented. One round checks 1,620 records.

Open `viewer.html` locally or over HTTPS so the browser can verify output digests with Web Crypto. Load `edits/report.json` and choose **All structures · By edit**. Each row gives the median of the nine per-structure medians or p95 values for that change. Choose one structure’s **By edit** entry to compare its three trials, or choose a single change to inspect its commands. The clocks view pools the selected workloads. Use **Hirsel stage costs → Edit → Inspect individual commands** for individual measurements.

## Measure ordinary commands alongside diagnostics

Use `--with-plain` to measure what a developer runs and see how much the benchmark flags change the timing. It works with the normal workload, mode and peer selections. Use `--against` separately.

```bash
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" companions \
  --with-plain --workload tiny --cargo --rounds 4
```

For each tool, workload and mode, one complete sequence through undo runs immediately after the other. The starting side alternates each round. Choose an even number of rounds for equal counts in each order. This doubles the number of sequences. Both sides use the same toolchain, shared caches, source template, edit and expected answers. Each starts in its own build directory. The shared `arm.id` identifies the fixture. The recorded package or crate has `arm.package_id` equal to `a_` plus that ID, the ordinary one `b_` plus the ID. Go imports follow the module name. GCC has no package name.

Recorded commands keep the normal flags and all diagnostic checks. Ordinary commands omit Hirsel’s `--metrics metrics.json`, Go’s `-v` and Cargo’s `--message-format=json`. Other tool options stay the same apart from crate names. Both sides verify input restoration, locks where applicable, exit status, and executable digests and answers in build modes. An ordinary check gives no body count. Removing a diagnostic option can change work or waits, including whether Hirsel looks up a saved check answer. Keep both timings as measured.

Open `companions/report.json` in the [viewer](viewer.html). **Ordinary vs recorded** shows every step for the selected compiler. The two time columns use the chosen statistic. **Paired Δ** always shows the median of recorded minus ordinary within each round. Positive means recorded took longer. **Inspect both commands by round** shows both argument lists, source digests, peak RSS and scheduler readings. **Hirsel vs peers** opens on ordinary commands and can switch to recorded ones. The diagnostic tables, other step groups and cross-run comparisons use the recorded trials.

In the same report, `trials[i]` and `plain.trials[i]` are the recorded and ordinary trials. `plain.first[i]` names the one run first, `recorded` or `plain`. Each summary cell keeps `wall_ns` for recorded commands and adds `plain_wall_ns`. The ordinary samples carry their own elapsed time and observations. Only recorded samples can have `metrics`, `go_packages` or `cargo_fresh`. The ordinary evidence directory has the prefix `plain-`. A missing companion invalidates the comparison.

## Interleave two installed Hirsel compilers

Use `--against` to compare two installed compilers on the same inputs. Set `OTHER` to the absolute path of the second `hirsel` executable. Pass `"$HIRSEL"` on both sides for an A/A control. For example, after building the runner above, run a small control and a whole-compiler experiment.

```bash
taskset -c "$CPU" ./edit-loop compare "$HIRSEL" control \
  --against "$HIRSEL" --workload slope --mode build --rounds 4

taskset -c "$CPU" ./edit-loop compare "$HIRSEL" paired \
  --against "${OTHER:?set the second installed hirsel path}" \
  --compiler "$REPO" --workload compiler --mode build --rounds 2
```

A is the first path and B is the path after `--against`. The runner resolves both paths once, records each version, revision and executable SHA-256, then checks them again after measurement. It invokes only Hirsel. All workload selectors remain available, including `--benchmarks "$BENCHMARKS" --workload editkind`. Omit `--cargo` and `--silk`.

For each workload, mode and round, the first side runs every command through undo, then the other side runs the same sequence. Order alternates each round within a workload and mode. An even number of rounds gives equal A-first and B-first counts. Both sides use their normal shared caches with separate working directories and package names. For a common `arm.id` the two `arm.package_id` values have prefixes `a_` and `b_`. Package manifests and locks are recorded separately. Source files, edits, flags and output probes must agree. Each command must still pass its ordinary checks, including undo and executable output where applicable.

The output directory contains a paired `README.md` and a standard comparison report under each of `A/` and `B/`. Keep both `report.json` files. Each records its side, a common `pairing.run_id`, the other executable’s identity and the starting side of each trial pair in `pairing.first`, aligned with `trials`. Raw logs and compiler metrics sit under each side’s trial directories. For a run named `paired`, the runner collects evidence in `paired.incomplete/` and renames it to `paired/` only when both reports and the summary are ready. If the run stops, inspect [progress and failure records](FAILED.md) in `paired.incomplete/`.

Open `A/report.json` in the [viewer](viewer.html), choose **Compare runs**, then open `B/report.json`. The viewer checks the shared run ID, side identities, order, source digests and probes. A and B keep their labels even if you open B first. The same short run ID appears before and after the match. Open **Matched run** for the complete ID and compiler identities.

Expand a row and choose a round. **Work this round** compares absolute counts. Each side can recheck one body and compile one member even when body and member totals change. Compare proofs decoded and proof bytes alongside flow visits. A dash means that side supplied no usable reading. **Matching counts** requires the same compiler route, outcome, path and schedule labels, plus equal rechecks, compiled members, check attempts, proofs decoded and proof bytes. The viewer counts how often B took longer within those rounds. Other work, including optimizer visits, can differ. The paired medians include every round.

Each step reports the number of pairs, order counts and B’s faster, tied and slower observations. The change in milliseconds is the median of `B − A` within each round. The percent change is the median of `100 × (B − A) / A` over those same pairs. Positive changes mean B took longer. The range covers the smallest through largest paired percentage. Every pair counts, even when work or compiler routes differ. Check the reported body, member and cache differences before attributing a change to execution speed. A/A controls help show how much results vary with scheduling and cache history.

## Read the comparison

Open the [local viewer](viewer.html) in a browser and choose `full/report.json`. It reads the file locally and checks each compiler's command times against the reported median and p95 in every mode. Choose a program, build mode, step group and statistic. The data structure and generated groups give each program equal weight by taking the median of its per-program statistics. **Hirsel clocks** shows a dash when any readings for a clock are missing from the selection.

### Compare two independent runs

Open the earlier report as run A. Choose **Compare runs**, then **Open second report** for run B. Both files stay in the browser. The other tabs continue to show A. Choose a different second file to replace B, or **Open report** to start over.

The comparison starts with Hirsel body edits, preferring builds. Choose a workload, mode, compiler or step to narrow the rows. **Slower first** and **Faster first** sort by relative change in command median. A positive percentage means B took longer. Expand a row to inspect the source expression and digest, individual round times, p95 and available compiler clocks and phases. Phase times can overlap.

A median can hide one slow round. Choose **Widest spread** to bring the largest within-run time ratios to the top, with excluded groups kept separate. The viewer uses the larger of the two runs’ spreads for the same work group. Each column gives its own minimum and maximum wall time and the range of available peak RSS readings. The fraction counts recorded peaks. Open a peer row, then a round under A or B, to see the individual command. Round numbers are local to each report. Even for matching generated programs, round 3 can use different inputs in A and B.

Each row matches a program, mode, tool, command step, options and applicable fixture revision. Peer tool versions must match. The Hirsel revisions can differ.

For fresh generated inputs the viewer checks the actual edit, paths, source hash sequence and outputs in each trial. It compares template hashes across runs and converts answers back to the reference values 17 and 18. This keeps runs comparable when names, Go imports and literals differ. Expand a row to see each round's actual expression and digest. A fresh generated trial cannot match an older fixed-input trial.

For pinned workloads and historical reports the viewer compares recorded source hashes, edit sequence and probes. It ignores per-trial package manifests, locks and the rustc crate name. Older reports use the entry file when the edit path is absent. Go commands with different recorded source hashes are excluded under this policy.

Hirsel samples with different cache outcomes, body rechecks or native compilation counts get separate rows. For example, a new app that compiled every native member cannot share a median with one that reused every member. A fraction such as `n = 1/5` means only one of the five rounds did this work. Missing work evidence, unmatched inputs, different machines, pinned CPUs or run settings withhold the change. The viewer keeps the available observations visible. Rounds are unpaired, and differences in load, cache history and trial order can affect these descriptive comparisons.

Hirsel timings in **Compare runs** also split by `trials[].samples[].metrics.compiler_route`. The compiler reports `resident` for a resident request and `direct` for direct compilation, including a fallback inside a resident process. Cache hits, save mode and flags cannot identify the route. Two unreported routes can match, so historical reports remain comparable. When only one side reports a route or the routes differ, the viewer keeps each observation and withholds its unmatched timing change.

**Less reuse in B** jumps to a Hirsel command where the share of check hits, executable hits, reused bodies or reused native members fell across all rounds and routes. This menu covers all commands, even outside the current filters. It compares matching inputs and settings with complete work counts. Body and member fractions require equal totals per command in every round. A saved executable supplies neither count. The jump opens a work group whose share grew in B. Its round selectors include every outcome and route for that command, while the timing table stays with the group and route you opened.

Open a Hirsel row and choose a round on either side to inspect the edited file, expression, source hashes and reported rechecks. Repeated rows with the same body name, reason and cause show a count. **Cause unreported** leaves the compiler's reason visible. Partial lists show how many rows the report retained. The clocks measure whole commands, phases and nested stages. A child stage is included in its parent. The report supplies no time per body.

The **Proofs** line shows the range of saved proofs decoded in each group. A fraction in parentheses gives the number of readings over commands when coverage is partial. Fallback, lost reuse after the first command and proof replay misses flag affected rounds. These observations leave timing groups unchanged.

Both **Inspect individual commands** and the round details in **Compare runs** show the compiler's selected path, schedule and any cache fallback reason. The literal schedule `unknown` is a reading. A dash means unavailable. **Attempts** counts repeated body checks, and **Proof bytes** shows the size of the proofs unpacked. **Lost reuse** counts bodies rechecked because saved work was unavailable. **Body-key misses** lists lookup failures by input, including `proof_replay`. These counts can differ from the reasons for rechecking bodies. An empty miss map reports zero. Expand **Named checks** for each pass and checking round in order. Checks can share bodies. Read `load_columns` and discovery counts separately from proof decodes.

Two **All members reused** commands can do different work. Compare **Member hits** after lowering with hits without lowering, then check the recorded disk lookup reasons. On unchanged commands, compare the wait for the compile offer with the overlapping resident planning time and whether inputs were reacquired. These observations describe the selected round on each side and leave the timing groups unchanged. Missing readings do not imply zero work. Expand **Command and resources** for arguments, exact times, memory and available CPU readings.

### Inspect one run

Choose a workload group and mode, then open **Hirsel stage costs**. Start with **Body edit** to find recurring work. The menu keeps each step, mode and reported compiler route separate. **Rank by** chooses the clock for ordering stages and selecting an example.

- **Self wall** uses `self_ns`, the stage's wall time excluding child stages.
- **Elapsed wall** uses `elapsed_ns`, the wall interval including child stages.
- **Process CPU** uses `cpu_ns`, CPU time spent by the process during the stage, including child intervals. It can exceed elapsed wall time. Never add CPU to wall or sum nested stages.

Open **Stage resources** for the largest RSS increase across the selected commands. Choose a round or rank by heap change, end RSS, worker or queue time, items, bytes or user instructions. Activate the value heading to see decreases first. Select a stage for the exact readings and original command. A dash means unavailable or outside the viewer’s exact integer range. Older reports can omit readings that their original metrics files kept.

Heap change measures bytes held by the main thread. RSS change sums the process changes over the stage’s intervals. End RSS and the process lifetime peak are snapshots at the end of its last interval. The child peak comes from the runner at command exit and excludes a separate resident server. Never add nested readings or peaks. Worker time sums elapsed time across threads. Queue time measures elapsed time beyond the busiest thread. Each stage counts its own items and bytes. Reads cover local sources and caches, writes cover local caches.

To investigate one slow invocation, choose the sequence containing the step. For example, choose **Edits and undo**, then **Undo** in **Hirsel stage costs**. The step menu shows the maximum command wall time for each mode and route. Open **Inspect individual commands** and select a workload and round. The list starts with the slowest command, even when none of its stages recur.

The detail shows command wall, compiler process clocks, the source change and the original metrics path. Expand **Command** for the arguments. For the compiler workspace, the viewer shows the recorded trial ID (`arm.id`). Missing or repeated IDs leave distinct trial identities unverified.

A measured resident request shows up to four intervals. **Client dispatch** covers registry lookup through sending the request. **Wait for compile offer** covers the client's first receive, which can include transport, planning and previous work. That reading alone cannot identify a blocker. **Resident setup** runs from decoding the grant to entering the request. **Resident call** includes the compiler's own stages. Never add these intervals to phases, stages or previous settlements. Gaps include the grant exchange and result delivery.

The optional `metrics.resident_request` array records a `name` and duration in `ns` for each interval. The client reports `client_dispatch` and `client_wait_for_compile` in order. The resident reports `resident_setup` and `resident_call` when measured. Either can be absent, shown as a dash. A measured zero stays zero. Direct commands omit the array. Older or unmeasured resident commands can omit it too.

When the `resident_call` row includes a measured `window`, expand **Profile resident call** in the command detail or in **Compare runs**. It shows the resident `pid`, `clock` (`CLOCK_MONOTONIC` on Linux or `CLOCK_UPTIME_RAW` on macOS) and exact decimal nanosecond strings `start_ns` (inclusive) and `end_ns` (exclusive). Their difference must equal the call duration. The reader rejects misplaced or malformed windows. Empty intervals have no samples to select. Direct commands and older reports without a window have no profile commands. Plain runs collect no compiler metrics.

The `hirsel prof timeline` and `hirsel prof top` commands select the call from an **existing capture**. Replace the example filename with the capture path. Verify that it covered this process on the same host and boot. PIDs can be reused. Check the timeline clock and `coverage.capture_overlap` against `coverage.capture_start_ns` and `coverage.capture_end_ns`. The timeline echoes requested bounds even when the capture missed part of the call. Samples can include other work in the process. See [Find one resident build in a CPU capture](../../../docs/spec/profiling.md#find-one-resident-build-in-a-cpu-capture).

The wait row can also report **Resident planning** (`resident_plan_ns`) and **Inputs reacquired** (`inputs_reacquired`) together. Planning measures elapsed time after the resident classifies the request until it offers to compile. It overlaps the client wait. Do not add the two times or attribute their difference to a particular cause. **Yes** means the resident captured inputs, including on the first request. **No** means it reused a plan and could still refresh edited files. Without the pair, both observations are unknown.

**Wait overlap** shows how much of that same wait coincided with the previous request on this resident, which can belong to another package. **Prior service** runs from classification through disconnect. **Flush** follows disconnect. **Settlement** covers observed settlement steps. These intervals can include pauses or a flush with nothing to save. They cannot establish why the client waited. Never add them to the wait or to command cost.

The `client_wait_for_compile` row reports `previous_service_overlap_ns`, `previous_flush_overlap_ns` and `previous_settle_overlap_ns` together when measured. The three disjoint overlaps must fit within the wait. Zero means no observed overlap. Without the triple the overlap is unknown and the line stays hidden, both here and in **Compare runs**.

Expand **Wall breakdown** to see where a single resident command spent its time. The heading identifies the largest part and its share of command wall. The parts add up exactly in nanoseconds, regardless of the stage ranking clock.

- **Wait for offer** measures the whole client wait. Resident planning and work on a previous request can overlap it. Count the wait once.
- Inside the resident call, **Back end** uses the outer `lowering_codegen` interval or the two outer intervals `lowering_passes` and `codegen`. Other stages also use their outer elapsed times. **Other call time** is the part of the call left after those intervals.
- **Image write** runs after the call. The viewer subtracts `image_write` from its parent `save` before assigning **Save** to the call. **Other command time** is what remains after dispatch, wait, setup, the entire call and image writing. Neither remainder identifies a cause.

A measured zero stays visible. Checks omit image writing. Artifact hits omit the stages skipped by reuse. Direct commands and reports without a recorded route have no breakdown. A resident command needs all four clocks, intact metrics and one complete set of recognized outer stages. Missing, duplicated or inconsistent intervals leave the breakdown unavailable. The original stage rows remain available independently.

For a matching **first build** or **body edit**, the January 1 forecast compares that command with the estimate for its own program. The four signed differences add up to measured wall minus forecast.

| Difference | Calculation |
| --- | --- |
| Volume vs forecast | Back-end budget for the observed IR and member counts minus the forecast back-end cost |
| Back-end CPU − budget | Measured back-end CPU minus that observed-volume budget |
| Back-end wall − CPU | Elapsed back-end time minus its CPU time. This can be negative. |
| Other wall vs forecast | Wall outside the back end minus the forecast for everything outside the back end |

The viewer stores the January 1 estimates for the nine data structures rounded to the nearest nanosecond. It matches the single-job release run against fixture revision `49c4c9606b81f23d52507e10edcbda78b29d22c6`, both source-file hashes, the original and edited driver hashes, the exact edit and the measured source byte counts. Missing evidence, a different source or inconsistent emitted-member counts leave the forecast hidden. **Back-end CPU** still uses the measured work whenever its own inputs are available.

Read the work counts alongside elapsed wall time to see what ran even when **All members reused** appears.

- **Rechecked / bodies** counts rechecks over all observed bodies, rechecked plus reused in `invalidation`. Each body counts once across joined checks. Attempts can repeat. Omitted body rows leave totals intact.
- **Disk lookups** shows each recorded `lowering` and `deferred_index` hit or miss with its reason when available. Missing or ambiguous readings are omitted. Only the cache row can establish a `guard changed` miss. A command can miss both lookups and still reuse every machine-code member.
- Older reports show the recorded `lower_replay.count` or `lower_discover.count`. Both can include generated entry work. Discovery time covers all discovery work. Older `hir_lower` counts could measure encodes, so these rows cannot establish how many calls to `lower.core` ran.
- When the report separates **Member hits**, **hir_lower calls** counts calls to `lower.core` in the settled walk, including speculative work and retries. Reused machine-code members fall into three groups. **After lowering** and **Without lowering** distinguish whether the walk called `lower.core` for that body. **Entry** covers wrappers and stubs outside the walk. Parallel waves show **prepared ahead** as a subset of hits after lowering.
- **Compiled / members** counts published machine-code member cache misses over hits plus misses. **Relinked** counts layout rewrites, with no reported denominator. Zero published misses can still accompany lowering, encoding and linking work. An **Executable hit** restores the whole image. Check mode has no native work counts.

Open **IR optimizer** for one command to see how much IR entered optimization and how often the compiler examined it. Inputs count successful optimizer calls, which can differ from pass invocations and compiled members. The inlining ratio compares instructions after and before the unique inline pass row. Each loop has its own input count. **Revisits** subtracts those inputs from scans or walks. **IR visits** counts instructions examined, including repeats. Loops can overlap. Keep their counts separate.

**Reused flow facts** shows scans without a rebuild attempt and the share of flow instruction visits that used existing facts. Reuse walks and applied rewrites describe separate work. A dash marks an unavailable reading or ratio. A measured zero stays zero. Ratios need safe counts and a positive denominator. Older reports and dropped metrics omit this panel. In an interleaved comparison, a round with different measured visit counts flags the largest absolute change for one loop as B minus A.

Open **Back-end work** for a single build here or on either side of **Compare runs**. The ratio measures the compiler's retired user instructions per incoming IR operation. The denominator counts the static IR entering inlining once (`inline.instructions_before`). The numerator uses `instructions_u` from the outer `lowering_codegen` stage or from both disjoint outer stages `lowering_passes` and `codegen`. This includes lowering and code generation through encoding, excluding linking and execution of the program.

The detail shows IR size after inlining and on entry to encoding (`encode.instructions_before`). Never sum sizes across passes. Inline and encode body visits can differ and can include repeat visits. Source bytes read (`source_read_parse.bytes_read`) can exceed the edited bytes. Encoded bytes (`direct_encode.bytes`) cover this command's encoding work. Executable bytes (`layout_link.bytes`) include reused code.

A dash marks an unavailable count. A measured zero stays zero. Missing or repeated inline rows, zero incoming IR, mixed or incomplete outer stages and invalid counters leave the ratio unavailable. Dropped metrics supply no readings. A build that reused all members can report both zero encoded bytes and substantial work without an inline row.

Expand **Back-end CPU** inside **Back-end work** to compare one request with the fixed January 1 cost model. The viewer divides measured CPU time by the budget and shows how far over or under it ran. Times retain nanosecond precision. The ratio rounds to six significant digits. CPU uses `cpu_ns` from the same outer stages as the instruction count. Either reading can be present without the other.

The budget takes the larger of two estimates for the observed work.

- **Compute** allows 1,845 cycles per incoming IR operation and 4,200 cycles per emitted member at 5 GHz. The member count uses misses in the single `members` cache row, excluding reused members and layout rewrites.
- **Streaming** allows 1,200 bytes per incoming IR operation at 20 GB/s. These are assumed bytes of memory traffic. Encoded bytes and executable size are separate observations.

This design estimate makes no prediction about the machine's physical limits. Missing input counts, zero incoming operations, ambiguous member counts or incomplete CPU readings leave the comparison unavailable. The original nine-app estimates of 4.303 ms for the first build and 1.799 ms for an edit were geometric means for whole commands based on input sizes. They play no part in this back-end CPU calculation.

Elapsed wall uses the named stages, including the children in parentheses. A dash means unavailable. Missing or ambiguous stages contribute no reading. **Rank by** sorts the individual stage readings without changing the selected command or these elapsed times. The first five timed rows appear initially. **Show all** includes the other timed rows and keeps repeated pairs separate. A missing clock sorts last.

The largest gap uses the longest reported `unaccounted` interval by elapsed wall, independently of the ranking clock. Its time can also appear in the parent's self wall. Do not add these readings. The clocks alone cannot identify what caused a delay. A missing gap reading gives no evidence about its duration.

The **Recurring stages** table ranks up to five stages by positive median duration. Each column gives its own coverage. A median needs one valid reading in more than half of the commands. A dash means insufficient coverage. Recorded zeroes count. Missing clocks, repeated stage and parent pairs and dropped reports contribute no timing. The ranking omits `unaccounted` rows and previous save settlements. **Wall share** appears for wall clocks only. It takes the median of each measured duration divided by that same command's wall time. The table uses individual commands even when the chart above shows p95.

Select a stage name to inspect an actual command near the median for the ranking clock. The three medians can come from different commands. Compare the three readings on a single round below the table. Expand **Command** for the original metrics filename, program and arguments. Older reports can lack some or all clocks.

**Hirsel body checks and native compilation** follows the selection on every tab. Compare rechecked bodies with compiled native members. One body edit can affect multiple members. The viewer separates command wall times for full compilation, partial compilation and reuse of all members within each program, mode, step and compiler route. Select **Show individual rounds** to match the counts and wall time to a trial. The generated Markdown gives the same breakdown for new apps, edits and undo. The chart and original timing tables keep every round.

**Unknown** marks insufficient evidence, **Dropped** indicates lost metrics, and a dash marks an unavailable or inapplicable count. None of these readings measures OS cache state.

Choose **Shared tariff · 8 routes** and include the edit to see the reported work. Hirsel must recheck exactly `tariff$/total$` with the trial ID substituted in both names. Go must build all ten packages on the first invocation and the edit, then reuse them on the unchanged commands and undo. Body and package counts measure different units. Each trial records the entry point in `main_file` and the file patched and hashed for each sample in `edit_file`. Earlier reports edited the entry point directly.

Expand **Hirsel wall vs phases** on any tab to compare the time from launch through exit with the compiler's reported phases. The table shows each selected Hirsel program, mode, command and route separately, even for a sequence or group. **Pairs** counts rounds with a complete phase sum. The viewer subtracts that sum from command wall time in each round before taking the median or p95. If any round lacks a complete sum, the wall time remains and the other two columns show a dash.

This difference can include startup, coordination with a resident compiler and result delivery. Overlapping phases can make it negative. The difference alone cannot tell you how much time a command spent waiting. The viewer counts combined lowering and code generation once and excludes nested stages and optimizer passes from the phase sum.

Before comparing hosts or revisions, check the range of history sizes reported at open. Expand **History opens and reads** to match each round to its stage's elapsed wall time, bytes, count and user instructions. Different amounts of retained history can change the work even for the same source. Compare matching roles and parent stages. For example, an open by a publisher and an open by a request can report similar bytes with very different costs. Reads within restore and proof loading appear separately. Stage times may overlap each other and the reported phases. Never add them to the phase sum or to command wall time.

**Previous settlements** shows earlier saves reported by the resident compiler. The workload, step and round identify the command carrying the receipt. Other requests may have run since the save began. The total covers reopening history and executing the settlement steps. It excludes the initial slot reservation and requests served between steps. Keep these observations separate from the reporting command’s timings. They cannot establish how long a client waited.

**SMT activity** shows how many selected commands have readings for every sibling of the pinned CPU. Expand it to compare each command's wall time with the busy percentage and raw busy / total ticks for each sibling. The range includes individual readings from partially covered commands. **Hirsel vs peers** shows the two selected compilers and the commands in the selected sequence. **Dev vs release** shows the two modes for the selected Hirsel step. Every timing contributes as usual, including those without observations.

**Peak RSS** in **SMT activity** gives the largest resident set size reported by the OS for each selected command. The summary shows coverage and the highest reading. Expand a MiB value for exact bytes. A dash means unavailable. The column stays hidden when the selection has no readings.

The runner waits for the original command, stops the timer and reads its peak while releasing that same child. The optional v2 field `trials[].samples[].peak_rss_bytes` omits zero or unavailable readings. Linux wait accounting can include the peak of a larger descendant when each parent waited for its child, such as Cargo waiting for rustc. Peaks are never summed. A separate resident compiler server is outside the measurement, so a client can report a small peak even when the server holds a large workspace.

**Pinned CPU queue delay** appears in the same section when the report includes scheduler observations. The summary gives coverage and maximum delay. Open a row's run / queued values for raw nanoseconds, timeslices and the cost of each probe. A quiet sibling can coincide with several runnable tasks on the pinned CPU. Queue delay sums waiting time across those tasks, so it can exceed command wall time. Neither reading tells you which tasks ran, how long the compiler waited or what caused a slowdown. Never subtract queue delay from command time.

The runner reads the Linux `thread_siblings` mask once with `head`. One `grep` immediately before each compiler command and one after read `/proc/schedstat` for the pinned CPU and `/proc/stat` for siblings. With no sibling or unavailable topology, the probes still read `/proc/schedstat`. Both processes run outside the timer. The observation window is slightly wider than the command and includes some probe work. The extra time between commands varies by host and can let background writes finish. Small tick counts give coarse estimates.

In `hirsel-compile-comparison/v2`, `trials[].samples[].smt[]` records the sibling `cpu` and `ticks.busy` / `ticks.total` deltas. Busy sums user, nice, system, IRQ and soft IRQ. Total adds idle, I/O wait and steal. Guest time is already counted in user and nice. A reading with `missing` explains unavailable topology, no sibling, invalid or unavailable counters, or a window with no elapsed tick. Only a positive total can indicate 0% busy.

The optional sample field `schedstat` identifies the pinned `cpu`. Its `delta` records the Linux format `version` and differences in [CPU fields 7–9](https://docs.kernel.org/scheduler/sched-stats.html#cpu-statistics) as `run_ns`, `wait_ns` and `timeslices`. The reader accepts versions 15–17. Missing, malformed, reset or stalled counters and unsupported or changing versions give a `missing` reason. Zero queue delay is a valid observation when other counters advance. `before_probe_ns` and `after_probe_ns` measure each available probe from launch through exit. Older v2 reports can lack scheduler or memory readings. The viewer hides this section for v1 reports.

Choose **Hirsel compiler workspace** to see both edits in each round below the chart. The first follows two unchanged builds. The next changes the same function again. **Replay failed** counts rechecked bodies with reason `replay_failed`. **Checkpoint reads** shows the compiler's `checkpoint_read` stage count. A dash means the count was unavailable. A missing stage tells you nothing about resident reuse. Older reports may have this evidence only in the original metrics files.

The next edit still requires exactly one rechecked body. If reopening a checkpoint causes additional rechecks, the run stops before writing a comparison. Inspect `resume_edit.metrics.json` and `edit.metrics.json` in the failed trial's directory with `hirsel prof builds`. The stage counts are in each file's `stages` array.

### Compare commands within one run

Choose **Hirsel vs peers**, then a mode, compiler and program group. Build typically offers Go, direct rustc, incremental rustc, optional Cargo and GCC for the public data structures. Check offers incremental rustc and optional Cargo. With `--silk`, **vs Silk** covers all three generated programs in build mode. Check commands have different semantics. Only tools present in the selected mode appear.

Both tools must have the same trial ID and output probes for each program, mode and round in the open report. The viewer lists missing peers and mismatches. The compiler workspace has two edits and no peer, so it stays in **All compilers**. Opening run B in **Compare runs** leaves this view on run A.

The table shows the initial command, the two unchanged repeats individually, and the first body edit. **Through repeat 2** sums the initial command and both unchanged repeats. **Through first edit** also includes the edit. **All six commands** includes the changed repeat and undo. These sequences overlap. Each total uses the original command wall times once per trial. Setup, output checks and gaps between commands are excluded.

For each tool and program, the viewer takes the median of those trial totals. The summary gives each program equal weight in the geometric mean. The ratio is the geometric mean of Hirsel time divided by peer time. Below 1 favors Hirsel. A win requires a strictly lower median on that program. The program chart shows the percentage difference from the peer.

The **spread** below each mean is the largest ratio of slowest to fastest trial for any one program in the selection. Each compiler can have a different program with the widest spread. For a sequence the ratio uses each round’s total wall time. Every round still contributes to the original median.

Select **First edit**, then follow **slowest round** to inspect both compilers on the same trial ID and probes. Or expand the round details and use **Show rounds for** to see a single program’s ranges and all its trials. The filter only changes the round details and ranges. Expand any round for the trial ID, command arguments, changed source, exact nanoseconds and peak RSS bytes. A sequence shows the highest available command peak. The range above the rounds covers individual command peaks, with the number of readings out of the selected commands. Peaks are never summed. A dash means no reading.

Sibling ticks and pinned CPU run and queue counters cover activity around the command. These CPU counters include other tasks. They cannot establish why a command ran slowly. A change in wall time or memory use alone does not establish a cache hit or miss.

Choose **Repeat 1** to investigate an unexpectedly slow first unchanged command. Open the round details to see both tools' wall times alongside the Hirsel artifact hit, any earlier save and its generation handoff. The handoff is already part of the save. These intervals can overlap the command and do not establish client waiting time. A dash means no reading. **Program detail** also offers individual steps and shorter sequences such as both unchanged repeats alone.

### Read the command timings

Open `full/README.md` for milliseconds by workload and `full/report.json` for the raw nanoseconds, command arguments, identities, input hashes, expected answers, stdout and counters. Use identical machines, CPU affinity, workload selections and flags when comparing kits. The median uses the middle sample or the midpoint of the two middle samples. The nearest-rank p95 is the maximum below 20 samples. Diagnostic requirements below apply to the recorded commands.

- **New app** gives each trial a distinct application identity. Trials share toolchains and caches. Generated and data-structure builds require zero initial Hirsel native hits. The full compiler can reuse shared members and relink. Its results include the actual counts.
- **First check** requires evidence of new bodies or an unavailable saved revision. When a different compiler saved the previous state, Hirsel reports `compiler_changed` in place of `no_saved_revision`. Both require actual rechecking. The raw metrics retain that distinction so you can identify the first run after changing toolchains.
- **Unchanged 1 and 2** keep the exact argument vector and output paths. The first call may wait for cache publication. Either can encounter work from the previous request, so keep both. Direct `rustc -O` and GCC compile again even when the file has not changed.
- **One body** changes an expression with an observable result. A normal Hirsel edit must recheck the named body alone. The generic weight edit rechecks several instances of one function. For the compiler workspace the first edit after exact hits can restore less state. It has its own measurement before the steady edit. **Changed repeat** checks the new result again. **Undo** must recover the original source and, in executable modes, the original binary digest.
- **Build** runs `hirsel build`, Go with `go build -v`, rustc with `-O` both directly and with a per-trial incremental directory, and GCC with `-O3` on the data structures. **Check** pairs `hirsel check` with incremental `rustc --emit=metadata`. These check modes have different semantics.
- **Cargo** times the whole project command, including its decision to reuse an unchanged crate. Each `cargo_fresh` value in the sample records Cargo's JSON artifact flag. The runner requires reuse on both unchanged builds and the changed repeat, and new work on the first build, edit and undo. The Cargo row appears in **All compilers** when selected. Both rustc rows always invoke rustc directly.
- **Silk** times the whole project command. Each trial gets a fresh package name and project directory. The six commands share that project's `.silk-cache/` and verify the image at `.silk-cache/out/<package-name>` against all four probes. Silk can reuse compiler artifacts across projects through `$SILK_HOME/cache/v1` (default `~/.silk/cache/v1`). The report includes `silk --version`, command arguments, manifest and source hashes, image hashes and stdout. Build logs retain Silk's stderr. The runner makes no cache-hit inference from elapsed time.
- **Validation** checks the program at every executable step. Generated programs use four argument counts. Data structures compare the ten unique rows with pinned answers after removing only the variable execution time. The compiler checks a one-function source and verifies its edited response. Go's verbose package list distinguishes new builds, hits and edits. Invalid runs exit with an error. Use only a complete `report.json` with `status` equal to `ok`.

The **Hirsel compiler clocks** table compares new apps and edits. Command wall measures launch through exit. Process wall and process CPU come from the compiler. Each cell gives the median milliseconds and the number of observations for that clock. A dash means the clock was absent. Rows without either process clock are omitted. The command measurements above still include every round.

A background cache writer can outlive the command that started it. A writer already running on another core can consume CPU there even though the runner and each foreground compiler are pinned to one CPU. When comparing two runs, check for changes in the gap between process wall and process CPU and read both unchanged invocations. The cost of the same cache write can move between them.

In `report.json`, `trials[].samples[].elapsed_ns` holds command wall time. The sample's `metrics.accounting` retains `process_wall_ns` and `process_cpu_ns` when reported. The corresponding `summary[]` fields give each clock's count, median and p95. Hits can omit process clocks. Look for settlement and publication details in `metrics.cache[].reason`, and for the compiler's save behavior and outcome in `metrics.execution.actual_save` and `metrics.execution.classification`.

For a `metrics.cache[]` row named `settlement`, `elapsed_ns` is the earlier save’s total. Each stage can report `_ns`, `_count` and `_bytes`. Repeated sections are combined by name. When the measured intervals form a valid breakdown, the named durations and `other_ns` partition that total. Incomplete or overlapping intervals can leave only counts, bytes and a total. A dash means no reading. Older receipts can supply just a reason.

`history_open_count` counts newly opened files. An existing handle can report zero opens alongside nonzero bytes. The publisher handoff includes a readiness handshake when needed. The generation transfer count measures pieces in the transfer attempt. Several stages can handle the same bytes, so their sizes cannot be summed to infer retained history.

Each Hirsel sample retains the reported `metrics.stages[]` rows in order. The viewer highlights `history_open` and its role variants and `history_read`. Use `within` to identify their parents. Rows carry `elapsed_ns`, `self_ns`, `cpu_ns`, `instructions_u`, `bytes`, `bytes_read`, `bytes_written` and `count` when available. An explicit zero count can accompany a nonzero duration. Missing values stay absent. Earlier reports may retain only stage names and counts on compiler edits. Use the original metrics files for missing evidence.

The runner keeps a separate log for each command under the trial directory. Cargo logs contain the JSON event stream from stdout. Other compilers' logs contain stderr. The runner also moves each original Hirsel `--metrics` file there after timing so the destination stays constant across invocations. Inspect a sequence with the built-in profiler. Set `READER` to a compatible version such as `ca19bb4c4e00` if the measured kit predates support for reading saved metrics.

```bash
trial=full/heap-build-hirsel-1
"${READER:-$HIRSEL}" prof builds "$trial"/{first,noop,settled,edit,repeat,undo}.metrics.json
trial=full/compiler-build-hirsel-1
"${READER:-$HIRSEL}" prof builds "$trial"/{first,noop,settled,resume_edit,edit,repeat,undo}.metrics.json
```

The profiler reports phase and cache evidence. End-to-end wall time in the comparison includes launching, waiting for a resident and writing the result. Phase sums can omit some of that work.

## Edit to running result

Measure a build and the resulting program through exit on Linux. Each command must exit successfully and produce its exact expected stdout, including newlines. The [cases](targets.hirsel) exercise hjq rounding, Codebase history formatting against a local empty project, and the headless Ramshoot simulation with 254 bots. The simulation checks the full state, packet and combined digests along with the edited statistics.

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
"$HIRSEL" build tools/perf/edit-loop --locked --grant Exec=host -o "$RUN/edit-loop"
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

- One `hirsel build --locked --json --report-phases` per turn supplies both the executable and the instrumentation. These diagnostic wall times include reporting overhead. No separate check, link, daemon or second diagnostic build runs.
- Monotonic `total_ns` adds build and start through stdout drain and process exit. Patch writes, JSON decoding and verification are outside timing. The median and nearest-rank p95 use paired totals. With five samples the p95 is the largest observation.
- `check_ns`, `lower_ns`, `emit_ns` and `link_ns` use the reported phases, with `codegen` mapped to emit. `unattributed_ns` is computed for every sample as `build_ns - sum(ns for every phase reported by the compiler)`. It therefore includes report overhead and any phase the JSON did not name, while `total_ns = build_ns + start_ns` still reconciles exactly. The per-sample value is computed before either median or p95 is taken. An absent named phase stays absent and is never fabricated as zero. Never derive unattributed time by subtracting independent phase medians.
- Body checks use `result.reused` and `rechecked`. Native units use `native.reused` and `compiled`. `lowering_hits` counts reused lowerings and `counters.relinked` counts rewritten link members. The CLI reports a whole executable hit separately and supplies no count of retained link members. A cached executable can skip all four phases.
- The `edit-loop/v2` workload requires each edit to recheck a changed body. See `report.invalidation.reasons.body_changed`. A complete executable hit, missing saved revision, signature change or instance change aborts the pair and the run. Reuse of native units remains valid, including when all units are reused. Unchanged controls can still hit complete images. The receipt is diagnostic and leaves `qualified` false.
