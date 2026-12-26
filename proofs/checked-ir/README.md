# Checked IR Proofs (`proofs/checked-ir`)

Opt-in Lean 4.35 proof consumer for canonical `hirsel.evidence.v2` bundles exported
from the Hirsel resident standalone compiler after final image placement.

Ordinary Hirsel builds, tests, and self-hosting checks have no Lean dependency.

## Layout

- `CheckedIR/Model.lean` — typed representation of `hirsel.evidence.v2` (members, dependencies, final placement) and post-forwarding native IR bodies.
- `CheckedIR/Json.lean` — total, fuel-bounded JSON parser.
- `CheckedIR/Decode.lean` — strict decoder refusing unknown ops, types, and terminators.
- `CheckedIR/Validate.lean` — table, range, edge-arity, signature, and strict-DAG acyclicity validator.
- `CheckedIR/Eval.lean` — single reusable acyclic unsigned scalar IR evaluator and termination theorem (`evalValid_ne_outOfFuel`).
- `CheckedIR/Spec.lean` — `minimumWords`, `exactTailMask`, `powerOfTwo64`, `boolFor`, and falsity bridge lemmas for checked counterexample witnesses.
- `CheckedIR/TypedClaim.lean` — the claim predicates (`RequiredTyped`, `PowerOfTwoTyped`, `StoreSequenceTyped`) each contract theorem proves about the imported bundle; its export is the pinned shared base. The gate's `CheckedIR` check fails with the new values when the pin in `contracts.json` or its copy in the gate's `proof_basis` is stale. Read the statements again before you pin them.
- `CheckedIR/ImportEvidence.lean` — elaboration-time evidence loader checking provenance digests.
- `CheckedIR/LivenessBitmap.lean` — all-`u64` proofs of `liveness.words_for`, `liveness.tail_mask`, and their composition.
- `CheckedIR/LivenessBitmapContract.lean` — `fileProof`, independently pinned statement restatements, and axiom audit (`propext`, `Classical.choice`, `Quot.sound` only).
- `CheckedIR/PowerOfTwoReference.lean`, `CheckedIR/PowerOfTwo.lean`, `CheckedIR/PowerOfTwoContract.lean` — all-`u64` proof of `member.is_power_of_two` and `powerOfTwoProof`.
- `CheckedIR/SequenceRule.lean` — the independent Store sequence-rewrite model (`publish`, `publish_one`, `custody`, `refused`).
- `CheckedIR/StoreSequence.lean`, `CheckedIR/StoreSequenceContract.lean` — all-input proof that Store's compiled `transfer.sequence_successor` (`7 x u32, bool -> bool`, three frame arguments) returns `SequenceRule.publish`'s verdict, and `storeSequenceProof`.
- `CheckedIR/AxiomAudit.lean` — `audit_axioms`, shared by the contract modules.
- `CheckedIR/Reuse.lean` — when a saved compiler result, a published view and a saved fragment may stand in for fresh ones, with a counterexample for each rule left out. It holds for any program and any number of inputs; [the reuse models](../compiler-reuse/README.md) check the interleavings.
- `CheckedIR/ReuseClaim.lean` — what a proof about one bundle says of the evidence and image in hand: evidence and image from different builds are refused, and so is another build of the same image.
- `CheckedIR/ReuseClaimTests.lean` — the exporter's v2 build record read by `Decode.lean` and checked against a claim, plus the axiom audit of the two modules above.
- `CheckedIR/StoreCrashRecovery.lean` — unbounded A/B dual-slot manifest parity publication, mirror barrier, and WAL prefix replay invariants (`crash_recovers_committed_prefix`, `power_cut_at_any_step_safe`, `recoverDisk_idempotent`, `wal_replay_checkpoint_equiv`, and negative controls `ab_slots_necessary`, `mirror_barrier_necessary`).
- `CheckedIR/CheckedArith32.lean` — all-`UInt32` equivalence of native 32-bit checked ALU operations with `CheckedIR.evalUnsignedBinary` (including 64-bit widening multiply, canonical zero-extension `u32_result_canonical`, and unmasked shift divergence), plus ZST / non-ZST array stride, alignment, and disjointness soundness (`zst_array_layout_sound`, `nonzero_array_elements_disjoint`, `alignUp_pow2_mask`).
- `CheckedIR/CoreInvariantsAudit.lean` — kernel-checked smoke guards, theorem-presence check, and `audit_axioms` over `StoreCrashRecovery` and `CheckedArith32`.
- `CheckedIR/Witness.lean` — typed witness records and their JSON.
- `CheckedIR/WitnessCheck.lean`, `CheckedIR/PowerOfTwoWitness.lean`, `CheckedIR/StoreSequenceWitness.lean` — counterexample witness checkers for disproved candidates.
- `CheckedIR/GuardTests.lean` — five kernel-checked tests of the compiled power-of-two guard. The [compiled evidence tests](../gate/check/README.md#compiled-evidence-tests) generate the evidence module and build these tests. They check returned values and checked overflow for the original, omitted, reversed, off-by-one and equivalent guards.
- `CheckedIR/ValidatorTests.lean` — kernel-checked rejection tests for malformed branch args, cycles, unknown ops/runtime calls, address ops, cleanup raises, signed ops, and mismatched definitions, plus valid `narrow` evaluation.
- `contracts.json` — separately pinned claim registry (contract module digest, theorem, statement per claim) and the shared Lean config with the typed-claim base pin.

## Running

Verify the static semantics, validator negative controls, and decoder tests uncached:

```bash
cd proofs/checked-ir && lake --no-cache --wfail build
```

Verify the compiled `compiler/hirsel-compiler` `liveness.bitmap` claim end to end:

```bash
python3 -B tools/self-hosting/verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --explain
```

It accepts the claim only when the staged launcher's `hirsel verify --recheck`
proves the exported `fileProof` offline with the pinned Doppio.

See [docs/checked-ir-verification.md](../../docs/checked-ir-verification.md) for the full
evidence schema, trusted base, and the workspace-package path Store's
`store.sequence_successor` claim uses:

```bash
python3 -B tools/self-hosting/verify_cli.py core/programs/store --only store.sequence_successor --explain
```
