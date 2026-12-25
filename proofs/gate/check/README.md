# proofs/gate/check

The TLC and Lean proof checker, in Hirsel. The Store, Runner, Fleet, Places and compiler reuse model checks, the Fleet Veil proofs and the CoreIR and checked-IR Lean proofs all run here:

```text
store  [--module M] [--workers N] [--deep] [--save-traces] [--trace F | --trace-from-tests R] [--trace-only] [--list]
runner [--module M] [--workers N] [--trace F | --trace-from-tests R] [--trace-only] [--list]
fleet  [--module M] [--workers N] [--trace-from-tests R] [--trace-only] [--list]
places [--module M] [--workers N] [--list]
compiler-reuse [--module M] [--workers N] [--list]
lean   [--module M] [--list]
lean   core-ir | checked-ir | evidence
lean   produce --base SHA --candidate SHA
lean   admission --base SHA --candidate SHA
```

A run selects one area. `--list` prints every check as `check<TAB>module<TAB>name` and runs none. `--module M` runs only that module's checks; a module is one cell of the `proofs-tla` matrix that `proofs/gate` plans. The last line is `== all checks passed` or `== FAILED: ...`. The checker refuses a flag its area or Lean check does not list here before it builds or runs anything.

## Pinned tools

`host.hirsel` pins each external tool, and the checker refuses any other bytes or revision:

- `tla2tools-1.8.0.jar` and `CommunityModules-deps.jar`, by sha256, from a tools directory.
- Veil, by commit (`VEIL_REV`), in the `veil` policy dir.

`.github/workflows/formal-proofs.yml` fetches the jars and clones Veil. A local run uses the same two jars in a directory of your choice, for example `~/.local/opt/fleet-formal`.

## Running it locally

The checker launches only the programs an Exec policy approves: `java` for TLC, and `lake` and `git` for Lean and Veil. Each profile names the program's resolved image. It runs in the checkout (`repo`) or the Veil checkout (`veil`), and both directories must exist.

A served `hirsel run` reads grants only under its working directory. So run it from the checkout root, and keep the policy and a link to the jar directory under `target/`:

```bash
proofs_check() {
    local tools=${FORMAL_TOOLS:-$HOME/.local/opt/fleet-formal} veil=${VEIL_DIR:-$PWD/target/proofs-gate/veil}
    local names=() tool image
    mkdir -p target/proofs-gate "$veil"
    ln -sfn "$tools" target/proofs-gate/tools
    {
        echo 'exec_v1.Policy(profiles: ['
        for tool in java lake git; do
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

## Fresh Store, Runner and Fleet traces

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

## Compiled evidence tests

`lean evidence` extends the local checked-IR build with an end-to-end test
for every registered claim. Give it the resident standalone compiler's
`evidence.json` and independently placed `image` under each claim name
in the second directory grant. Keep the exact bytes from each request.
For the registered compiler and Store claims the input tree is

```text
inputs/liveness.bitmap/{evidence.json,image}
inputs/member.power_of_two/{evidence.json,image}
inputs/store.sequence_successor/{evidence.json,image}
```

Use the `lake` profile above and pin the trusted offline verifier as
`recheck` with the same `repo` directory. Install its pinned shared base
and checker as described below. The test can run outside Git with just
the checker package, `proofs/checked-ir`, the `verify.json` files from
`compiler/hirsel-compiler` and `core/programs/store`, the three input pairs
and the installed tools.

```bash
hirsel run proofs/gate/check --frozen --grant Stdout --grant Stderr --grant Tasks \
  --grant 'Exec=policy.hdata lake,recheck' --dir . --grant ReadOnlyDir=inputs -- \
  --root "$PWD" --tools "$PWD/inputs" lean evidence
```

The test builds the contract against its own evidence, checks the exact
shared export prefix and stages only the compressed proof suffix. It
requires a verified theorem on the original image, then twice rejects a
same-length image with one changed byte and a missing evidence file. It
rechecks the original pair after restoring the scratch file. A missing checker
cannot satisfy these assertions. Generated guard variants exercise the
checked evaluator separately and never enter a submitted proof bundle.

### What passed at 65 names?

Run `lean evidence` above. The [bitmap example](evidence.hirsel) prints each
diagnostic as a line and a `hirsel.verify.explain.v1` document from the same
assessment. For the small controls alone, run
`hirsel test proofs/gate/check --all --filter bitmap_boundaries --rerun -j 2`.

The [claim](../../../compiler/hirsel-compiler/verify.json) covers
[`words_for` and `tail_mask`](../../../compiler/hirsel-compiler/liveness.hirsel).
The [rule](../../checked-ir/CheckedIR/TypedClaim.lean) requires the mask's
second argument to be the minimum word count for the first, with at least
one word even for zero names. Passing an arbitrary row length falls outside
that guarantee.

* **Concrete run.** The [native law](../../../compiler/hirsel-compiler/tests/evidence_laws.hirsel)
  calls both functions at 0, 64 and 65 names. Run it with
  `hirsel test compiler/hirsel-compiler --libraries core --all --grant Fs --exact local/hirsel_compiler@0/laws/bitmap_row_boundary --rerun -j 2`.
  At 65 it gets two words and a last-word mask of 1. The separate scalar
  replay agrees on those values. Matching every sampled input still leaves
  the universal claim inconclusive.
* **Search.** Start at 63 and add a name up to 65. Depth 2 leaves 65
  unexpanded. The depth budget ran out. Depth 3 closes the same graph with
  empty coverage for three words. Both are inconclusive for the full claim,
  for different reasons. A cyclic scalar fixture instead yields `unsupported`.
* **Counterexample.** The one-word fixture agrees through 64, then returns
  1 at 65 where 2 is required. This refutes the fixture alone. Neither
  negative fixture enters the proof.

Inspect the exact image and proof left by the gate with the installed verifier.

```bash
d=target/proofs-gate/work/checked-ir/hirsel.claim.liveness.bitmap.v2
hirsel verify --recheck "$d" --only liveness.bitmap --image "$d/image" --explain --json
```

`provenance` checks the binding to the separately supplied image. Compare
the image SHA-256 in `checked_dependencies` with `sha256sum "$d/image"`.
`CheckedIR.fileProof` covers `termination`, `words_for_spec`, `tail_mask_spec`
and `liveness_bitmap_composed` together. The rows share the placement and
direct x86-64 code generation assumptions and the Lean kernel policy
(`propext`, `Classical.choice`, `Quot.sound`). Repeated dependencies describe
the combined check. With `facts_used` null, the checker attributes no minimal
set of facts to any individual row.

## Producing a candidate

Run the protected gate from a trusted checkout on Linux. Use a launcher
staged with its Exec shell and helper. Supply the Git and verifier profiles
described below and a `builder` profile pinning `bwrap` in `repo`. Put the
accepted Lean installation at `target/proof-tools/lean`. Start with a
private tools directory containing the two pinned copies of Doppio and
the trusted verifier with its toolchain. Leave `images` and `proofs` absent.
The installed data reader requires mode 0644 or 0400 for the shared bases.
Exec requires non-writable user-owned binaries. For a user installation
of Lean, stage its comparator as `target/proof-tools/bin/lean` with mode
0500 and make its trusted libraries available at `target/proof-tools/lib`.
Pin that executable in the `lean` profile. Keep the toolchain and policy
unchanged through both commands.

```bash
umask 022
hirsel run proofs/gate/check --grant Stdout --grant Stderr --grant Tasks \
  --grant "Exec=target/producer-exec.hdata git,builder,recheck" \
  --dir . --dir target/proof-tools -- --root "$PWD" --tools "$PWD/target/proof-tools" \
  lean produce --base "$base" --candidate "$head"
```

The producer reads regular blobs at the exact commits and discovers every
verified package `<pkg>/verify.json` referenced by `proofs/checked-ir/contracts.json`.
For `compiler/hirsel-compiler`, the protected
`hirsel verify --build-compiler COMPILER_DIR --out NEW_DIR` builds an
ordinary compiler image in memory and requires byte equality across every
installed compiler claim on the same sources. For any other registered
workspace package (such as `core/programs/store`),
`hirsel verify --build-package PKG_DIR --out NEW_DIR` captures the workspace
package (plus `core/vendor` and the pinned `tasks-shell` when required),
builds one standalone image in memory across all installed selectors for that
package, verifies provenance and TOCTOU source stability, and projects one
`<claim-id>.json` per installed claim bound to that placed image. Both write
`image` and `<claim-id>.json` and print the image's SHA-256. Neither runs
the candidate image.

Each Lean project runs in a separate sandbox with private scratch space,
the trusted Lake configuration, read-only system and Lean tools and no
network. The gate checks export prefixes against both registries, stages
the shared bases and rechecks every proof against the ordinary image
before publishing separate images and proof pairs. Discard the staging
directory on any error. Protect the completed tools tree against writes
before admission. Use a fresh checkout for the gate if the candidate
could change any files in it.

```bash
hirsel run proofs/gate/check --grant Stdout --grant Stderr --grant Tasks \
  --grant "Exec=target/producer-exec.hdata git,lean,checker,recheck" \
  --dir . --grant ReadOnlyDir=target/proof-tools -- --root "$PWD" --tools "$PWD/target/proof-tools" \
  lean admission --base "$base" --candidate "$head"
```

## Protected admission

`lean checked-ir` rebuilds the local project and checks its pins. Only
`lean admission` compares two commits and rechecks every candidate claim.
Run it from the trusted gate checkout, with private scratch space. Neither
revision supplies executable gate code, Lake configuration or a Lean module.

The lander supplies both full commit IDs and the following pinned Exec profiles.

- `git` has a `target` directory whose `refs/heads/main` is the accepted tip,
  and a `candidate` directory whose HEAD is the proposed commit. Use trusted
  Git configuration. The gate checks both refs before and after the run.
  Update the target only if its previous value still equals the accepted tip.
  If it moved, start admission again against the new tip.
- `lean` runs the protected comparator with the accepted Lean toolchain in
  `repo`. Keep its import path under the same protection.
- `checker` is the accepted `bin/doppio` under the read-only tools grant.
- `recheck` is the trusted offline verifier at `<candidate>/hirsel` in that
  grant. Stage it from protected verifier sources with the exact candidate
  contract table and accepted checker. Its installed base must be the same
  file checked below. Never select a candidate-supplied executable.

Under the read-only tools grant, provide the following inputs.

```text
bin/doppio
<each-commit>/toolchain/verify/checked-ir/base.zst
<candidate>/hirsel
<candidate>/toolchain/libexec/hirsel/doppio
<candidate>/images/<claim-id>
<candidate>/proofs/<claim-id>/evidence.json
<candidate>/proofs/<claim-id>/proof.zst
<candidate>/proofs/<claim-id>/preservation.ndjson    (optional)
```

Admission rebuilds the registered packages from committed sources and
compares both the image and the evidence byte for byte before rechecking
the proof. Both base exports must match the protected TypedClaim size and
SHA-256, with the exact checker, toolchain and three allowed axioms.
A certificate is a self-contained Lean export checked as data.
It defines `Preservation.before` and `Preservation.after` as exact copies
or aliases of the respective predicates, including their dependencies.
It proves `Preservation.preserves : ∀ b : CheckedIR.EvidenceBundle, after b → before b`.
The gate reports the theorem and its reachable axioms. If it cannot bind
both definitions independently, the change requires review.

Exit 0 requires preservation and successful recheck. Exit 1 reports
`REVIEW` or `PROOF FAILED` separately. Review the exact commit pair through
the landing review process. Approval cannot override a failed proof.
Exit 2 reports invalid inputs, checker refusals or execution errors. A local build, a list
of selected claims or a previous recheck cannot confer admission.

### Executable properties

The same `lean produce` and `lean admission` commands enumerate the committed
`<package>/verify.json` files on both sides. Packages in `contracts.json`
keep their existing Lean claims. For other packages the accepted commit must
already contain a nonempty `hirsel.verify.properties.v1` manifest whose
`package` is the repository-relative package directory. Adding or removing
a package or changing a requirement needs recipient review. There is no
claim filter. The comparison covers every field, including the subject
signature, full input domain, assumptions, predicate and expected outcome.

The protected compiler builds the candidate with `verify --build-package`.
It requires the placed evidence request to leave the ordinary image unchanged.
The gate separately runs `verify --compile-rule` on the **accepted** package.
The candidate's rule evidence must match those bytes and the single-property
binding must match both the accepted requirement and the independently
computed rule digest.

For each property the producer elaborates the generated contract against the
accepted Lean sources in an isolated project. It stages `property.json` and
`rule.json` alongside `evidence.json` and `proof.zst` in the claim directory.
The admission profile for `recheck` must allow `--build-package`,
`--compile-rule` and `--recheck` in the protected checkout. Admission rebuilds
from the exact commits, checks all three JSON files and the independent image,
then passes the fresh inputs and submitted proof suffix to
`verify --recheck --property … --rule …`. Even an equivalent implementation
edit needs a successful kernel check of `CheckedIR.propertyProof` for the
current evidence. A passing test run or a bounded replay cannot supply it.

### Held-out proof repair benchmark

The v1 corpus in `repair_corpus.hirsel` edits the compiler bitmap and the
billing CLI. Each family has one equivalent edit, one wrong answer, one
deadline control and one loop outside the scalar fragment. Keep these out
of training, examples and search tuning. A changed cohort needs a new
version. The approved requirements stay fixed across all treatments.

Use the protected producer profiles above with `repo` pointing to the
trusted checkout at the measured revision. The tool directory must contain
the pinned Lean installation. Use a fresh private measurement directory
for every run. Only the controller writes measurements.

The bitmap claim uses its registered Lean theorem in every arm. Billing
uses `verify --maintain` with the independently compiled recipient rule.
The baseline requests `--strategy baseline`, automatic repair requests
`--strategy auto`, and explicit replay adds `--suggestion` to auto.
Provide a recorded `hirsel.verify.suggestion.v1` document under the read-only
tools grant at `<revision>/<billing-edit>/suggestion.json` for each Billing edit.
Use the image, subject and rule digests in the baseline's maintenance context
to bind a previously recorded proof script. Never tune the script on this
corpus. The CLI checks for counterexamples and unsupported IR before it
considers a suggestion.

For the separate controls, supply `<revision>/stale.json` from another
image of the same claim and `<revision>/forbidden.json` with a `sorry`
tactic. Both must exit 2 with the specific refusal and leave no plan.
The same control run requires an inconclusive plan with bound remaining
obligations and actual Lean heartbeat exhaustion at 1,000 steps. These
checks run outside the timed cohort.

```bash
set -eu
rev=$(git rev-parse HEAD)
run=$(mktemp -d target/repair.XXXXXXXX)
policy="target/producer-exec.hdata git,builder,recheck"
hirsel build proofs/gate/check --frozen --entry local/proofs_check@0/main/repair_benchmark \
  --grant Stdout --grant Stderr --grant Tasks --grant Clock --grant "Exec=$policy" \
  --dir . --grant ReadOnlyDir=target/proof-tools -o "$run/trial"
mkdir -p "$run/$rev/suggestion_controls"
"$run/trial" "--hirsel-exec=$policy" "$PWD" "$PWD/target/proof-tools" \
  "$rev" billing.refund suggestion_controls >"$run/$rev/suggestion_controls/billing.refund.out"
for arm in baseline_reprove bounded_auto_repair explicit_suggestion_replay; do
  mkdir "$run/$rev/$arm"
  for edit in bitmap.offset bitmap.boundary bitmap.limit bitmap.loop \
              billing.refund billing.equality billing.limit billing.loop
  do
    f="$run/$rev/$arm/$edit"
    start=$(date +%s%N)
    /usr/bin/time -f %M -o "$f.rss" "$run/trial" "--hirsel-exec=$policy" \
      "$PWD" "$PWD/target/proof-tools" "$rev" "$edit" "$arm" >"$f.out" 2>"$f.err"
    echo "$(($(date +%s%N) - start))" >"$f.wall"
    if test "$arm" = explicit_suggestion_replay; then
      cp "target/proof-tools/$rev/$edit.manual" "$f.manual"
    fi
  done
done
hirsel build tools/perf/cli --package-store core/vendor --frozen --entry local/perf_cli@1/proof_repair/main \
  --grant "ReadOnlyDir=$run" --grant Stdout --grant Stderr -o "$run/report"
"$run/report" "$rev"
```

Only a fresh kernel recheck solves a case. Matching samples never do.
The deadline controls impose 1 ms on the isolated Lake build and require
exit 124. A tactic exhausting its bound on an equivalent edit is an
unsolved valid case. A wrong answer requires an observed mismatch.
Inspect stderr for witnesses and tactic diagnostics. A successful trial
exit means the outcome was measured. It confers no admission.

The gate builds the staged contract in isolation and sends its proof suffix
to the pinned offline checker against the original inputs. A staged plan
alone always remains inconclusive. Record the actual manual intervention
count in each replay edit's `<revision>/<edit>.manual` file, including zero
for unattended replay. This measures recorded suggestions only. The report
requires all three arms and the controls. It rejects partial cohorts,
unmatched evidence or rule digests, wrong methods and every false acceptance.
The report sums trial wall time and bounded evidence replay time,
takes maximum process RSS and counts gained and lost solves against baseline.

### Explain a claim offline

The staged verifier and the admission gate read the same complete package
and contract registries before selecting a claim. Only admission compares
the candidate with the protected base. To inspect one candidate offline,
run either command from the directory containing the evidence and image.

```bash
hirsel verify --recheck proof --only liveness.bitmap --image image --explain
hirsel verify --evidence proof/evidence.json --only liveness.bitmap --image image --explain
```

The first command checks the proof with the installed base and kernel.
Without `--explain`, `--json` returns the compact admission reply.
The second command is for a resident build that has no proof yet. It
checks the body digests and image placement, then replays a bounded
unsigned scalar subset of the IR at the witness inputs. It never runs
the image. It exits 1 for a replayed mismatch, 2 for invalid input, and
3 for unsupported or inconclusive replay. It cannot grant admission.

Both explanations use the same `hirsel.verify.explain.v1` object returned
by `explain` in the verification library. Each row names an obligation
and its subjects, reports the combined goal when bound, and separates
checked dependencies and assumptions from facts used by the proof.
A null field means the verifier lacks that information. A returned
value carries its producing instruction's source site when available.
Matching samples remain observations. Only a kernel-checked theorem
establishes its combined goal. Neither a failed tactic nor a refused
proof identifies a failing conjunct.

### Run the comparison tests

From the repository root with the pinned Lean toolchain installed and the pinned Doppio on
`PATH`, run

```bash
set -eu
gate="$PWD/proofs/gate/check"
work=$(mktemp -d)
cd proofs/checked-ir
bin=$(lean --print-prefix)/bin
lake --no-cache --wfail build CheckedIR.PreservationTests
roots=$(jq -r '.consumers.lean4.base.roots[]' contracts.json)
lake env leanexport CheckedIR.TypedClaim -- $roots > "$work/base"
lake env leanexport CheckedIR.PreservationTests -- Preservation.preserves \
    Preservation.reversed Preservation.reflexive Preservation.proofEdit \
    Preservation.weakened CheckedIR.PowerOfTwoTyped $roots > "$work/fixture"
doppio "$work/base"
doppio "$work/fixture"
cd "$gate"
"$bin/lean" -o "$work/Preservation.olean" Preservation.lean
cd "$work"
LEAN_PATH="$work" "$bin/lean" "$gate/PreservationTests.lean"
```

For a proof-only change, use the generated power-of-two evidence project.
Build and export `CheckedIR.PowerOfTwoProofTests` separately in place of
`CheckedIR.PowerOfTwoContract`, retaining the shared roots followed by
`CheckedIR.powerOfTwoProof`. Verify the prefix, compress the new suffix as
`proof.zst` and run the offline recheck with the original evidence and image.
