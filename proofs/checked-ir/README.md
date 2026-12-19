# Checked IR Proofs (`proofs/checked-ir`)

Opt-in Lean 4.35 proof consumer for canonical `hirsel.evidence.v1` bundles exported
from the Hirsel resident standalone compiler after final image placement.

Ordinary Hirsel builds, tests, and self-hosting checks have no Lean dependency.

## Layout

- `CheckedIR/Model.lean` — typed representation of `hirsel.evidence.v1` and post-forwarding Direct IR bodies.
- `CheckedIR/Json.lean` — total, fuel-bounded JSON parser.
- `CheckedIR/Decode.lean` — strict decoder refusing unknown ops, types, and terminators.
- `CheckedIR/Validate.lean` — table, range, edge-arity, signature, and strict-DAG acyclicity validator.
- `CheckedIR/Eval.lean` — single reusable acyclic unsigned scalar IR evaluator and termination theorem (`evalValid_ne_outOfFuel`).
- `CheckedIR/Spec.lean` — `minimumWords`, `exactTailMask`, and falsity bridge lemmas for checked counterexample witnesses.
- `CheckedIR/ImportEvidence.lean` — elaboration-time evidence loader checking provenance digests.
- `CheckedIR/LivenessBitmap.lean` — all-`u64` proofs of `liveness.words_for`, `liveness.tail_mask`, and their composition.
- `CheckedIR/LivenessBitmapContract.lean` — independently pinned statement restatements and axiom audit (`propext`, `Classical.choice`, `Quot.sound` only).
- `CheckedIR/WitnessCheck.lean` — counterexample witness checker for disproved candidates.
- `CheckedIR/ValidatorTests.lean` — kernel-checked rejection tests for malformed branch args, cycles, unknown ops/runtime calls, address ops, cleanup raises, signed ops, and mismatched definitions, plus valid `narrow` evaluation.
- `contracts.json` — separately pinned claim contract registry and contract file digest.

## Running

Verify the static semantics, validator negative controls, and decoder tests uncached:

```bash
cd proofs/checked-ir && lake --no-cache --wfail build
```

Verify the compiled `compiler/hirsel-compiler` `liveness.bitmap` claim end to end:

```bash
python3 -B tools/self-hosting/verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --explain
```

See [docs/checked-ir-verification.md](../../docs/checked-ir-verification.md) for the full
evidence schema, trusted base, and how the next `Sequence` consumer fits this boundary.
