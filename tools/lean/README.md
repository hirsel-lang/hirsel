# Lean proofs

`hirsel lean extract MODULE --inputs MANIFEST -o FILE -- FUNCTION...`
checks a CorpusManifest and emits Lean for the listed functions and their explicitly
listed, same-file dependencies, with the types they name from any file of the module.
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

Pass a built `hirsel` and its x86-64 runtime archive to the opt-in suite.

```sh
python3 -I -B tools/lean/check.py --hirsel PATH --runtime PATH
```

The suite uses the Lean and Lake version in `lean-toolchain`, the same as `proofs/core-ir`, and
`lakefile.toml` turns every warning into an error. `Statements.lean` restates the full type of each
headline theorem below and proves it by the theorem, so a weakened or removed theorem fails the build.

No workflow runs the suite. The `lean` job of `formal-proofs.yml` builds the modules that need no extraction,
`Hirsel.lean`, `Store.lean`, `EvolutionProofs.lean` and `EvolutionStatements.lean`:

```sh
lake build --no-cache --wfail Store EvolutionStatements   # in tools/lean
```

The suite generates the Lean definitions in scratch space under
`~/.cache/hirsel/lean` by default. Use `--scratch` to choose another directory outside the checkout. The suite requires Lean, Lake,
and native build output for the comparisons of the first three targets.

The extraction proofs apply to the generated definitions. The comparisons test the
extractor and its prelude against Hirsel:

- **Triggers.** Five theorems cover stale attempts, the next issued attempt, and
  stability of terminal outcomes over arbitrarily long committed histories. They
  cover the trigger operations exercised by `check_trigger_model`. `Store.lean` names
  the transaction and codec assumptions. The logical `TriggerKey` contains the resolved
  store and branch. Rows carry decoded fields, definitions and revision bytes. The
  prelude models catalog interning and lookup, row encoding and decoding, and the
  maximum index scan over each table. The native build runs those operations on the
  real store and resolves every scanned key and row from the committed snapshot.
  Missing references and invalid encodings fail the comparison.
  `request_cancel` is `read_with_key`, the extracted `mark_cancel` and the client queue's
  `withdraw` (`TriggersCancel.lean`). `withdraw` and the marker update that ends
  `release_turn` scan the ready table in key order, which the store model lacks, so they
  stay outside; assumption Q1 is that they write only the queue's ready and turn tables. The
  prelude models the rest of `release_turn`, which deletes the queue turn the consumed row
  holds. The traces hold no queued rows, so the comparison does not reach it. The simulator, scheduler, and
  host effects stay outside the proof.
- **Ordered maps.** The extracted read-only operations preserve the projected root
  across any number of snapshots. The model retains the tree contents and root
  metadata. Holder counts, allocation charges, capacity and ownership-sensitive
  update operations are outside this projection.
- **History register.** For a candidate of at least 112 bytes, with representable
  readback length and representable base length plus optional frame, the extracted
  `store@1/history/history_claim_same` accepts exactly the candidate with the saved
  bytes spliced into [8,16), [48,56) and [80,112), followed by the optional 65-byte
  origin. The native build checks exact, truncated and single-byte edits at every
  position with and without the frame for base lengths 112, 120 and 257. The proof
  rejects both omitting the frame length and skipping its first byte. Object
  transport and retries stay outside the proof.
- **Live head.** The extracted `store@1/maintenance/live_head_selected` returns true exactly
  when the capture and the head agree on all five scope fields and all eleven root stamps,
  and the head has at most seven keyed roots. The proof rejects dropping the `open`
  comparison and dropping a keyed slot. How `root_stamps` reads the stamps from the trees
  stays outside the proof, and so does what the store does with the answer.
- **Sequence rewrites.** The compiled `transfer.sequence_successor` is proved
  against the `CheckedIR.Sequence` model in `proofs/checked-ir` (claim
  `hirsel.claim.store.sequence_successor.v1`).

## Fleet register

From the repository root, use a built Hirsel kit, the pinned Lean and Lake,
and a clean Veil checkout at `VEIL_REV` from `proofs/gate/check/host.hirsel`.
Lake fetches missing pinned dependencies. The checkout defaults to `VEIL_DIR`
or `.formal/veil`. No runtime archive is needed.

```sh
python3 -I -B tools/lean/check.py --hirsel "$HIRSEL" --probe-fleet
python3 -I -B tools/lean/check.py --hirsel "$HIRSEL" --check-fleet --veil "$VEIL_DIR"
```

The probe requires zero refusals for `reg_step` and its callees. Both Fleet
modes use the kit's embedded standard library with the checkout's Fleet
sources. The check extracts `initial_state`, `cas_matches`, `settle_winner`,
`writer_node` and `reg_step`. It compiles the reducer, rebuilds the Veil
model, checks [the refinement](../../proofs/fleet/FleetRefinement.lean) and
checks the theorem types and transitive axiom allowlist in `FleetStatements.lean`.
Run this mode explicitly. The general extraction suite compiles the reducer
without the Veil dependency.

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
