# Checked-IR Verification

Hirsel separates **canonical IR evidence export** (owned by the Hirsel compiler)
from **proof consumption** (opt-in external consumers; Lean 4.35 is the first).
Ordinary builds, tests, and self-hosting checks never invoke or depend on any
proof assistant.

## Usage

Verify the compiler's `liveness.bitmap` claim (`liveness.words_for` and
`liveness.tail_mask` composed over all `u64`):

```bash
python3 -B tools/self-hosting/verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --explain
```

Useful options:

- `--only <name>` — run one named claim from `<package-dir>/verify.json`.
- `--explain` — print full provenance digests, subjects, obligations, assumptions,
  permitted axioms, and any disproof witness.
- `--json` — machine-readable report
  (`hirsel.verify.report.v1`).
- `--no-cache`<!-- doc-ref: external --> — force a fresh one-shot `C1 -> C2 -> C3` fixed point before the
  resident standalone export (Lean verification is always uncached).
- `--timeout <seconds>`<!-- doc-ref: external --> — bound proof-consumer runtime (timeout returns exit `3`
  and `inconclusive`; prior successes are never reused).
- `--out <new-dir>` — publish the selected claim's proof bundle (`evidence.json`,
  `proof.zst` and the build's executable as `image`). The bundle is written to a
  sibling staging directory and renamed into place without replacing anything,
  only after native recheck proves it. A failure, refusal or timeout publishes
  nothing, and an existing `<new-dir>` is refused. Without `--out` the bundle
  lives in temporary storage.

Exit codes: `0` proved, `1` disproved/unsupported/failed, `2` usage or contract
refusal, `3` inconclusive (e.g. timeout).

## Prover-Independent Boundary

### 1. Canonical Evidence (`hirsel.evidence.v2`)

Resident standalone requests accept repeatable `--evidence-def <unit.name>`<!-- doc-ref: external -->
selectors (max 64 selectors, max 4 MiB evidence payload; refused on one-shot CLI
invocations). Evidence is emitted **only after** standalone lowering, code
generation, placement into the registered shell, and shell/image verification all
succeed:

- Enabling `--evidence-def`<!-- doc-ref: external --> leaves the returned ELF executable byte-identical.
- Any build, placement, verification, or selector failure returns a non-zero
  status with **no** `evidence` field.
- Exported definitions carry the exact post-forwarding Direct `ir.Body` tables
  consumed by x86-64 code generation, plus:
  - `signature`: parameter names, types, widths, signedness, word counts,
    `by_address`, `known_constants`, `waits`, `noalloc`, `entry_params`.
  - `dependencies`: `direct_callees` and `runtime_callees`.
  - `member`: `origin`, `revision`, `code_bytes`, `code_sha256`, `link_offset`,
    `sections` (`role`, `align`, `start`, `len`, `zero`), `refs` (`kind`,
    `section`, `insn`, `field`, `width`, `addend`, `pc`, `target`), `entry`,
    `frame`, `status`, `returns`, `calls`, `fails`. `code_sha256` hashes the
    member's bytes at their final placed file offset
    `text_offset + prefix_bytes + link_offset` in the returned image.
  - `body_sha256`: SHA-256 of canonical `{signature, dependencies, body}`.
  - `build`: `mode`, `relink`, `compiled`, `reused`, `unit_count`,
    `sources_sha256`, `shell_bytes`, `shell_sha256`, `shell_descriptor_sha256`,
    `image_bytes`, `image_sha256`, and the final placement `text_offset`,
    `text_bytes`, `prefix_bytes` of the image's single `.text.hirsel` section.
- The Lean decoder models every member and dependency field. It refuses members
  with references and definitions with callees until those are modeled, so no
  field of a checked definition goes unread.

### 2. Claim Declarations and Pinned Contracts

- Package manifests (`<package-dir>/verify.json`, `hirsel.verify.package.v1`)
  declare claim names, stable claim IDs (e.g. `hirsel.claim.liveness.bitmap.v2`),
  subject selectors/signatures, required obligations, assumptions, and the
  selected proof consumer.
- Pinned contracts (`proofs/checked-ir/contracts.json`,
  `hirsel.verify.contracts.v1`) separately pin each claim ID's exact subjects,
  obligations, and consumer contract digest (the SHA-256 of
  `CheckedIR/LivenessBitmapContract.lean`). Dropping an obligation, changing a
  subject, or editing the contract file without updating the pin is refused.
- Each Lean consumer also pins one theorem, `CheckedIR.fileProof :
  CheckedIR.RequiredTyped CheckedIR.EvidenceData.bundle`, and the shared base:
  the Lean export (format 3.1.0) of `CheckedIR.TypedClaim` over the pinned roots,
  with its byte length and SHA-256. A proof's export starts with exactly these
  base bytes, so a per-build recheck needs only the Zstd-compressed suffix
  (about 450 KB for `liveness.bitmap`) plus the installed base, and
  `con-leche --verified` replays the whole reconstructed export.

## Offline Recheck (`hirsel verify --recheck`)

```bash
python3 -B tools/self-hosting/verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --no-cache --out proof
mkdir offline && mv proof offline/ && mv offline/proof/image offline/compiler-elf && cd offline
hirsel verify --recheck proof --only liveness.bitmap --image ./compiler-elf --json
```

`hirsel verify --recheck DIR --only CLAIM --image FILE [--json]` reads
`evidence.json` and `proof.zst` from `DIR`; `FILE` is the placed executable,
read as data and never run. A native producer command (`hirsel verify
<package-dir>`) is deferred; `verify_cli.py` produces bundles. The launcher's built-in verifier, with no Lean
installation:

1. decompresses the installed base (`verify/checked-ir/base.zst`) and the proof
   suffix with `std.zstd` within fixed limits (4 MiB evidence, 16 MiB image,
   8 MiB per frame, 32 MiB suffix) and requires the base's pinned length and
   SHA-256;
2. reads the reconstructed export, refusing axioms, opaques and quotients in the
   suffix, axioms outside the pinned set, and a theorem whose type is not the
   pinned statement;
3. reads the `CheckedIR.EvidenceData.bundle` literal back through the pinned
   constructors, re-emits canonical `hirsel.evidence.v2` and requires it to equal
   `evidence.json` byte for byte;
4. checks that the image has the evidence's length and digest, that
   `.text.hirsel` is the recorded single section inside an executable load
   segment, and that each subject's placed bytes there hash to its
   `code_sha256`;
5. runs the pinned `libexec/hirsel/con-leche --verified` on the whole export
   through the confined libexec helper, so the launcher itself gains no grant.

Exit codes: `0` proved, `1` rejected, `2` invalid usage or unreadable input,
`3` refused (missing or mismatched installed base or checker). `verify_cli.py`
accepts a claim only when this recheck proves it, and installs the base (cut
from the pinned export prefix) and the pinned checker beside the staged
development launcher first. Release toolchains do not ship them yet.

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
  (`CheckedIR/LivenessBitmapContract.lean`, claim in `CheckedIR/TypedClaim.lean`):
  proves `fileProof : RequiredTyped EvidenceData.bundle`, whose conjuncts are
  termination, `words_for_spec`, `tail_mask_spec`, and the composition; it also
  restates every obligation directly
  against `EvidenceData.bundle`, `Decode.findDefinition`, `validateDefinition`,
  `evalValid`, `minimumWords`, and `exactTailMask`, and audits every theorem in
  the environment to allow only `{propext, Classical.choice, Quot.sound}` (no
  `sorry`, `admit`, `native_decide`, `unsafe`, `partial`, `extern`, or custom
  axioms). Acceptance is the native recheck above, not the audit's output.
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
  pinned contract digest, builds `proofs/checked-ir` uncached (`--no-cache
  --wfail`<!-- doc-ref: external -->) in a fresh temporary directory, and re-exports the typed-claim base
  against its pin on every Linux CI run.

## Trusted Base

What the proof checks:
- Exact post-forwarding Direct IR decoded from `hirsel.evidence.v2` bound to the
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
   `main.hirsel` already accepts `--evidence-def`<!-- doc-ref: external --> on resident `--package`
   standalone requests (`package_request`), exporting `hirsel.evidence.v2` with
   `package_sources_digest` and the placed standalone `image_sha256`. Select
   `--evidence-def transfer.sequence_successor`<!-- doc-ref: external --> on the store index package.
2. **Signature and calling-convention detail**:
   `sequence_successor` takes 8 scalar arguments (`7 x u32, bool -> bool`),
   exceeding Direct's 6 register arguments. The lowered IR keeps 6 scalar entry
   parameters plus a 7th extra-argument frame pointer (`entry_params == 7`), and
   loads arguments 6 and 7 via two fixed-offset `Read` instructions from that
   frame pointer (`AddressBase.local` / `AddressBase.param` with byte offset).
3. **Minimal reusable semantics extension**:
   Extend `CheckedIR/Validate.lean` and `CheckedIR/Eval.lean` once with a
   read-only `extraArgs : List UInt64` parameter table for fixed-offset loads
   from the extra-arg base pointer (keeping `hirsel.evidence.v2` unchanged, since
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
