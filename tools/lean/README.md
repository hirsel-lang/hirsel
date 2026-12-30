# Lean proofs

The proofs here cover rules and functions of the production code. `hirsel prove --write` translates
a package's `@prove` rules, and the functions they call, to Lean
([`hirsel prove`](../../docs/spec/cli-tools.md)). A hand-written proof of a rule is in the
`.proofs.lean` file beside its source file.

Run the Lean proof suites through `proofs/gate/check` (see `proofs/gate/check/README.md`):

```sh
proofs_check lean --module Evolution
VEIL_DIR=/tmp/ref-veil proofs_check fleet --module FleetRefinement
```

The suites use the Lean and Lake version in `lean-toolchain`, the same as `proofs/core-ir`, and
`lakefile.toml` turns every warning into an error. `EvolutionStatements.lean` and
`FleetStatements.lean` restate the headline theorems and list the axioms they may use, so a
weakened or removed theorem fails the build.

The `lean-Evolution` cell of `formal-proofs.yml` builds `EvolutionProofs.lean` and
`EvolutionStatements.lean`, which need no translated code. The Fleet register and the Store live
head are the proofs over translated code. Their cells copy `lakefile.toml` and `lean-toolchain`
beside the output of `hirsel prove --write`, whose files are the `Hirsel` library.

## Fleet register

From the repository root, use a built Hirsel kit, the pinned Lean and Lake,
and a clean Veil checkout at `VEIL_REV` from `proofs/gate/check/host.hirsel`.
Lake fetches missing pinned dependencies. The checkout defaults to `VEIL_DIR`
or `.formal/veil`. No runtime archive is needed.

```sh
VEIL_DIR=/tmp/ref-veil proofs_check fleet --module FleetRefinement
```

The cell first checks the `REGISTER_ACTIONS_SHA256` guard pin. It then translates the two `@prove`
rules of [register_model.hirsel](../../core/programs/fleet_kernel/register_model.hirsel), which
bring in `initial_state`, `reg_step` and the functions `reg_step` calls. It checks the rules' own
[proofs](../../core/programs/fleet_kernel/register_model.proofs.lean), rebuilds the Veil model and
checks [the refinement](../../proofs/fleet/FleetRefinement.lean). `FleetStatements.lean` checks the
theorem types and the axioms they may use. Last, the cell checks that the proofs fail for a reducer
whose CAS ignores the epoch.

`hirsel prove` in `core/programs/fleet_kernel` checks only the two rules. The refinement needs Veil,
so only this cell checks it.

`FleetRegisterProofs.lean` states each function again as a total Lean function and proves that the
translated function returns its value.

No rule reaches `reg_actions`, so it is not translated. `Enabled` in `FleetRegisterProofs.lean` describes the actions
appended to an empty list. `REGISTER_ACTIONS` pins the source constants,
`has_current_continue`, `reg_actions` and the Lean guards and reachability
definition together. Review this correspondence before updating the digest.

- Permit and Continue require room below the epoch cap and fewer than three
  pending claims. Permit uses the one-based node range with a representable
  exclusive endpoint, excluding the incumbent. With one open permit it also
  excludes that permit's target. With two it is disabled.
- Continue requires no Continue expecting the current epoch and uses
  `writer_node`. CAS ranges over every valid index with the `cas_matches` bit.
  Settlement requires a nonempty open list and a head past the first
  expectation. Its bit records whether `settle_winner` found a target.
- `Init` is never emitted. `Reach` starts at `initial_state` and closes only
  over enabled steps that return a state. The [production graph checks](../../proofs/fleet/README.md#artifacts)
  still have their stated bounds.

## Store live head

The rule `live_head_is_an_exact_match` in
[maintenance-live-head.hirsel](../../core/programs/store/maintenance-live-head.hirsel) says that
`live_head_selected`, the test that lets a capture use the live head, accepts exactly when the two
scopes are equal, the two sets of root stamps are equal and the head has at most 7 keyed slots.
Record equality covers each field, so a field added to either record and not compared makes the rule
false. Its [proof](../../core/programs/store/maintenance-live-head.proofs.lean) is written by hand.

```sh
proofs_check lean --module LiveHead
```

The cell translates the rule from the production source, checks the proof, and checks that the proof
fails without one keyed slot comparison and without the `open` comparison. The rule says nothing
about how `store-projector.hirsel` and `root_stamps` fill the records.

## Same-key evolution

`EvolutionProofs.recheck_iff` proves when checking only replayed keys gives the
same verdict as comparing every key of the final table to a fixed logical view.
It uses the finite map defined in the same file. A changed source invalidates its own
key and every point read invalidates its recorded readers, including readers of
absent values. Replay may reorder, deduplicate or include extra keys. Deletion
means absence. A conversion error must abort the round.

For a deterministic sequence of point reads, `recheck_trace_iff` derives the
dependency condition from the old read trace. Later reads can depend on earlier
answers. If all the old answers are unchanged, execution follows the same path.
Otherwise the first changed answer invalidates the dependent row. The reverse
index must include those reads even when a lookup returned no value.

This is a model of one successful round of `collect_dirty` and `replay_built_rows`
in `core/programs/store/store-catchup.hirsel`. The caller must establish initial
agreement, complete changes, sufficient read dependencies and coverage of the
dirty keys. Only replay may change the staged table. The theorem does not
establish those premises for Store or cover activation and recovery. The
examples include a missed reader that lets a stale row pass a source-only check.
