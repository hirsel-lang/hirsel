# Optimization coverage

Run `hirsel-discover` in the same state directory that receives live measurements.
The version 1 [coverage ledger](coverage.hirsel) is the `coverage` member of
`opportunities.json`. Its publication and the Markdown report use the existing
discovery path. No upstream compiler, test runner or external tool is invoked.
Only paths, hashes and concept descriptions come from upstream.

## Supplying cases and evidence

Copy the [family mappings](families/) and [case files](cases/) to the state
directory. All input paths below are relative to that directory.

| Input | Meaning |
| --- | --- |
| `families/*.json` | Each [mapping](families/short-loop-early-exit.json) binds a repository, pinned revision, SHA-256 of raw blob bytes and family ID to a mechanism, independent Hirsel law and workload. The Git object ID is separate. |
| `summary.json` and `inventory.tsv` | Optional snapshot. Supply both together. The summary gives `source`, `revision` and `total`. Tab-separated columns are `path`, `blob`, `tree`, `directory_hint`, `coverage`. Only exact path and Git object matches count. Discovery reuses the saved projection when the snapshot, content digest and mapped paths agree. Hints never establish a verdict. |
| `generated/<family>/<slug>.hdata` and `cases/<family>/<slug>.hdata` | Generated input and saved reduction in the [Compiler Core format](witness_consumer.hirsel), rooted at `mine_v1.MiningCase`. Either can stand alone. A reduction must preserve generation identity, semantics, role, mechanism, upstream pin, result or trap and effect digest. Both files contribute to the digest when present. |
| `compiler-kit/record.json` and `compiler-kit/revision` | Stage the measured kit's current record and revision on each refresh. The digest and the revision both participate in matching. |
| `compiler-flags.json` | Ordered array of argument arrays, one per compiler arm. For variants, record the exact Hirsel, GCC, Clang and disabled-pass flags in arm order. Discovery hashes the typed JSON encoding. |
| `coverage-receipts/<family>/<slug>.json` | One [CoverageReceipt](coverage.hirsel) per measured case. Bind the fingerprint when measuring. Replacing just this file updates one case. |
| `ablations.json` | The [variants](../variants/README.md) output array. The receipt's optional `peer` holds its relative `path` and file `sha256`. The [shared reader and producer](../model/ablation.hirsel) check the raw samples, opt records, one-change flags, parity and hot code. |

An initial discovery pass emits each mapped case's current `fingerprint` and
`receipt_path`. Bind the fingerprint to the measurement before running it.
A differing pin, kit, case or flag list invalidates the verdict and removes
the old deltas and queue entry. A missing pin leaves the witness visible
as `Unknown`. Unmapped paths in the snapshot provide no coverage evidence.

Record `observation` as `Active`, `Subset`, `Absent`, `Unobserved` or
`{"Excluded":"semantic reason"}`. Use the Hirsel mechanism observation
independently of any peer speedup. Report the actual `observed` outcome
as `{"Ok":190}` or `{"Trap":"Overflow"}`, together with any effect digest.
For the paired vein seeds, the replay seed is the iteration argument.
The peer must match that argument, the exact source pair, oracle, kit and
flags. A control never contributes a positive verdict.

## Mining and replaying cases

The [differential driver](differential/main.hirsel) compares builds with the
[reference meaning](../programs/meaning.hirsel). Six seeds in each eight compare
Hirsel, Clang, GCC and Rust. The other two compare equivalent Hirsel trees. One
reuses a map lookup and the other moves a list at its last use. The driver
checks both release builds against the same answer and effects, then counts
user instructions twice each in alternating order with Linux `perf stat`.
A finding requires the lower count of the slower build to exceed the higher
count of the faster build by more than 10%. The shrinker rebuilds the rewrite
and checks its meaning after every edit. Both sources are saved as `mine_v1`
cases. Run the driver from a scratch directory holding `cases/`.

```sh
"$HIRSEL" build tools/perf/discovery/differential --release --grant Exec=host -o DIR/differential
cd DIR
./differential "$HIRSEL" "$(command -v rustc)" mine 0 48
./differential "$HIRSEL" "$(command -v rustc)" replay bounds_slices arith_overflow
./differential "$HIRSEL" "$(command -v rustc)" ingest memory.jsonl
```

`probe SEED` compares one generated program and prints the result as JSON, with
the shrunk program when it finds something. `recheck PROGRAM.json` compares a
saved program again. [`mine programs`](../README.md#generated-programs) runs both
and writes speed shapes to `discovery-inputs/programs.jsonl`.

`mine` reports disagreements, instruction gaps and trapping guards that Clang
removes and Hirsel still branches on. It then [reduces](../programs/shrink.hirsel) the program
while its answer, effects and finding hold. For a guard it also emits a control
whose guard must stay. A kept guard is a lead, not a measured gain, so its status is Unknown.

`ingest` accepts a scout's `cases.jsonl`. A row holds a fragment and a prose control,
so [swarm.hirsel](swarm.hirsel) supplies the rest of both programs and their answers.
It lists any row it has no program for as deferred.

## Reading the result

Join `coverage.mechanism_queue[].case_ids` to `coverage.ledger[].case_id`.
Each ledger row names its witness and carries the measured `sites` with
consumer, function, line, owner and live status. Regressions rank first,
then live runtime impact, best peer runtime saving and distinct consumer count.
Positive deltas mean savings. For peer rows the delta is disabled minus enabled.
A runtime win can incur compile or size costs. Check `compile_resolved` before
using compile time. Unresolved comparisons supply no measured benefit.

Only `measured_savings` from live sites with verified Hirsel evidence
contribute to `actual_savings`, once per mechanism, consumer, function and
line. Case deltas and peer effects stay separate. Mechanism counts deduplicate
by tag within each state. `activity` reports inventory refreshes this pass,
current case runs and ablation attempts, and saved reductions present.
These counts do not enter the ranking or savings totals.
