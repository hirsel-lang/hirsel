# Hirsel performance mining

For the [pass checklist and corpus join](discovery/README.md#optimization-checklist-and-port-coverage) and the [two-kit score](variants/README.md#two-kit-score), use the existing discovery and variants tools.

For an on-demand [comparison of the edit loop](edit-loop/README.md), use
`edit-loop ladder`. It times build, test and run on programs of five sizes and on
the CompilerBench entry, in Hirsel, Go and Rust. `edit-loop compare` breaks down
single compiler commands on one CPU. Both work independently of the miner and its
published dashboards.

The performance system is a pure-Hirsel portfolio miner. Build the operator from
this checkout with the shared kit and the frozen package store.

```sh
HIRSEL="$HOME/.cache/hirsel/live/hirsel"
WORKSPACE=/workspace
PERF_SITE=/path/to/hirsel-perf-site
INSTALL=/path/to/hirsel-perf-native
STAGE=/path/to/staged-hirsel-perf-native
$HIRSEL lock tools/perf --offline --package-store core/vendor
$HIRSEL build tools/perf/cli --frozen --package-store core/vendor \
  --dir "$WORKSPACE" --dir "$PERF_SITE" \
  --dir /path/to/briefs --grant Args --grant Stdout --grant Stderr \
  --grant Clock --grant Tasks --grant Process \
  --grant 'Env=HOME' \
  --grant 'Exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make,pick-box,hirsel-kit,clang,gcc,aarch64-gcc,llvm-objdump,llvm-mca' \
  -o "$STAGE/bin/hirsel-perf"
```

`cli/exec.policy` holds the profiles of the MCA stage and the `git` commands of the
miner, including those of `mine yield`. Merge them into the installed policy. The
`data` directory of the MCA profiles is `$WORKSPACE`, the first `--dir` of the
build, because the program names each tool's working directory below it.
The build pins the digest of `exec.policy`, and the binary refuses any other
policy, even one edited while a sweep runs. Install the two together. `$STAGE`
is a copy of the installation directory with the new policy in it. Run one
native and one portable workload from there first, so a command the policy does
not admit fails before the service sees it.

```sh
(cd "$STAGE" && bin/hirsel-perf "$POLICY" mine \
  --workloads public_crypto,audio_pcm --out "$WORKSPACE/notes/scratch/mine")
```

When that exits 0 and `systemctl --user is-active hirsel-perf-mine.service`
prints `inactive`, move `exec.policy` and `bin/hirsel-perf` into `$INSTALL`.

Start the miner from its installation directory with the approved policy.

```sh
POLICY='--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make,pick-box,hirsel-kit,clang,gcc,aarch64-gcc,llvm-objdump,llvm-mca'
cd "$INSTALL"
bin/hirsel-perf '--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make,pick-box,hirsel-kit,clang,gcc,aarch64-gcc,llvm-objdump,llvm-mca' mine
```

The `pick-box` profile runs `tools/pick-box --drain-reserve BOX MINUTES OWNER`
or `tools/pick-box --release BOX`. Its image is `/usr/bin/bash`, and its `data` directory is the
`/path/to/briefs` of the build.

### Score published kits

`bin/hirsel-perf "$POLICY" score-kit` pins the live universe once and compares
it with the `parent_universe_id` in its `manifest.json`. Each host must match
both pinned paths, source revisions and compiler digests from `hirsel --version`.
Use `--curr KIT`<!-- doc-ref: external --> or `--prev KIT`<!-- doc-ref: external --> to replace either arm with a binary, directory
or unique kit prefix. Explicit kits need a sibling `revision`. If supplied,
`--head` <!-- doc-ref: external --> must match the current kit revision.

### Open veins and recurring opportunities

Each sweep measures the open repros on the selected compiler kit. To refresh only
these measurements, run `bin/hirsel-perf "$POLICY" mine veins ROOT --hosts HOST`.
The capture in `ROOT/vein_capture.txt` contains the kit revision, machine, CPU,
source hashes, ordered PMU pairs and sampled disassembly. Running
`mine --render ROOT` replays this evidence without starting a measurement.

`vein_liveness.md` and `vein_liveness.json` separate confirmed defects by
measured cycles, cleared defects with residual costs, closure candidates,
instruction-only rows and inconclusive probes. A microbenchmark score never
supplies a workload location. Board B requires an exact case, function and
line on the same kit, with a matching profiled peer. It charges shared functions once.

`hirsel-perf-mine.json` includes the validated discovery ledger and witnesses,
owner dispatch, peer opportunities, measured savings and optional MCA controls.
Place the discovery inputs, `opportunities.json`, `peers.json` and `ablations.json`
under `ROOT/discovery`, and the variant runner's `mining.json` and MCA reports
under `ROOT`. Missing or stale evidence receives no credit. Runtime deltas,
uncached build observations, code size, physical memory and logical reservations
have separate columns.

### Generated programs

`mine programs` compares random programs built by Hirsel, Clang, GCC and Rust on
the local machine. It also compares equivalent Hirsel programs using Linux
`perf stat` with access to user instruction counts. It takes no reservation.
Install the driver beside `hirsel-perf` with this command.

```sh
$HIRSEL build tools/perf/discovery/differential --frozen --package-store core/vendor \
  --grant Exec=host -o "$STAGE/bin/differential"
(cd "$INSTALL" && bin/hirsel-perf "$POLICY" mine programs --budget-seconds 1200)
```

Each run starts at the first seed no earlier run compared. `--count N` stops after
N seeds and `--budget-seconds N` <!-- doc-ref: external --> after N seconds; without either, a run takes 20
minutes. `--seed-start N` <!-- doc-ref: external --> starts elsewhere and never moves the cursor back.
`--jobs N`<!-- doc-ref: external --> sets the programs compared at once, 4 by default. `--kit`<!-- doc-ref: external -->, `--driver`,
`--rustc` <!-- doc-ref: external --> and `--out` name other tools or another snapshot directory.

| File in the snapshot directory | Contents |
| --- | --- |
| `programs-summary.json` | Counts of the run, its kit and the next seed. Also printed. |
| `programs-wrong-answers.json` | Open wrong answers, crashes and refusals, each with an owner and a repro. They never enter the ranking. |
| `opportunities.json` | The sweep's ranking with one group for each shrunk speed shape. |
| `programs/state.json` | Seed cursor and open shapes. |
| `programs/cases/<id>.hdata` | The shrunk program of each open shape. Hirsel pairs also have an `<id>-rewrite.hdata` sibling. |

A kit change replays every open shape first and closes those that now agree.
A shape is `seen_in_real_code` when a profiled line of the last sweep kept a check
for the same compiler reasons. Other generated shapes rank below every finding
from real workloads. An open wrong answer does not fail the run. The run fails
when no program could be compared.

### Hosts and snapshots

With explicit `--hosts`, `mine --dry-run` probes unreserved machines and prints the
initial split. A live sweep keeps the full requested native pool. It chooses one
CPU model, signature, core type, governor, cache line and set of resolved kit
revisions for the entire sweep. Up to three matching hosts can run at once.
A pinned row uses a quiet physical core without reserving the host. A row
that needs an idle machine requests its own lease for at most 30 minutes
and releases it when the row ends.
A busy or reserved peer can join later. The miner rechecks reservations at worker
completions and every 20 seconds during a long row. It probes only open hosts and
checks the fingerprint, current load and physical core again before admission.
An admission runs alongside work on the other hosts. Each host gets one portable
payload and can reuse it after a temporary reservation.

The miner builds a sibling staging directory and checks each selected receipt before
exchanging directories. `shards.json` records the planned and actual hosts, CPU class,
affinity and elapsed times. `shard-attempts.json` records each attempt, including
retries, in nanoseconds. Worker time includes reservation, preparation, quiet-window
wait, timing and profiling, plus transport and cleanup. Controller collection is
reported separately. A failed measurement is `Unknown` even when the previous
healthy receipt remains on disk. A withheld publication records the attempt in
`last_shard_attempt.json` and `last_shard_costs.json` beside the sweep status.
The `last-replies/` directory keeps the portable result and profile documents
returned by the latest sweep, including rejected attempts. For example,
`2.branch_search.profile.json` is the profile from attempt index 2 in the
costs array. Use these files to reproduce missing profiles and failed checks.
They never supply cached measurements or rankings.
When published shard timings are absent, the scheduler may use the last attempt's
durations. Only published receipts can be reused.

The miner loads one `mine_v1.Workload(...)` record from each
`tools/perf/mine/portfolio/<slug>.hdata`. The slug is the workload's exact `id`.
For portable entries the miner reads the runner's ID from the staged
`workload.json`. It preserves underscores and hyphens through preparation,
measurement, profiling and result matching.
The command mirrors the live report to
`/path/to/hirsel-perf-snapshots/VEINS.md`. The machine-readable report is
`/path/to/hirsel-perf-snapshots/mine/coverage.json` with schema
`hirsel.perf.coverage/1`. An axis is `unmeasured` when the sweep ran a workload for it
and got no samples; `unmeasured` on the axis lists each such workload and why. An axis
is `cold` when no workload lit it and none was lost. Each discovery queue reports its
full count and previews up to 32 findings. If the summary would reach 250 KB, it keeps
axis scores and counts and omits the previews and per-workload lists.

`executed_arm64` is covered when the ARM64 build of a mirrored workload ran under
`qemu-aarch64` on its box and gave the x86-64 answer. The run is no timing.
`external_compile_time_peer` is covered by clean builds of the portable
programs listed in [compile_peer.hirsel](mine/compile_peer.hirsel). Each comparison
pairs Hirsel with `rustc`, Clang or GCC on a supported native target. Each compiler
builds the program five times on one pinned core and the resulting programs must
agree on their answers. Hirsel reads the shared cache with `--no-cache-write`.
Every Hirsel build must compile at least one function and reuse none.
For unchanged invocations and verified edits, see the
[compilation benchmark](edit-loop/README.md#read-the-comparison).

For an absolute `--out`, grant its first path component as the first `--dir`.
For example, `/data/hirsel-perf-snapshots/mine` requires `/data`.
The miner creates `notes/…` under that grant and passes the absolute path to
`tar`. A deeper grant puts the stage in the wrong directory. `--plan` skips staging.
Copy `tools/perf/mine` to `$WORKSPACE/tools/perf/mine` when the portfolio changes.

The portable runner and its workloads are staged at the revision of the kit on the measuring box, so
the `git` profile has to admit any revision for those paths. A workload that landed after that
revision is unavailable until the box gets a later kit. The [sweep planner](PLANNER.md) resolves the live universe
once for the default compiler, base and profiler. Product rows use that same pin
when an explicit comparison kit is selected. Hosts must match the pinned revision
and immutable universe path.

An `entry` of `hirsel-public-benchmarks/<suite>/workload.json` names a portable workload kept in
the `hirsel-public-benchmarks` repository beside this one. The miner stages those suites from
their committed `main` with one `git archive`, which the `git` profile of `exec.policy`
has to admit. When staging fails, only the rows of those suites are lost, and each says
why. `store-peers`, `actor-churn` and `cold-deploy` run this way.

## Durable Places

The same miner schedules each selected portable row in one invocation. The runner keeps
the driver's JSON in `product_samples` even on a failed exit. This is a product comparison
with no cycle attribution. The usual paired-sample floor still applies to profiles.

| Series | Fast, on changed inputs or after 30 minutes | Longer runs (every three hours) |
|---|---|---|
| Hot durable writes and verified Create versus Wake | `place-objects/small` | `place-objects/full` every three hours |
| Actor churn | `actor-churn/churn-50` against local workerd | External 1,000-actor sub-daily receipts for RivetKit and workerd |
| Packed density and verified idle to zero | `place-density/small` | `place-density/full` every three hours |
| Fleet deploy, update, move and failover | `fleet-deploy/small` on loopback | `fleet-deploy/full` every three hours on two machines |
| Packed startup | | `cold-deploy/packed` every three hours, with restart readback |

The regular sweep takes the small row for each built-in workload. Use its `-full` portfolio
ID to select the longer run. A missing driver or second host produces an explicit refusal.
The Fleet driver gets the other unreserved host name in `{bundle}/fleet-peer` and must verify
two-machine service. The full churn producer supplies a new receipt for each peer under
`--bench-dir`<!-- doc-ref: external --> using the same schedule, host, resources and durability. It owns the kill drill.

Each driver reports planned, opened, admission errors, sent, unsent, acknowledged, late and
errors. An error or missing reply already counts among the unacknowledged writes. Late
counts only acknowledged writes. Failed admission or more than 1% lost or late disqualifies
a run. Keep planned-to-ack and send-to-ack p50, p95 and p99 separately. A warm write on
the existing session does not demonstrate Wake. Wake needs the stored value in the first
answer. A parked process still consumes resident memory. Zero needs verified eviction and
a successful Wake. The Fleet pause `max_gap_ns` is the longest time between two correct
answers around an event, from a caller that keeps sending.

`mine/live` feeds discovery. The Durable Places section in `VEINS.md` records unmatched
and failed rows as well as comparable costs. The first verified deployment seeds a baseline.
On the next distinct kit the miner checks both full revisions and kit digests, the host and
CPU setting, workload digest, placement, schedule, resources and durability before comparing.
The warm restart of the deployment under test is only its recovery check.

## Dispatch and scoring

Each workload receipt records `inputs.kit_sha`, `inputs.workload_source_sha` and
`inputs.peer_sha`. A sweep reuses a verified pair for up to a day when all three match,
subject to the shorter product schedules above. Missing inputs, a failed pair or
`mine --force` require another measurement. A hit keeps the original host, time, samples
and findings. With a single shared kit revision the miner checks portable receipts before
assigning boxes. During a kit rollout it checks against the selected host's revision.
The miner rebuilds the index, scores and snapshots from the entire selection.

The shared queue orders rows by previous execution cost or the portfolio estimate,
longest first. A free host takes the longest row it can run, even if the plan assigned
that row elsewhere. A blocked or failed attempt can move to an untried compatible
host. Fleet deployment requires an open companion. At startup, when both lease
slots are held elsewhere, the miner can wait up to one lease period for a slot
without reserving a worker. At the tail it waits up to three more probe intervals.
A noisy result can get one fresh run. The two attempts never pool samples.

A host runs one row at a time. Pinned microbenchmarks take no whole-box lease.
Only rows marked `needs_idle_box` request a drain reservation before preparation,
under a unique `hirsel-perf-mine:` owner. A busy host can stage such a row
while waiting for quiet. It must pass a new probe before taking any ordinary
row. The picker allows at most two leases
across the pool and each lasts at most 30 minutes. The miner releases its lease
when the row finishes or the process stops. A quiet window is required even with
a reservation. An open host has 15 seconds to become quiet and a held one has
five minutes. A timeout refuses the attempt.

Cycles count only when programs outside the row used at most one CPU in every
measured pair. The one-minute load average includes the workload itself. Each timed row runs in a systemd
user slice of its own, `hirsel_perf_row_*`, and the CPU time of that slice is the row's. A workload
that starts more scopes has to inherit the slice (via `systemd-run --slice-inherit`), or their time counts as other programs'.
A row measured in the current sweep is up to date on the kit of its box. A row carried over from an
earlier sweep is stale once most rows have another kit. A box resolves the kit link
once, so a kit refresh during a row does not change the row's kit. Only profiling and measurement hold
`portable-run.lock`. A workload with
`needs_idle_box` has its box to itself among the portable rows. A row may work for twice its
`estimated_wall_s`, from 480 s up to an hour, and is then recorded as `timed out after 1200s` (its
own limit) with the phase it was in. Its wait for the lock does not count, and may last as long as
the longest row of the sweep. A classic row's measurement gets twice its estimate too, from 240 s
up.

A classic row reads its sources and data from `~/.cache/hirsel-bench-peers` on the least
loaded box that holds them. The miner keeps a copy in `inputs/` beside the receipts and
refreshes it by content. The build and measurement boxes can both use this copy. When
every holder is reserved or away, the miner uses the kept copy and its content stamp. If there is no
copy either, the row's receipt names the missing inputs. For compiler timing, the build
itself is the measured operation and stays on the measurement box.

`VEINS.md` ranks named veins. The functions below each app's hottest, and samples no
function claims, follow under "Everything else" with their split by code and their top
functions. `mine/whole_stack.md` keeps a row or a reason for every vein baseline. When a
sweep loses a workload's evidence, its rows keep their last figures, flagged with the kit
those came from. `VEINS-detail.md` holds the individual findings, workload evidence and
any sections that would take the main report to 150 KB. Board C labels instrumented
evidence builds separately from clean warm no-ops.

`Priority` is `0.35 * share + 0.65 * bench gap leverage`. The share is the vein's cycle
share, or its instruction share when no cycles were counted. The leverage sums, over the
apps a vein is in, its cycle share there times `max(0, 1 - 1 / ratio)`, where `ratio` is how
far Hirsel is behind that app's external peer. A run against the base kit is a regression
check and never counts as a peer. A sweep compares two kits only when `--kit`<!-- doc-ref: external --> and `--base` name
different paths. Otherwise each classic row runs beside its external peer. For `compiler`,
the board names the portable program and external compiler with the highest ratio of
Hirsel to external median clean build time.

The live portfolio lists paired cycle ratios by clean portable row. Its workload bench
names the worst clean row. A function's gap and leverage use only the row that supplied
its profile. A contaminated profile has no paired ratio. A classic suite that the miner has not
run beside its peer takes its ratio from the newest live receipt for that suite, from the row of the case the miner profiles;
`tools/perf/model/bench.hirsel` holds the map and the rule. A bench loses weight as it ages,
when it measured another kit and when its receipt is unqualified. `VEINS.md` prints each one
with its peer and `[fresh]`, `[stale]` or `[missing]`, and lists those to measure again
under "Peer benches to run again". `mine/veins.json` has the same in `peer_benches` and
`flags`, beside `weights` and `veins`.

Board C pairs a warm no-op with a single body edit in each of five portable programs.
The first table in `compile_speed.md` sums compiler phases for each build. It shows
a report count for duplicate measurements. A warm executable restore can record only
`artifact_hit`. The table excludes time the CLI spends outside the compiler phases.

Each probe builds the extracted source once in the shared cache. A fixed-width comment
identifies this run so an earlier sweep cannot supply the edited executable. The comment
stays the same across all three builds. A failed build, a missing or ambiguous edit, or
an unexpected edit kind leaves the pair out and names the problem in the sweep report.

`compile_speed.md` and `compile_speed.json` rank elapsed costs. Add only top-level phases
to recover the compile time. Rows such as `check/bodies` break down a phase. Queue time
is part of elapsed time. Worker time sums work that can run concurrently. A zero is a
measurement, and a dash or JSON null marks a missing measurement. The `report-phases_*.json`
files also keep stages with only worker time.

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

## Admitting a workload

Add one JSON object with its own `id`, `state`, `rank`, owner, peer and measurement
details to `tools/perf/mine/candidates/<id>.json`. The queue schema and selection rules
live in `tools/perf/mine/candidate-policy.json`. To admit the candidate, set its
`state` to `admitted`, set `workload` to the live workload ID and add the matching
`tools/perf/mine/portfolio/<slug>.hdata` record. A portable Hirsel package must
declare a source with a real `@test` function.

Each directory is the complete set of entries. Both loaders sort by filename stem
and reject files whose ID differs from that stem. Candidate IDs and workload IDs
can differ, including in their choice of underscores or hyphens.

Forecast-only candidates do not count as measured coverage. `parquet_hybrid_pages`
remains a page-only row under `parquet`.
