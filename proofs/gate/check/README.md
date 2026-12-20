# proofs/gate/check

The TLC and Lean proof checker, in Hirsel. The Store, Runner and Fleet model checks, the Fleet Veil proofs and the CoreIR and checked-IR Lean proofs all run here:

```text
store  [--module M] [--workers N] [--deep] [--save-traces] [--trace F | --trace-from-tests R] [--trace-only] [--list]
runner [--module M] [--workers N] [--trace-only] [--trace-from-tests R] [--list]
fleet  [--module M] [--workers N] [--list]
lean   core-ir | checked-ir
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
