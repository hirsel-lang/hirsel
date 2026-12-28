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
- `--timeout <duration>`<!-- doc-ref: external --> — bound proof-consumer runtime, as in `500ms`, `90s`, `10m`,
  `2h` or `none`. It replaces the package's `timeout`, which defaults to `180s`. A
  timeout returns exit `3` and `inconclusive`; prior successes are never reused.
- `--out <new-dir>` — publish the selected claim's proof bundle (`evidence.json`,
  `proof.zst` and the build's executable as `image`). The bundle is written to a
  sibling staging directory and renamed into place without replacing anything,
  only after native recheck proves it. A failure, refusal or timeout publishes
  nothing, and an existing `<new-dir>` is refused. Without `--out` the bundle
  lives in temporary storage.

`verify_cli.py` exits `0` proved, `1` disproved/unsupported/failed, `2` usage or
contract refusal, `3` inconclusive (e.g. timeout). `hirsel verify` has its own
[exit codes](#offline-recheck-hirsel-verify---recheck): there an unsupported goal
exits `3`, because nothing was judged.

## Comparing two source files

`hirsel verify --before FILE --after FILE --function NAME` compares one function in two source
files. It uses no claim file, prover or compiled body.
[CLI tools](spec/cli-tools.md#optimizing-a-function-without-changing-it) defines its fragment,
report and exit codes.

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
- Exported definitions carry the exact post-forwarding `ir.Body` tables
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
  - `body_sha256`: SHA-256 of canonical `{signature, dependencies, body}`. The body
    leaves out source positions and the calls embedded in it. No claim reads them.
    `hirsel prof annotate` serves them from debug data.
  - `build`: `mode`, `relink`, `compiled`, `reused`, `unit_count`,
    `sources_sha256`, `shell_bytes`, `shell_sha256`, `shell_descriptor_sha256`,
    `image_bytes`, `image_sha256`, and the final placement `text_offset`,
    `text_bytes`, `prefix_bytes` of the image's single `.text.hirsel` section.
- The Lean decoder models every member and dependency field. It refuses members
  with references and definitions with callees until those are modeled, so no
  field of a checked definition goes unread.
- An unsigned shift without a failure edge requires a literal amount below
  the operand width. Every block executing the shift must execute the defining
  constant immediately before it. Evaluation independently rejects an
  out-of-range amount even when there is no failure edge.

### 2. Claim Declarations and Pinned Contracts

- Package manifests (`<package-dir>/verify.json`, `hirsel.verify.package.v1`)
  declare claim names, stable claim IDs (e.g. `hirsel.claim.liveness.bitmap.v2`),
  subject selectors/signatures, required obligations, assumptions, and the
  selected proof consumer. An optional top-level `timeout` duration bounds each
  run of the proof consumer.
- Pinned contracts (`proofs/checked-ir/contracts.json`,
  `hirsel.verify.contracts.v2`) separately pin each claim ID's exact subjects,
  obligations, contract module and its SHA-256, theorem, and statement. Dropping
  an obligation, changing a subject, or editing a contract file without updating
  its pin is refused.
- `consumers.lean4` holds what every claim shares: the toolchain, project,
  allowed axioms, the pinned [Doppio](https://github.com/leanprover/doppio) checker
  with the upstream revision its binary is from, and the shared base, the Lean
  export (format 3.1.0) of `CheckedIR.TypedClaim` over the pinned roots with its
  byte length and SHA-256. A claim may not override a shared key, and its
  statement's predicate must be a definition of that base. A proof's export
  starts with exactly these base bytes, so a per-build recheck needs only the
  Zstd-compressed suffix (about 450 KB for `liveness.bitmap`) plus the installed
  base, and Doppio checks the whole reconstructed export.
- The native recheck compiles every claim pinned with a Lean consumer into a
  `recheck_claims()` table at staging. Seeds staged before contracts v2 emit a
  single `recheck_claim()`; `stage_hirsel` then stages once from a private view
  in that shape and restages with the result.

## Offline Recheck (`hirsel verify --recheck`)

```bash
python3 -B tools/self-hosting/verify_cli.py compiler/hirsel-compiler --only liveness.bitmap --no-cache --out proof
mkdir offline && mv proof offline/ && mv offline/proof/image offline/compiler-elf && cd offline
hirsel verify --recheck proof --only liveness.bitmap --image ./compiler-elf --json
```

`--only` takes a claim name or ID. `hirsel verify --recheck DIR --only CLAIM --image FILE [--json]` reads
`evidence.json` and `proof.zst` from `DIR`; `FILE` is the placed executable,
read as data and never run. A native producer command (`hirsel verify
<package-dir>`) is deferred; `verify_cli.py` produces bundles. The launcher's built-in verifier, with no Lean
installation:

1. decompresses the installed base (`verify/checked-ir/base.zst`) and the proof
   suffix with `std.zstd` within fixed limits (4 MiB evidence, 64 MiB image,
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
5. runs the pinned `libexec/hirsel/doppio` on the whole export through the
   confined libexec helper, so the launcher itself gains no grant. Only Doppio's
   exit 0 accepts.

Exit codes: `0` proved, `1` rejected or a replayed counterexample, `2` invalid
usage or unreadable input, `3` refused, where nothing was judged: the installed
base or checker is missing or does not match its pin, the goal is unsupported, or
Doppio declined the proof, ran out of room, gave no answer or was stopped. A
checked theorem that leaves an obligation of the claim uncovered is also `3`. The
`reason` says which. `verify_cli.py`
accepts a claim only when this recheck proves it, and installs the base (cut
from the pinned export prefix) and the pinned checker beside the staged
development launcher first.

`hirsel self-host stage --proof-checker CHECKER BASE` stages both into a new kit. `CHECKER`
is Doppio's Linux x86-64 binary and `BASE` the raw export of
`CheckedIR.TypedClaim`. The stage refuses a file that differs from its pin in
`contracts.json`:

```bash
cd proofs/checked-ir
lake build CheckedIR.TypedClaim
jq -r '.consumers.lean4.base.roots[]' contracts.json \
  | xargs lake env leanexport CheckedIR.TypedClaim -- > ../../target/base.export
revision=$(jq -er .consumers.lean4.checker.revision contracts.json)
curl -sSfL -o ../../target/doppio \
  "https://raw.githubusercontent.com/leanprover/doppio/$revision/checker/bin/doppio"
cd ../..
hirsel self-host stage --proof-checker target/doppio target/base.export --out target/kit
```

A kit staged without the option holds neither, and `--recheck` exits `3`.

### Proof outcome

`--explain` adds a `proof` field to `hirsel.verify.explain.v1`, and the plain text
ends with the same facts on one line. The compact `hirsel.verify.recheck.v1` of
`--json` has neither.

- `outcome`: `proved`, `partial`, `conditional`, `unknown`, `failed` or
  `not checked`. It is `proved` only when every root is, and only `proved` exits `0`.
- `roots`: the `name` and `outcome` of each obligation.
- `unchecked_roots`: the names of the roots that are `not checked`.
- `check`: `cache` is `not_run` or `fresh`, and `elapsed_ms` is the time that Doppio
  took. No result is cached, so `hit` and `cached_elapsed_ms` are reserved.

## Executable Properties, Proof Maintenance, and Untrusted Suggestions

Packages can declare executable properties in `verify.json` (binding a subject
function and an executable boolean rule predicate in Hirsel) and verify them
without changing ordinary builds (`hirsel build --release` produces byte-identical images).

### Bounded Proof Maintenance (`hirsel verify --maintain`)

```bash
hirsel verify --build-package DIR --out OUT_DIR [--strategy auto|baseline|lemma|decomp|decide]
hirsel verify --maintain DIR --only CLAIM --property FILE --rule FILE --image FILE \
  [--out OUT_DIR] [--strategy auto|baseline|lemma|decomp|decide] \
  [--budget-steps N] [--budget-ms N] [--budget-bytes N] \
  [--suggestion FILE] [--explain | --json]
```

`--maintain` always enforces a fixed, bounded, fail-closed order:

1. **Recheck first (`recheck_existing`)**: if `DIR/proof.zst` already exists and
   passes the offline recheck against the current `evidence.json`,
   recipient-approved `--property`/`--rule`, and placed `--image`, return
   immediately (`exit 0`, `"verdict": "proved"`, `"proved_by": "recheck_existing"`).
2. **Fast bounded counterexample replay (`bounded_replay`)**: evaluate the
   decoded post-forwarding IR on boundary inputs and constants harvested from
   the subject and rule IR. Any violation returns `exit 1` with
   `"verdict": "replayed_counterexample"`, a typed `witness`, and a copy-pasteable
   `replay_test` snippet so broken implementations are never masked as timeouts.
3. **Bounded deterministic tactic ladder**: when recheck misses and replay finds
   no counterexample, plan and emit a fresh Lean contract (`CheckedIR.propertyProof`)
   under explicit step/time/memory budgets (defaults: `max_strategies: 4`,
   `max_steps: 400000`, `max_time_ms: 30000`, `max_memory_bytes: 268435456`):
   - **Stage 0 (`baseline_tactic`)**: `sym_leaf` (`omega` over unsigned modular
     arithmetic).
   - **Stage 1 (`lemma_reuse`)**: `prop_lemma_total` / `prop_lemma_subject`
     (curated bitwise, division, modulo, shift, and alignment lemmas).
   - **Stage 2 (`checked_decomposition`)**: `prop_decomp_total` /
     `prop_decomp_subject` (O(n) bound extraction, multiplication monotonicity,
     and algebraic distributivity/subtraction discharge).
   - **Stage 3 (`finite_domain_decide`)**: `prop_decide_total` /
     `prop_decide_subject` (exact kernel `decide` over finite `u8`/`bool`
     domains up to 512 input points).
   - Combined `auto` mode emits `prop_maintain_total` / `prop_maintain_subject`
     (or Stage 3 when the domain is finite and bounded) and never uses `grind`
     or introduces `opaque` constants, keeping every exported proof suffix
     compatible with the offline recheck and the pinned 3-axiom set
     `[Classical.choice, Quot.sound, propext]`.
   The command runs no prover. Build the emitted contract as
   `CheckedIR.PropertyContract` in the pinned Lean project, beside the planned
   `evidence.json` and `rule.json`. Export it with the base roots followed by
   `CheckedIR.propertyProof`. Compress the bytes after the pinned base into
   `DIR/proof.zst`, then run `--maintain` again for the verdict.
4. **Honest verdicts and typed remaining obligations**: `hirsel.verify.explain.v1`
   always distinguishes `proved` (`exit 0`), `replayed_counterexample` (`exit 1`),
   `inconclusive` (`exit 3`, with `remaining_obligations` populated as
   `hirsel.verify.obligation.v1` entries carrying exact `image_sha256`,
   `subject_body_sha256`, `rule_body_sha256`, `goal_lean`, and
   `submission_contract`), `unsupported` (`exit 3`), `input_refused` (`exit 2`),
   and `checker_refused` (`exit 1`/`3`). Maintenance provenance and budgets are
   recorded under `"maintenance"` (`hirsel.verify.maintain.v1`).

### Untrusted Proof-Only Suggestions (`--suggestion FILE`)

External solvers or coding agents may submit a `hirsel.verify.suggestion.v1`
JSON document targeting an unresolved obligation (`predicate_total`,
`subject_satisfies_predicate`, or `combined`) via `--maintain ... --suggestion FILE`.
Every suggestion is treated as untrusted:

- Strict schema validation (`format`, `claim_id`, `subject_selector`,
  `rule_selector`, `image_sha256`, `subject_body_sha256`, `rule_body_sha256`,
  `target_obligation`, `kind`: `"tactic_script"` | `"lemma_and_tactic"`,
  `lemmas` (at most 16 `private` lemmas), `rule_tactic`, `subject_tactic`).
- Static sanitization refuses `sorry`, `admit`, `axiom`, `opaque`, `unsafe`,
  `partial`, `extern`, `native_decide`, `bv_decide`, `grind`, `import`,
  `set_option`, `load_checked_*`, and non-`private` declarations.
- Exact cryptographic binding requires `claim_id`, `subject_selector`,
  `rule_selector`, `image_sha256`, `subject_body_sha256`, and `rule_body_sha256`
  to match the recipient property and current evidence; stale or mismatched
  suggestions are refused (`exit 2`, `input_refused`).
- Validated suggestions are spliced only into the proof body of the
  verifier-generated `CheckedIR.propertyProof` theorem (the recipient statement
  and evidence/rule bindings are never controlled by the suggestion) and still
  require fresh Lean 4.35 elaboration, axiom audit, pinned export, and offline
  `hirsel verify --recheck` to reach `proved`.

### Scope Limits

- Executable properties cover the acyclic, callee-free unsigned scalar native IR
  fragment (`bool`, `u8`, `u16`, `u32`, `u64`, up to 16 extra frame arguments).
- Stage 3 exact decision is capped at finite domains of at most 512 points.
- Arbitrary higher-degree nonlinear identities beyond bounded multiplication
  decomposition (for example cubic polynomials) remain `inconclusive` under the
  deterministic ladder and require an external proof-only suggestion checked by
  the same Lean and Doppio gate.

## Lean 4.35 Consumer (`proofs/checked-ir`)

- **One reusable acyclic scalar IR semantics** (`CheckedIR/Validate.lean` and
  `CheckedIR/Eval.lean`): validates table bounds, edge-argument arities,
  signatures, and strict topological block ranks (rejecting cycles, address ops
  other than extra-argument reads, cleanup raises, signed ops outside the
  fragment, and unknown runtime calls), and proves general termination
  (`evalValid_ne_outOfFuel`). A signature with more than 6 scalar parameters
  enters with 6: the first 5 arguments and a frame pointer, from which
  `place a none; read v a` at field `k` reads argument `5 + k` (up to 16 extra).
- **Fuel from validation**: `evalValid_eq_fuel` shows that any fuel above the
  validated entry rank gives the same result, so a proof fixes fuel 64 and
  discharges `decidedShape` (body, no extra arguments, rank bound) by kernel
  `decide`. Rank changes from graph rewrites need no proof edits.
- **Composed all-`u64` bitmap proofs** (`CheckedIR/LivenessBitmap.lean`):
  proves `liveness.words_for` satisfies `minimumWords` for every `n : UInt64`,
  `liveness.tail_mask` satisfies `exactTailMask` for every valid `(n, w)`, and
  their composition `liveness_bitmap_composed`.
- **`member.is_power_of_two`** (`CheckedIR/PowerOfTwo.lean`,
  `CheckedIR/PowerOfTwoContract.lean`, claim `PowerOfTwoTyped`): for every
  `x : UInt64` the result is `1` iff `x = 2^k` for some `k < 64`, else `0`. Its
  witness checker (`CheckedIR/PowerOfTwoWitness.lean`) evaluates `0`, `MAX` and
  `2^k - 1`, `2^k`, `2^k + 1` for each `k < 64`.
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
- **Uncached CI**: `proofs/gate/check` (`lean checked-ir`) verifies the
  pinned contract digest, builds `proofs/checked-ir` uncached (`--no-cache
  --wfail`<!-- doc-ref: external -->) in a fresh temporary directory, and re-exports the typed-claim base
  against its pin on every Linux CI run.

## Trusted Base

What the proof checks:
- Exact post-forwarding native IR decoded from `hirsel.evidence.v2` bound to the
  verified `C2 == C3` standalone image, shell, and sources digests.
- Acyclicity, table/edge well-formedness, termination, and all-`u64` functional
  correctness under `CheckedIR.Eval`.
- Statement completeness and axiom purity via Lean 4.35's kernel.

What remains in the trusted computing base:
- The Hirsel compiler faithfully emits the same post-forwarding `ir.Body` that
  the compiler lowers to machine code (cross-checked by `member.code_sha256` and
  compiled boundary execution tests).
- x86-64 code generation implements `CheckedIR.Eval` unsigned scalar
  semantics.
- `load_checked_evidence` reads the JSON file produced by the resident compiler
  and runs `CheckedIR.Decode.decodeEvidence` during elaboration.
- The Lean 4.35 kernel and `lake` build driver.

[Selected assembly](spec/cli.md#selected-assembly) has a trusted base of its own. Without
`--proof` it uses nothing above. The compiler proves the selected bytes equal to the lowered body itself, for
every input. That proof trusts:

- `equivalence`, `bdd` and `x86_model`, which hold the meaning of the lowered body, the decision
  procedure and the meaning of each instruction, and the processor's agreement with the last
- the lowering from source to that body, as every build does
- callers that extend a narrow argument to its register, as compiled callers do
- the rest of the link. The build compares the function's code and its failure records with the
  finished executable, and nothing else

With `--proof`, a Lean theorem takes the place of `equivalence`, `bdd` and `x86_model`. The proof's
own theorem is `HirselMachine.Implements` of what a function computes and of the selected bytes. The
build adds the function's own evidence and a theorem that applies the proof to it. The added theorem
has to state `HirselMachine.Admits` of exactly that evidence and those bytes. The pinned Doppio checks
the proof and what the build added, together. For a borrowed byte scan, the proof includes a
finite execution of the checked loop, agreement with the first matching index or the length,
and a check of every decoded memory operand against the borrowed header, payload or return
address. The caller supplies the header and a stable span. The machine theorem covers the leaf.
The build pins the export of the
module that defines both, so a proof can't give those names, or any other in the statement,
a meaning of its own. That theorem trusts:

- the Lean definitions of the lowered body's meaning and of the calling convention, and
  [Rattle](https://github.com/anthropics/rattle)'s model of x86-64. See
  [Machine code that may replace a checked definition](../proofs/machine/README.md).
- `leanexport`, Doppio and `prepared_recheck.hirsel`, which reads the evidence and the code back
  out of the statement
- the compiler, for evidence that says what the lowered body is
- the last three items of the list above

## Workspace Packages

`verify_cli.py` builds a member of a workspace other than the compiler (for
example `core/programs/store`) with the verified producer from its native
capture: the driver's two `capture-paths --production` rounds (manifests, then
sources), `hirsel.lock` when the first round lists no paths, `@store/<root>`
keys from `core/vendor/<2>/<62>` (the compiler binds each by identity), std@1 when the
plan asks for it, on the development shell kit.
The evidence must carry that image, shell, descriptor and
`package_sources_digest(member, std, capture)`.

Store's `transfer.sequence_successor` (`7 x u32, bool -> bool`) uses this
path: its entry has 6 parameters and reads arguments 5 to 7 from the frame
pointer. `StoreSequenceTyped` in `CheckedIR/TypedClaim.lean` states that for every
input it returns 1 exactly when the `CheckedIR.Sequence` model publishes the one
rewrite it describes; `CheckedIR/StoreSequenceContract.lean` proves it, and
`contracts.json` and `core/programs/store/verify.json` register the
`hirsel.claim.store.sequence_successor.v1` claim. The proof splits on each branch
condition of the compiled body, so it does not depend on the order the source
tests its guards in.
