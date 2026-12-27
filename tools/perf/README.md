# Hirsel performance mining

The performance system is a pure-Hirsel portfolio miner. Build the operator from
this checkout with the shared kit and the frozen package store.

```sh
HIRSEL=/path/to/hirsel-self-host/hirsel
WORKSPACE=/path/to/workspace
PERF_SITE=/path/to/hirsel-perf-site
INSTALL=/path/to/hirsel-perf-native
STAGE=/path/to/staged-hirsel-perf-native
$HIRSEL lock tools/perf --offline --package-store core/vendor
$HIRSEL build tools/perf/cli --frozen --package-store core/vendor --release \
  --dir "$WORKSPACE" --dir "$PERF_SITE" \
  --dir /path/to/briefs --grant Args --grant Stdout --grant Stderr \
  --grant Clock --grant Tasks \
  --grant 'Env=HOME' \
  --grant 'Exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make' \
  -o "$STAGE/bin/hirsel-perf"
```

The build pins the digest of `exec.policy`, and the binary refuses any other
policy, even one edited while a sweep runs. Install the two together. `$STAGE`
is a copy of the installation directory with the new policy in it. Run one
native and one portable workload from there first, so a command the policy does
not admit fails before the service sees it.

```sh
(cd "$STAGE" && bin/hirsel-perf "$POLICY" mine \
  --workloads public_crypto,audio_pcm --out /path/to/scratch/mine)
```

When that exits 0 and `systemctl --user is-active hirsel-perf-mine.service`
prints `inactive`, move `exec.policy` and `bin/hirsel-perf` into `$INSTALL`.

Start the miner from its installation directory with the approved policy.

```sh
POLICY='--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make'
cd "$INSTALL"
bin/hirsel-perf '--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make' mine
```

The command admits the canonical portfolio from `tools/perf/mine/portfolio.hdata`,
stages portable workloads, dispatches measurements to the unreserved boxes in
`tools/pick-box.reserved`, and writes the live report to
`/path/to/hirsel-perf-snapshots/VEINS.md`. The machine-readable report is
`/path/to/hirsel-perf-snapshots/mine/coverage.json` with schema
`hirsel.perf.coverage/1`. An axis is `unmeasured` when the sweep ran a workload for it
and got no samples; `unmeasured` on the axis lists each such workload and why. An axis
is `cold` when no workload lit it and none was lost.

`executed_arm64` is covered when the ARM64 build of a mirrored workload ran under
`qemu-aarch64` on its box and gave the x86-64 answer. The run is no timing.
`external_compile_time_peer` is covered by clean builds of the portable `speedtest`
program by Hirsel, `rustc` and `cc`. Each builds it five times, one job at a time on one
core, and Hirsel starts each build from an empty cache of its own.

The miner reads the portfolio under its first `--dir` grant, so a checkout elsewhere needs
its `tools/perf/mine` copied to `$WORKSPACE/tools/perf/mine` when the portfolio changes.

An `entry` of `hirsel-public-benchmarks/<suite>/workload.json` names a portable workload kept in
the `hirsel-public-benchmarks` repository beside this one. The miner stages those suites from
their committed `main` with one `git archive`, which the `git` profile of `exec.policy`
has to admit. When staging fails, only the rows of those suites are lost, and each says
why. `store-peers`, `actor-churn` and `cold-deploy` run this way.

A portable row gets its box when it starts: the longest waiting row goes to the emptiest box
that accepts it. A box carries two rows, one building while the other holds
`portable-run.lock` for its profile and measurement. A workload with `needs_idle_box` has its
box to itself among the portable rows. A row may work for twice its `estimated_wall_s`, from
480 s up to an hour, and is then recorded as `timed out after 1200s` (its own limit) with the
phase it was in. Its wait for the lock does not count, and may last as long as the longest row
of the sweep. A classic row's measurement gets twice its estimate too, from 240 s up.

A classic row reads its sources and data from `~/.cache/hirsel-bench-peers` on its box, and no two
boxes hold the same ones. It goes to the emptiest box that holds all of them. The miner keeps a
copy of them in `inputs/` beside the receipts, and refreshes it when they change. When every
holder is reserved or away, the row runs on another box from that copy. When there is no copy
either, the row's receipt names the inputs that no available box holds.

`VEINS.md` ranks named veins. The functions below each app's hottest, and samples no
function claims, follow under "Everything else" with their split by code and their top
functions. `mine/whole_stack.md` keeps a row or a reason for every vein baseline. When a
sweep loses a workload's evidence, its rows keep their last figures, flagged with the kit
those came from.

`Priority` is `0.35 * share + 0.65 * bench gap leverage`. The share is the vein's cycle
share, or its instruction share when no cycles were counted. The leverage sums, over the
apps a vein is in, its cycle share there times `max(0, 1 - 1 / ratio)`, where `ratio` is how
far Hirsel is behind that app's external peer. A run against the base kit is a regression
check and never counts as a peer.

A portable workload takes its ratio from its own paired run. A classic suite takes it from
the newest live receipt for that suite, from the row of the case the miner profiles;
`tools/perf/model/bench.hirsel` holds the map and the rule. A bench loses weight as it ages,
when it measured another kit and when its receipt is unqualified. `VEINS.md` prints each one
with its peer and `[fresh]`, `[stale]` or `[missing]`, and lists those to measure again
under "Peer benches to run again". `mine/veins.json` has the same in `peer_benches` and
`flags`, beside `weights` and `veins`.

The live receipts are read from `--bench-dir`<!-- doc-ref: external -->, or from the `live` directory beside the
receipt directory when there is one.

Useful forms are as follows.

```sh
# inspect the dispatch without measuring
bin/hirsel-perf "$POLICY" mine --plan

# select a kit and an explicit base kit for paired measurements
bin/hirsel-perf "$POLICY" mine --kit "$KIT" --base "$BASE"

# limit a run
bin/hirsel-perf "$POLICY" mine --workloads compiler,parquet --hosts box-1

# render an existing receipt directory
bin/hirsel-perf "$POLICY" mine --render /path/to/hirsel-perf-snapshots/mine

# take the external peer ratios from another directory of live receipts
bin/hirsel-perf "$POLICY" mine --render /path/to/scratch/mine \
  --bench-dir /path/to/hirsel-perf-snapshots/live
```

`git_line_diff` is excluded from ordinary admission. Forecast-only candidates do
not count as measured coverage. `parquet_hybrid_pages` remains a page-only row
under `parquet`.
