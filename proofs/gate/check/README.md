# proofs/gate/check

The TLC and Lean proof checker, in Hirsel. The Store, Runner, Fleet, Places and compiler reuse model checks, the Fleet Veil proofs and the CoreIR and checked-IR Lean proofs all run here:

```text
store  [--module M] [--workers N] [--deep] [--save-traces] [--trace F | --trace-from-tests R] [--trace-only] [--list]
runner [--module M] [--workers N] [--trace F | --trace-from-tests R] [--trace-only] [--list]
fleet  [--module M] [--workers N] [--trace-from-tests R] [--trace-only] [--list]
places [--module M] [--workers N] [--list]
compiler-reuse [--module M] [--workers N] [--list]
lean   [--module M] [--list]
lean   core-ir | checked-ir
```

A run selects one area. `--list` prints every check as `check<TAB>module<TAB>name` and runs none. `--module M` runs only that module's checks; a module is one cell of the `proofs-tla` matrix that `proofs/gate` plans. The last line is `== all checks passed` or `== FAILED: ...`. The checker refuses a flag its area or Lean check does not list here before it builds or runs anything.

## Pinned tools

`host.hirsel` pins each external tool, and the checker refuses any other bytes or revision:

- `stla` (sTLA+ v1.14.0) and `CommunityModules-deps.jar`, by sha256, from a tools directory.
- Veil, by commit (`VEIL_REV`), in the `veil` policy dir.

`.github/workflows/formal-proofs.yml` fetches `stla` and `CommunityModules-deps.jar` and clones Veil. A local run uses the same two files in a directory of your choice, for example `~/.local/opt/fleet-formal`.

## Running it locally

The checker launches only the programs an Exec policy approves: `stla` for TLA+ models, and `lake` and `git` for Lean and Veil. Each profile names the program's resolved image. It runs in the checkout (`repo`) or the Veil checkout (`veil`), and both directories must exist.

A served `hirsel run` reads grants only under its working directory. So run it from the checkout root, and keep the policy and a link to the tools directory under `target/`:

```bash
proofs_check() {
    local tools=${FORMAL_TOOLS:-$HOME/.local/opt/fleet-formal} veil=${VEIL_DIR:-$PWD/target/proofs-gate/veil}
    local names=() tool image
    mkdir -p target/proofs-gate "$veil"
    ln -sfn "$tools" target/proofs-gate/tools
    {
        echo 'exec_v1.Policy(profiles: ['
        if [[ -f "$tools/stla" ]]; then
            chmod 555 "$tools/stla" || return 1
            image=$(realpath "$tools/stla")
            echo "    (\"stla\", Profile(image: \"$image\", argv0: \"stla\", args: [[Rest]], env: [(\"PATH\", Fixed(\"$HOME/.elan/bin:/usr/bin:/bin\")), (\"HOME\", Fixed(\"$HOME\")), (\"TRACE_FILE\", Caller), (\"LEAN_PATH\", Caller), (\"LEAN_NUM_THREADS\", Caller)], dirs: [(\"repo\", \"$PWD\"), (\"veil\", \"$veil\")])),"
            names+=(stla)
        fi
        for tool in lake git; do
            image=$(realpath "$(command -v "$tool")" 2>/dev/null) || continue
            if [[ $tool == lake ]]; then
                install -m 555 "$image" target/proofs-gate/lake || return 1
                image="$PWD/target/proofs-gate/lake"
            fi
            echo "    (\"$tool\", Profile(image: \"$image\", argv0: \"$tool\", args: [[Rest]], env: [(\"PATH\", Fixed(\"$HOME/.elan/bin:/usr/bin:/bin\")), (\"HOME\", Fixed(\"$HOME\")), (\"TRACE_FILE\", Caller), (\"LEAN_PATH\", Caller), (\"LEAN_NUM_THREADS\", Caller)], dirs: [(\"repo\", \"$PWD\"), (\"veil\", \"$veil\")])),"
            names+=("$tool")
        done
        local hirsel_bin=${HIRSEL:-$(command -v hirsel)}
        if [[ -n "$hirsel_bin" && -x "$hirsel_bin" ]]; then
            echo "    (\"hirsel\", Profile(image: \"$(realpath "$hirsel_bin")\", argv0: \"hirsel\", args: [[Rest]], env: [(\"PATH\", Fixed(\"/usr/bin:/bin\")), (\"HOME\", Fixed(\"$HOME\"))], dirs: [(\"repo\", \"$PWD\")])),"
            names+=(hirsel)
        fi
        echo '])'
    } > target/proofs-gate/exec.hdata
    hirsel run proofs/gate/check --grant Stdout --grant Stderr --grant Tasks \
        --grant "Exec=target/proofs-gate/exec.hdata $(IFS=,; echo "${names[*]}")" \
        --dir . --dir target/proofs-gate/tools -- --root "$PWD" --tools "$tools" "$@"
}

proofs_check runner --list
proofs_check fleet --module FleetCredits
VEIL_DIR=/tmp/ref-veil proofs_check fleet --module FleetCapacity
proofs_check store --module StoreCatchUp
proofs_check lean core-ir
```

`hirsel test proofs/gate/check --all -j 2` runs the checker's laws.

## Fresh Store, Runner, Fleet and compiler traces

Run these commands from the checkout root with the helper above. Give each
run an empty directory under `target` and stop on the first failure. Keep the
report and its adjacent `.outputs` directory together in the same checkout.
Run the checks sequentially because each area shares a scratch directory.

```bash
set -e
export HIRSEL_MAX_JOBS=2
mkdir -p target/proofs-gate
run=$(mktemp -d target/proofs-gate/traces.XXXXXXXX)
common=(--package-store core/vendor --frozen --all -j 2 --grant Tasks --grant Stdout
        --grant Clock --grant Random --grant Telemetry --test-timeout 300 --json)
hirsel test core/programs/store "${common[@]}" --grant Fs \
    --exact store@1/store/test_store_retention_trace \
    --exact store@1/store/test_store_fork_retention_trace \
    --exact store@1/store/test_store_catchup_trace \
    --test-outputs "$run/store.json.outputs" >"$run/store.json"
proofs_check store --module StoreRetention --trace-only --workers 2 --trace-from-tests "$run/store.json"
proofs_check store --module StoreForkJournal --trace-only --workers 2 --trace-from-tests "$run/store.json"
proofs_check store --module StoreCatchUp --trace-only --workers 2 --trace-from-tests "$run/store.json"

hirsel test core/programs/runner "${common[@]}" \
    --exact runner@1/runner/test_runner_gate_trace \
    --test-outputs "$run/runner.json.outputs" >"$run/runner.json"
proofs_check runner --module RunnerGate --trace-only --workers 2 --trace-from-tests "$run/runner.json"

hirsel test core/programs/fleet "${common[@]}" \
    $(printf -- '--exact hirsel.ai/fleet@1/laws/proof_trace_%s ' credits control topology admission evidence issuer) \
    --test-outputs "$run/fleet.json.outputs" >"$run/fleet.json"
proofs_check fleet --trace-only --workers 2 --trace-from-tests "$run/fleet.json"

hirsel test compiler/hirsel-compiler "${common[@]}" \
    --exact local/hirsel_compiler@0/laws/proof_trace_plan \
    --test-outputs "$run/plan.json.outputs" >"$run/plan.json"
proofs_check compiler-reuse --module CompilerPlan --trace-only --trace-from-tests "$run/plan.json"
```

The checker requires a complete successful v2 report with zero cached, failed,
timed out or skipped tests. Each requested selector must have one executed row
and its stdout must match the raw file written by `--test-outputs`.
StoreRetention requires both the retention and fork selectors in one report.
The retention, fork and catch-up schedules also match their committed traces byte for byte.
RunnerGate requires both recoveries and checks for all gate witnesses by the
first reopen. TLC checks every row, including the suffix whose timings vary.
Both paths run their negative controls.

The StoreRetention and RunnerGate commands also run the additional selectors
listed as `fresh/LAW` by `--list`. Each uses the policy's `hirsel` program once
to capture the area's batch under the checker scratch directory. A caller
that already included any of those selectors in its report must include the
whole batch. Include `--grant Net` when recording the second-start,
janitor and stream park laws, which use the stream service’s loopback grants.
To replay just one of the additional models, use
`--module M --trace-only --trace-from-tests R` with its selector in R. The checker requires
a complete replay and a violation of `TraceOK` at the step observing the edit.

The live batches cover all 23 Store models and all six Runner models.
`StoreHorizon` offers one retained MANIFEST under two reclaim kinds, then
checks an early erase, a backdated retirement and the first legal sweep.
`StoreHeadClaim` reads HEAD independently across two opens and tests the
old writer's fresh read. `StoreBucketResidency` follows a Cold pack through
demotion, MARK eviction, a follower's `Reclaimed` result, recovery, unpin
and promotion. `StoreInPlace` observes dirty image charges and values on
both sides of a snapshot across fixed-width updates.

`StoreBucketCheckpoint` reads HEAD and MARK across two cuts and checks
the retained identity and advancing floor. Its standalone matrix cell uses
the wrapper's bounded publication and observation schedule because the
shared module only defines actions. `StoreBucketFollower` warms a Tiered
capture, reads it across demotion and checks expiry after promotion while
a writer snapshot still reads the pack. `StoreFollowerCapture` checks a
Directory reader's generation witness on a warm hit without polling.

`StoreDirectPack` reopens a journal-only blob and checks that the next
checkpoint adopts its pack. `StoreRestore` checks a Directory restore,
a power cut and a retry of the same attempt. `StoreSecondStart` reads
the sealed tail at takeover and recovers both writers' acknowledged rows
after a cut.

`StoreCapture` reopens a stamped backup after the writer commits and
cuts under the lease. `StoreErase` follows a refused early finish, the
recorded erase gate and a janitor sweep of a late receipt. `StoreHold`
drains a publication export after both references to shared content
have been released. `StoreJanitor` checks the stream low-water mark
and batch deletion across settlement. `StoreSequence` deletes the last
issued key before conversion and checks the counter after reopen and
a stale write. `StoreStreamPark` checks an unchanged head on wake and
recovery of both acknowledged rows after close. `StoreCatchUp` defines
its trace specification in the model itself.

`RunnerRelay` joins two equal attempts, posts one position and delivers
both replies. `WicketClose` checks the ordered FIN and slot reuse sequence
on Runner's HTTP/2 engines. Request END_STREAM maps to FIN, handler release
to Retire and receipt of the final response to Hear. This projection covers
the common close protocol only. The standalone Wicket multiplexer and its
STOP and RESET paths are outside this Runner test.

The last row of each of these traces (except StoreCatchUp) holds
`total`, the number of rows. TLC alone accepts many of these traces after a row is removed,
because it reads the gap as a step nobody observed. So the checker first refuses a trace
whose `total` is missing or wrong. Each run also alters its own input once, and TLC must
refuse the altered row:

| Module | Altered row |
|---|---|
| `StoreRetention` | a pack file removed before the Snapshot that leases it drops |
| `StoreForkJournal` | the first reopen after the fork, without the child |
| `StoreCommitPath` | reopen loses the last acknowledged commit |
| `StoreSnapshot` | the held root reads the replacement byte |
| `StorePurge` | a verified purge leaves the deleted value on disk |
| `StoreDirectReplay` | a replayed page aliases the direct blob stamp |
| `StoreHorizon` | a retained MANIFEST survives the completed sweep |
| `StoreHeadClaim` | the old holder answers a fresh read without a fence |
| `StoreBucketResidency` | the replacement Cold root belongs to an unlisted pack |
| `StoreInPlace` | the sealed snapshot reads the second update |
| `StoreBucketCheckpoint` | the first checkpoint survives two cuts |
| `StoreBucketFollower` | a warm follower returns a value after expiry |
| `StoreDirectPack` | the installed checkpoint omits the journal pack |
| `StoreFollowerCapture` | a warm read reports the old generation |
| `StoreRestore` | a retry returns another child |
| `StoreSecondStart` | recovery loses the first writer's acknowledged row |
| `StoreCapture` | a post-lease commit appears in the backup |
| `StoreErase` | a late receipt survives the janitor sweep |
| `StoreHold` | an acquired export loses a member after release |
| `StoreJanitor` | the low-water mark passes a live batch |
| `StoreSequence` | a stale handle advances the counter |
| `StoreStreamPark` | recovery loses the row committed after wake |
| `RunnerRelay` | only one joined caller receives the answer |
| `WicketClose` | the sender still occupies a slot after retirement |
| `RunnerCredit` | the finished call still holds credit |
| `RunnerWindow` | the connection update is missing at half-window |
| `RunnerGate` | a release sent before the write that makes it durable |
| `RunnerCutGroup` | an install before the receiver has cut, or a stale clear that took effect |

`--trace FILE` runs the same checks on one file from any run of the trace test, for
example `proofs_check store --module StoreForkJournal --trace-only --trace FILE`. The
RunnerGate batch includes `runner@1/runner/cut_group_trace_green` for
RunnerCutGroup. Its three schedules can also be checked from
[a recorded and replayed run](../../runner/README.md#check-a-recorded-run).

The Fleet report must hold all six laws, even when `--module` replays one. Each
law prints a green and a red stream that differ in one planted state. TLC must
accept every green row and refuse the red stream at the planted row.
`proofs/fleet/README.md` lists the worlds and what they leave unchecked. `fleet
--list` names these checks as `fresh/LAW`, and the `fleet-fresh-traces` cell
runs them.

The report and raw stdout must be at least as recent as the package sources,
data and lockfiles. This check catches reuse across local edits. The v2 report
has no revision identifier, so CI must generate it in the job that consumes it.
Run every check on `core/programs/store/**` changes because RunnerGate and
Fleet use the Store. Run RunnerGate and Fleet on `core/programs/runner/**`
changes, and Fleet on changes to its other path dependencies. Include
`proofs/gate/check/**`, `proofs/store/**`, `proofs/runner/**` and
`proofs/fleet/**` for changes to the checker, models or fixtures.

