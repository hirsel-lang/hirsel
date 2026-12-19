# Checked-IR Verification

Hirsel separates **canonical IR evidence export** (owned by the Hirsel compiler)
from **proof consumption** (opt-in external consumers; Lean 4.35 is the first).
Ordinary builds, tests, and self-hosting checks never invoke or depend on any
proof assistant.

## Usage

Verify the compiler's `liveness.bitmap` claim (`liveness.words_for` and
`liveness.tail_mask` composed over all `u64`):

```bash
tools/hirsel verify compiler/hirsel-compiler --only liveness.bitmap --explain
```

Useful options:

- `--only <name>` — run one named claim from `<package-dir>/verify.json`.
- `--explain` — print full provenance digests, subjects, obligations, assumptions,
  permitted/observed axioms, and any disproof witness.
- `--json` (or `tools/hirsel --json verify ...`) — machine-readable report
  (`hirsel.verify.report.v1`).
- `--no-cache` — force a fresh one-shot `C1 -> C2 -> C3` fixed point before the
  resident standalone export (Lean verification is always uncached).
- `--timeout <seconds>` — bound proof-consumer runtime (timeout returns exit `3`
  and `inconclusive`; prior successes are never reused).

Exit codes: `0` proved, `1` disproved/unsupported/failed, `2` usage or contract
refusal, `3` inconclusive (e.g. timeout).

## Prover-Independent Boundary

### 1. Canonical Evidence (`hirsel.evidence.v1`)

Resident standalone requests accept repeatable `--evidence-def <unit.name>`
selectors (max 64 selectors, max 4 MiB evidence payload; refused on one-shot CLI
invocations). Evidence is emitted **only after** standalone lowering, code
generation, placement into the registered shell, and shell/image verification all
succeed:

- Enabling `--evidence-def` leaves the returned ELF executable byte-identical.
- Any build, placement, verification, or selector failure returns a non-zero
  status with **no** `evidence` field.
- Exported definitions carry the exact post-forwarding Direct `ir.Body` tables
  consumed by x86-64 code generation, plus:
  - `signature`: parameter names, types, widths, signedness, word counts,
    `by_address`, `known_constants`, `waits`, `noalloc`, `entry_params`.
  - `dependencies`: `direct_callees` and `runtime_callees`.
  - `member`: `origin`, `revision`, `code_bytes`, `code_sha256`, `link_offset`,
    `entry`, `frame`, `fails`.
  - `body_sha256`: SHA-256 of canonical `{signature, dependencies, body}`.
  - `build`: `mode`, `relink`, `compiled`, `reused`, `unit_count`,
    `sources_sha256`, `shell_bytes`, `shell_sha256`, `shell_descriptor_sha256`,
    `image_bytes`, `image_sha256`.

### 2. Claim Declarations and Pinned Contracts

- Package manifests (`<package-dir>/verify.json`, `hirsel.verify.package.v1`)
  declare claim names, stable claim IDs (e.g. `hirsel.claim.liveness.bitmap.v1`),
  subject selectors/signatures, required obligations, assumptions, and the
  selected proof consumer.
- Pinned contracts (`proofs/checked-ir/contracts.json`,
  `hirsel.verify.contracts.v1`) separately pin each claim ID's exact subjects,
  obligations, and consumer contract digest (the SHA-256 of
  `CheckedIR/LivenessBitmapContract.lean`). Dropping an obligation, changing a
  subject, or editing the contract file without updating the pin is refused.

## Lean 4.35 Consumer (`proofs/checked-ir`)

- **One reusable acyclic scalar IR semantics** (`CheckedIR/Validate.lean` and
  `CheckedIR/Eval.lean`): validates table bounds, edge-argument arities,
  signatures, and strict topological block ranks (rejecting cycles, address ops,
  cleanup raises, signed ops outside the fragment, and unknown runtime calls),
  and proves general termination (`evalValid_ne_outOfFuel`).
- **Composed all-`u64` bitmap proofs** (`CheckedIR/LivenessBitmap.lean`):
  proves `liveness.words_for` satisfies `minimumWords` for every `n : UInt64`,
  `liveness.tail_mask` satisfies `exactTailMask` for every valid `(n, w)`, and
  their composition `liveness_bitmap_composed`.
- **Independent statement and axiom check**
  (`CheckedIR/LivenessBitmapContract.lean`): restates every obligation directly
  against `EvidenceData.bundle`, `Decode.findDefinition`, `validateDefinition`,
  `evalValid`, `minimumWords`, and `exactTailMask`, and audits every theorem in
  the environment to allow only `{propext, Classical.choice, Quot.sound}` (no
  `sorry`, `admit`, `native_decide`, `unsafe`, `partial`, `extern`, or custom
  axioms).
- **Witness checker and compiled disproof replay**
  (`CheckedIR/WitnessCheck.lean`, `verify_cli.replay_disproof_native`): when a
  proof fails on a broken candidate, evaluates boundary points through
  `evalValid` with sound falsity bridges and emits a typed JSON witness
  (`selector`, `inputs`, `outcome`, full unsigned 64-bit `value`, `detail`).
  The native replay harness builds a standalone binary from the same modified
  sources, compiler, and shell kit, captures the full unsigned result, and
  verifies `native == checked IR evaluation != independent specification`
  (refusals, traps, timeouts, missing outputs, and unmodified-code substitutions
  never count as agreement). Scope limit: the separately built replay harness
  exercises the function on the witness inputs only; proving equivalence of
  final relocated machine instructions remains separate work.
- **Uncached CI**: `python3 proofs/lean_check.py checked-ir` verifies the
  pinned contract digest and builds `proofs/checked-ir` uncached (`--no-cache
  --wfail`) in a fresh temporary directory on every Linux CI run.

## Trusted Base

What the proof checks:
- Exact post-forwarding Direct IR decoded from `hirsel.evidence.v1` bound to the
  verified `C2 == C3` standalone image, shell, and sources digests.
- Acyclicity, table/edge well-formedness, termination, and all-`u64` functional
  correctness under `CheckedIR.Eval`.
- Statement completeness and axiom purity via Lean 4.35's kernel.

What remains in the trusted computing base:
- The Hirsel compiler faithfully emits the same post-forwarding `ir.Body` that
  Direct lowers to machine code (cross-checked by `member.code_sha256` and
  compiled boundary execution tests).
- Direct x86-64 code generation implements `CheckedIR.Eval` unsigned scalar
  semantics.
- `load_checked_evidence` reads the JSON file produced by the resident compiler
  and runs `CheckedIR.Decode.decodeEvidence` during elaboration.
- The Lean 4.35 kernel and `lake` build driver.

## Next Consumer: Store `Sequence` (`sequence_successor`)

The next target on this same boundary is `sequence_successor` in
`core/programs/store/transfer-prepared.hirsel`, built through
`core/programs/store/store-index-build.hirsel`:

1. **Evidence export — already supported without schema changes**:
   `main.hirsel` already accepts `--evidence-def` on resident `--package`
   standalone requests (`package_request`), exporting `hirsel.evidence.v1` with
   `package_sources_digest` and the placed standalone `image_sha256`. Select
   `--evidence-def transfer.sequence_successor` on the store index package.
2. **Signature and calling-convention detail**:
   `sequence_successor` takes 8 scalar arguments (`7 x u32, bool -> bool`),
   exceeding Direct's 6 register arguments. The lowered IR keeps 6 scalar entry
   parameters plus a 7th extra-argument frame pointer (`entry_params == 7`), and
   loads arguments 6 and 7 via two fixed-offset `Read` instructions from that
   frame pointer (`AddressBase.local` / `AddressBase.param` with byte offset).
3. **Minimal reusable semantics extension**:
   Extend `CheckedIR/Validate.lean` and `CheckedIR/Eval.lean` once with a
   read-only `extraArgs : List UInt64` parameter table for fixed-offset loads
   from the extra-arg base pointer (keeping `hirsel.evidence.v1` unchanged, since
   `addresses`, `steps`, and `Read` are already emitted in the canonical body).
   All arithmetic, comparisons, branches, switches, and `u32`/`bool` narrowing
   reuse the existing `CheckedIR.Eval` evaluator unchanged.
4. **Contract and proof**:
   Register a new claim ID (e.g. `hirsel.claim.store.sequence.v1`) in
   `proofs/checked-ir/contracts.json` and the package's `verify.json`, prove
   bidirectional equivalence between `evalValid` on exported
   `transfer.sequence_successor` and the pure `SequenceProofs.publish` relation
   over all `(u32)^7 x bool`, and retire the legacy source-extraction proof once
   the checked-IR claim is green in CI.
