# Lean proofs

`hirsel lean extract MODULE --inputs MANIFEST -o FILE -- FUNCTION...`
checks a CorpusManifest and emits Lean for the listed functions and their explicitly
listed, same-file dependencies, with the types they name from any file of the module. A type of
another module of the package is written with its qualified name when its fields are all
fixed-width integers and bools; others are refused.
Constructors resolve only to the extracted file's types. `noalloc` is accepted and
ignored: it is an allocation property, and the model does not track allocation.
The extractor reads the bodies and types the checker produced for that module.
Unsupported expressions, finalizers, indirect calls and unmodelled host operations
refuse extraction before it replaces the output.

Use the same arguments with `hirsel lean status` to compare the current extraction with
a saved file. Different bytes or a missing file report `stale` with exit status 0.
`hirsel lean probe` takes one or more full definition paths after `--` and runs the same extraction over each
function and the functions of its file it calls, up to the prelude bindings. It lists every refusal, not just the first:
excluded operations, types with no Lean type, and calls with no Lean binding. Extraction's
report lists them the same way. A probe with no refusals extracts.

Run the Lean proof suites through `proofs/gate/check` (see `proofs/gate/check/README.md`):

```sh
proofs_check lean --module Evolution
VEIL_DIR=/tmp/ref-veil proofs_check fleet --module FleetRefinement
```

The suites use the Lean and Lake version in `lean-toolchain`, the same as `proofs/core-ir`, and
`lakefile.toml` turns every warning into an error. `EvolutionStatements.lean` and
`FleetStatements.lean` restate the headline theorems and list the axioms they may use, so a
weakened or removed theorem fails the build.

The `lean-Evolution` cell of `formal-proofs.yml` builds the modules that need no extraction,
`Hirsel.lean`, `Store.lean`, `EvolutionProofs.lean` and `EvolutionStatements.lean`. A bare
`lake build` here builds the same four. The Fleet register and the Store live head are the proofs
over extracted definitions.

## Fleet register

From the repository root, use a built Hirsel kit, the pinned Lean and Lake,
and a clean Veil checkout at `VEIL_REV` from `proofs/gate/check/host.hirsel`.
Lake fetches missing pinned dependencies. The checkout defaults to `VEIL_DIR`
or `.formal/veil`. No runtime archive is needed.

```sh
VEIL_DIR=/tmp/ref-veil proofs_check fleet --module FleetRefinement
```

`proofs/gate/check fleet --module FleetRefinement` checks the `REGISTER_ACTIONS_SHA256` guard pin,
probes `reg_step` for zero refusals, extracts `initial_state`, `cas_matches`, `settle_winner`,
`writer_node` and `reg_step`, compiles the reducer, rebuilds the Veil model, checks
[the refinement](../../proofs/fleet/FleetRefinement.lean) and the theorem types and transitive axiom
allowlist in `FleetStatements.lean`, and verifies that a broken stale-CAS reducer is rejected.

`reg_actions` mutates its output list without returning `Result`, which the
extractor refuses. `Enabled` in `FleetRegisterProofs.lean` describes the actions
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
  over enabled steps returning `.ok`. The [production graph checks](../../proofs/fleet/README.md#artifacts)
  still have their stated bounds.

## Store live head

`LiveHeadProofs.live_head_selected_iff` proves that `live_head_selected`, the test in
[maintenance-live-head.hirsel](../../core/programs/store/maintenance-live-head.hirsel) that lets a
capture use the live head, accepts exactly when the two scopes are equal, the two sets of root
stamps are equal and the head has at most 7 keyed slots. Record equality covers each field, so a
field added to either record and not compared fails the proof.

```sh
proofs_check lean --module LiveHead
```

The cell extracts the function from the production source, builds the proof over it, and checks
that the proof fails without one keyed slot comparison and without the `open` comparison. The
theorem says nothing about how `store-projector.hirsel` and `root_stamps` fill the records.

## Same-key evolution

`EvolutionProofs.recheck_iff` proves when checking only replayed keys gives the
same verdict as comparing every key of the final table to a fixed logical view.
It uses the finite map in `Hirsel.lean`. A changed source invalidates its own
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
