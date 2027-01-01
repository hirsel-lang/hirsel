# Ordered Head turns

Measures what one ordered call costs in the Store and the runner, compares two or three builds,
and ranks where the cost is. Every run leaves one receipt format, so a baseline and each later
experiment can be read side by side. The program is pure Hirsel.

- The **matrix** runs the test entries `runner@1/runner/ordered_turn_main` and
  `store@1/store/turn_transfer_main` at the widths in `cases`.
- The **Place** workflow runs a release Place under the native driver: 32 clients at depth 40, an
  exact oracle over 100,000 accounts, then SIGKILL, reopen and the same oracle again.

## Build

```bash
store_bench head-turn --host /tmp --kit "$HIRSEL" --source-rev "$(git rev-parse HEAD)"
"$HIRSEL" build tools/perf/head-turn --release --package-store core/vendor -o "$RUN/head-turn"
```

`store_bench` is the shell function in `core/tools/store_bench/README.md`. Its `head-turn` arm leaves the `runner` and `store`
images of one revision in `target/store-bench/head-turn`, each with an `image.json` that names its
kit, source revision, executable and detached DWARF. Copy that directory to `$RUN/A`, build the
other revision and copy it to `$RUN/B`. Every run hashes the image and the DWARF again.

A Place and its native driver come from an App build for one mode. Build the Place with
`--report-frames`: without the compiler's remarks in its debug file, `mine` refuses it. Put each pair in its own
directory, `$RUN/pA/send-once` and `$RUN/pA/recovered`, with the driver named `driver`, and give
the Place the same receipt:

```bash
head-turn identify --image $RUN/pA/recovered/place --debug $RUN/pA/recovered/place.debug \
    --kit "$HIRSEL" --source-rev REV --out $RUN/pA/recovered/image.json
```

`--kit` needs the kit's `revision` file beside it.

## Run

`plan` takes the arguments of `run` and prints the cells in order without measuring.

```bash
# Noise first: A against itself.
head-turn run matrix --a $RUN/A --cases $PWD/tools/perf/head-turn/cases --cpus 2 \
    --hirsel "$HIRSEL" --out $RUN/noise --negative-control
head-turn run matrix --a $RUN/A --b $RUN/B --cases $PWD/tools/perf/head-turn/cases --cpus 2 \
    --hirsel "$HIRSEL" --out $RUN/matrix --noise $RUN/noise --blocks 5 --profile
head-turn run place --a $RUN/pA --b $RUN/pB --store $RUN/store \
    --cpus 0,2,4,6 --client-cpus 8,10,12,14 --hirsel "$HIRSEL" --out $RUN/place \
    --noise $RUN/place-noise --profile
```

- Two arms run A B B A and three run A B C C B A, `--blocks` times. Each cell follows a
  cooldown, the first one too.
- `--modes` limits the modes. Every mode has its own rows, receipts and comparison. No figure
  mixes two modes.
- `--profile` adds one profiled cell per arm at the end. Its slowdown against that arm's
  unprofiled cells is `profiling_overhead_pct`, and its timings never enter a comparison.
- A run refuses unless its CPUs have the `performance` governor, are separate physical P-cores and
  are quiet. `--probe` runs anyway, for checking a setup, and its receipts are not valid.
- The CPUs must be open to the session. Where a host fences its timing cores into another cgroup
  slice, `taskset` fails with `Invalid argument`. The Place runs in a `systemd-run --user` scope,
  so its cores must be open to the user slice as well.
- `--port` is the port of the Place's own `Net` grant, 4110 unless it was built with another.
- `--store` must not exist. The run removes it after a cell passes and leaves it after a failure.

A matrix cell runs its row at `rounds` and at twice that. Both processes share their setup, so the
difference is the cost of the extra calls. The same subtraction gives exact allocations per
transaction from two `hirsel prof exec --mem=exact` captures. Cycles come from
`hirsel prof attach`, which starts after the setup.

A Place cell counts only its own process and cgroup, from the end of the warm-up to the end of the
measured time. The profiled cell captures user time in the first half of that window, then user and
kernel time in the second, to separate Head and Serve in both. The two captures and `perf stat`
together need more counters than a core has, so they never overlap, and a cell whose counters lost
any coverage is refused.

## Receipts

Each cell's directory holds its raw files beside `receipt.json` and `receipt.md`, format
`hirsel-head-turn/v2`. Reports derive IPC from instructions and cycles per transaction. Place
comparisons and reports derive p99 / mean from the two latencies in milliseconds. Readers reject
receipts that supply either ratio. The receipt lists every raw file with its SHA-256. Readers verify
each digest. A profiled cell has `cell.hprof`, `perf.data`, `perf.stat`, `prof_top.json` (self and
inclusive), `prof_callgraph.json`, `prof_costs.json`, the stages, units and losses, and
`annotations/`.

`valid` is computed, never set. A receipt whose verdict does not follow from its own fields is
refused. The reasons are in `refusals`: warm-up counted, a profile of another image or DWARF, a
failed oracle, SIGKILL reopen or durable prefix, no fixed governor or CPU set, no cooldown, a busy
host, or a missing raw file.

```bash
head-turn receipt $RUN/matrix/recovered-1/A1/receipt.json
```

## Compare and mine

`run` writes `comparison.json`, `comparison.md` and `prof_diff_B.json` for each row. To compare
receipts of other runs, or rank a profiled cell:

```bash
head-turn compare --a A1/receipt.json,A2/receipt.json --b B1/receipt.json,B2/receipt.json \
    --noise $RUN/noise/recovered-1/comparison.json --out $RUN/recovered-1
head-turn mine --receipt $RUN/matrix/recovered-1/Bp/receipt.json \
    --against $RUN/matrix/recovered-1/Ap/receipt.json --out $RUN/recovered-1-leads
```

A comparison takes the median of each arm. A change clears the noise only when it exceeds both the
negative control's change and the spread of every arm's own cells. Without a negative control
nothing clears. Profiled cells add the buckets `allocations` (a count), `copies`, `locks`,
`codec`, `store`, `runner` and `runtime` (cycles). `consumer` holds the benchmark's own code,
`profiler` the profiler's, and `other` what no bucket claims.

`mine` lists leads by cost, or by change with `--against`. Each names its function, source line,
callers, callees and annotation, and its owner:

| kind | owner |
|---|---|
| `compiler_lowering`, `missed_optimization` | Compiler |
| `stdlib_codec` | Compiler/Stdlib |
| `runtime_core` | Runtime |
| `store_runner` | Store/Runner lane |
| `consumer_only` | nobody else: listed apart and never counted as a general win |

A lead is a place to look. It becomes a win with a small reproducer under
`tools/perf/mine/veins` or an existing law, its exact instruction and cycle change, and charged
steps, byte limits, refusals, ownership, replay and peak memory unchanged.

## The 1M sequence

| run | arms | read |
|---|---|---|
| E0 baseline | A against itself, matrix and Place | noise, Head and Serve, first leads |
| E1 allocation reuse in a turn | E0 image, E1 image | `allocations`, widths 16 to 64 |
| E2 direct handler dispatch | E1, E2 | `runner`, `send-once` at width 1 and 40 |
| E3 recovered lone-call admission | E2, E3 | `recovered` at width 1, and the Place |
| E5 merged ledger and reply | E3, E5 | `store`, `transfer-journal`, reopen time |

Keep the E0 images. `--c` puts E0 beside two later builds in one run, so a gain that only undoes an
earlier loss shows.

## Rows

Each line of `cases` is a mode, the calls per turn and the turns of the shorter run. The
`send-once` and `recovered` rows run one blind `put` per call. Their `-transfer` modes move an
amount between two rows, with two typed reads and two writes per call. The `-journal` modes add the
Directory journal, so their difference from the row without it is the journal's cost. `transfer`
and `transfer-journal` do the same work in the Store without the runner.

`head_ns` covers writer-turn execution, including the Store batch close. The workload checks every
versioned reply and issue before it advances, then the final row and version, and prints no timing
line when a check fails. The runner law `ordered_writer_turn_matches_single_call_prefixes` covers
crash recovery and retained replies at each prefix.
