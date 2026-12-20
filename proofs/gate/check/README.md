# proofs/gate/check

The TLC and Lean proof checker, in Hirsel. The Store, Runner and Fleet model checks, the Fleet Veil proofs and the CoreIR and checked-IR Lean proofs all run here:

```text
store  [--module M] [--workers N] [--deep] [--save-traces] [--trace F | --trace-from-tests R] [--trace-only] [--list]
runner [--module M] [--workers N] [--trace-only] [--trace-from-tests R] [--list]
fleet  [--module M] [--workers N] [--list]
lean   core-ir | checked-ir
lean   admission --base SHA --candidate SHA
```

A run selects one area. `--list` prints every check as `check<TAB>module<TAB>name` and runs none. `--module M` runs only that module's checks; a module is one cell of the `proofs-tla` matrix that `proofs/gate` plans. The last line is `== all checks passed` or `== FAILED: ...`.

## Pinned tools

`host.hirsel` pins each external tool, and the checker refuses any other bytes or revision:

- `tla2tools-1.8.0.jar` and `CommunityModules-deps.jar`, by sha256, from a tools directory.
- Veil, by commit (`VEIL_REV`), in the `veil` policy dir.

`.github/workflows/formal-proofs.yml` fetches the jars and clones Veil. A local run uses the same two jars in a directory of your choice, for example `~/.local/opt/fleet-formal`.

## Running it locally

The checker launches only the programs an Exec policy approves: `java` for TLC, and `lake` and `git` for Lean and Veil. Each program is pinned to its resolved image and sha256. It runs in the checkout (`repo`) or the Veil checkout (`veil`), and both directories must exist.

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
            echo "    (\"$tool\", Profile(image: \"$image\", sha256: \"$(sha256sum "$image" | cut -d' ' -f1)\", argv0: \"$tool\", args: [[Rest]], env: [(\"PATH\", Fixed(\"$HOME/.elan/bin:/usr/bin:/bin\")), (\"HOME\", Fixed(\"$HOME\")), (\"TRACE_FILE\", Caller)], dirs: [(\"repo\", \"$PWD\"), (\"veil\", \"$veil\")])),"
            names+=("$tool")
        done
        echo '])'
    } > target/proofs-gate/exec.hcfg
    hirsel run proofs/gate/check --grant Stdout --grant Stderr \
        --grant "Exec=target/proofs-gate/exec.hcfg $(IFS=,; echo "${names[*]}")" \
        --dir . --dir target/proofs-gate/tools -- --root "$PWD" --tools "$tools" "$@"
}

proofs_check runner --list
proofs_check store --module StoreCatchUp
proofs_check lean core-ir
```

`hirsel test proofs/gate/check --all` runs the checker's laws.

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
- `checker` is the accepted `bin/con-leche` under the read-only tools grant.
- `recheck` is the trusted offline verifier at `<candidate>/hirsel` in that
  grant. Stage it from protected verifier sources with the exact candidate
  contract table and accepted checker. Its installed base must be the same
  file checked below. Never select a candidate-supplied executable.

Under the read-only tools grant, provide the following inputs.

```text
bin/con-leche
<each-commit>/toolchain/verify/checked-ir/base.zst
<candidate>/hirsel
<candidate>/toolchain/libexec/hirsel/con-leche
<candidate>/images/<claim-id>
<candidate>/proofs/<claim-id>/evidence.json
<candidate>/proofs/<claim-id>/proof.zst
<candidate>/proofs/<claim-id>/preservation.ndjson    (optional)
```

Stage images directly from the trusted candidate build, independently of
the proof bundles. Each base must match its commit's uncompressed size and
SHA-256. A certificate is a self-contained Lean export checked as data.
It defines `Preservation.before` and `Preservation.after` as exact copies
or aliases of the respective predicates, including their dependencies.
It proves `Preservation.preserves : ∀ b : CheckedIR.EvidenceBundle, after b → before b`.
The gate reports the theorem and its reachable axioms. If it cannot bind
both definitions independently, the change requires review.

Exit 0 requires preservation and successful recheck. Exit 1 reports
`REVIEW` or `PROOF FAILED` separately. Review the exact commit pair through
the landing review process. Approval cannot override a failed proof.
Exit 2 refuses invalid inputs or execution errors. A local build, a list
of selected claims or a previous recheck cannot confer admission.

### Run the comparison tests

From the repository root with the pinned Lean toolchain installed, run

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
"$bin/con-leche" --verified "$work/base"
"$bin/con-leche" --verified "$work/fixture"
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
