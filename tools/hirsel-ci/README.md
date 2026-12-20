# Hirsel CI

Run from the checkout root. The program uses Git's index for membership,
the working tree for file bytes and a pinned native Hirsel CLI for gates.
The CI package has no generated build graph or separate result cache.

## Build and run

Build on Linux x86-64 with GNU tools, LLVM 21, GCC and the AArch64 GNU
cross compiler. Set these environment variables to absolute paths.

* `HIRSEL` is the native CLI for locking and package gates.
* `RT_BUILD` is the native runtime compiler.
* `BOOTSTRAP` is the bootstrap compiler for the application objects.
* `LIBRARIES` contains its core and std sources.
* For Darwin, `LIBSYSTEM_TBD` points to the libSystem stub and
  `FRAMEWORK_STUBS` contains the Security and CoreFoundation stubs.

Use trusted, protected executable images and paths containing only letters,
digits, slash, dot, underscore, plus or hyphen. The build stages an offline
workspace with the checkout's `compiler/hirsel-source`. It links the application
to the native disk provider and a Hirsel adapter for sequential
`std.exec.output`. The adapter uses the native Exec helper to launch and
reap children and drains both output pipes. The generated policy pins Git,
Hirsel and the runtime builder by digest, restricts their command prefixes
and fixes the checkout and child environment. Rebuild when these change.
The first argument must approve the embedded policy and all three profiles.

```bash
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
tools/hirsel-ci/build.sh linux-x86_64
tools/hirsel-ci/inspect.sh linux-x86_64
D="$PWD/target/hirsel-ci/linux-x86_64"
hirsel_ci() { "$D/native-ci" "--hirsel-exec=$D/exec.hcfg git,hirsel,rt-build" "$@"; }
hirsel_ci graph
hirsel_ci affected HEAD^
hirsel_ci fmt --dry-run
hirsel_ci check --changed HEAD^ --dry-run
hirsel_ci test --package runtime/hirsel-rt-reactor
```

Build and inspect `linux-arm64` or `darwin-arm64` with the same scripts.
Linux ARM64 can run under QEMU user emulation with support for the native
process syscalls. Cross-link inspection alone does not exercise Darwin.
Run the CI laws in a fresh relative workspace from the checkout root.

```bash
mkdir -p target
tools/hirsel-ci/workspace.sh target/ci-laws
"$HIRSEL" test target/ci-laws/ci --all --frozen --rerun --no-cache-write -j 2 --test-timeout 300
```

* `graph` reads every tracked `hirsel.hcfg` with the toolchain's HCFG parser.
  Nodes are package directories, so fixtures may reuse a package name.
  Edges include test and driver paths, normalized relative to the declaring
  manifest, and toolchain dependencies resolved by name. Published roots
  appear separately. An open driver slot has no concrete edge. Duplicate
  directories, ambiguous toolchain names, unresolved inheritance, cycles
  and paths escaping the checkout fail. Missing inputs remain visible as
  diagnostics and block graph and lint. Output is dependency first, with Git order
  breaking ties within each pass.
* This tree has no `hirsel.toml`. Graph discovery also reads a TOML subset
  with `[package].name`, `[workspace].members`, inline path dependencies,
  `[dependencies.name].path` and inline dev paths. Use literal strings
  without escapes. There is no registry resolver for TOML. Native gates
  require native HCFG manifests.
* `affected [BASE]` uses `git diff --no-renames --name-only -z BASE --`.
  The default is HEAD. Use a two-revision range for a committed comparison.
  Both rename endpoints participate. Stage new manifests first. The longest
  matching package directory owns a change. Workspace manifests and locks
  include members. Selection propagates to reverse dependents. Core
  declarations, workflow and CI implementation changes, and unowned
  non-Markdown inputs select all packages. Unowned Markdown selects none.
* `fmt`, `check`, `lint` and `test` accept `--changed BASE` or repeated
  `--package DIR` and an optional `--dry-run`. Without a selector they cover
  all packages. Commands run sequentially and stop at first failure.
  Formatting checks HCFG data, package sources and, for full selections,
  core signatures. Lint checks graph resolution and verifies each distinct
  selected workspace lock with `hirsel lock --frozen`. Check and test also
  use frozen resolution. Test runs packages declaring tests, two children
  per invocation, with `--rerun` and `--no-cache-write`. Empty selections, missing bodies, cached
  passes, incomplete runs and truncated reports fail. Checked refusals
  alone cannot pass. Git and gate output limits are 16 MiB stdout and
  4 MiB stderr per process. Overflow fails explicitly.
* `verify-clean --report` prints all findings and exits successfully after a complete scan.
  `verify-clean` lists and refuses tracked Rust sources, Cargo manifests
  and locks, BUCK files, Starlark modules, Buck configuration, the retired
  tool directories and workflow YAML that refers to retired build tools.
  The scan covers active workflows and native templates.
  It checks the index, including staged additions. It does not inspect
  ignored build outputs or prove that arbitrary scripts cannot launch tools.

## Inputs and locks

Use `hirsel_ci graph` to see the current packages, workspaces, edges and pins.
The graph follows pack-host staged members to the source packages used by
[its staging script](../pack-host/native/stage.sh). When the module is absent,
Git must have the pinned commit for its manifest. Run staging before
checking the host. A resolved edge does not verify a generated file or lock.

The graph maps staged paths to source packages, SDK producers and
two pinned Iroh trees. The schema fixture's missing member is supplied by
the matching contained FFI case. Graph resolution does not establish that
external inputs exist. The staging step checks this separately. The app
and dependency manifests of the schema case are staged with the contained
case's source files. Embedded runtime cases use Store, Runner and claim_rule.
An unexpected owner, path or package name stays unresolved.

Use a disposable checkout. These are explicit preparation commands.

```bash
hirsel_ci graph
hirsel_ci prepare-locks --dry-run
hirsel_ci stage --dry-run
hirsel_ci prepare-locks
hirsel_ci stage
hirsel_ci lint
```

* `prepare-locks` generates missing standalone and workspace locks offline
  using `core/vendor` and verifies them frozen. It leaves generated locks in
  the checkout. The command verifies existing untracked locks without
  overwriting them. It does not update a tracked lock.
* `stage` requires a fresh `.hirsel-ci-work`. It copies eight staged
  workspaces including runtime integration, relocates the explain lock,
  and creates the other seven offline.
  Every staged lock must pass frozen resolution. Package lint, check and test
  use these locations. Formatting uses tracked source paths.
* A trusted runner supplies `.hirsel-ci-inputs` for the tested revision.
  It contains the generated `diag_data.hirsel` from the core diagnostic
  generator, `place_sdk/` from `hirsel sdk hirsel` on the fleet holder,
  and the archive and package store below. Extract the exact public Iroh
  commits to `iroh@13a04e9d68a0035e8e04b0ef47cbf86ec788a1ad/` and
  `iroh@789df6decfc069626b97f374675d1944bd55654d/` there. The first
  supplies the native client and the second supplies the witness. The runner
  must authenticate these trees before mounting them. Directory names
  alone do not authenticate a checkout.
* Supply `quic.hpkg` from hirsel-lang/quic at
  `04920fceed397a760b9300f96c0cff878e0a1287`. The stage verifies the
  archive digest in [stage.hirsel](stage.hirsel). Populate `packages/` with
  the vendor closure and the exact QUIC 1.6.0 and platform auth roots.
  These two workspaces use the supplied store. There is no network fallback.

## Specialized gates

```bash
hirsel_ci gate --all --dry-run
hirsel_ci gate --changed HEAD^
hirsel_ci gate manifest-pin
hirsel_ci gate darwin-archive --darwin-source runtime/hirsel-rt-host-darwin
hirsel_ci gate --all
```

A dry run counts plans only. A real run attempts every selected gate and
returns failure if any failed. Changed mode takes one base commit, default
HEAD. Workflow and runner edits select every gate.

| Gate | Check |
|---|---|
| lint | Graph resolution and Git whitespace checks against the base |
| style | Native data formatting of tracked package manifests. Run `fmt` separately for source and signatures. |
| attribution | Author and committer must match the base author. Reject coauthor and generated attribution markers. CI uses the PR head, with the trusted base SHA as its comparison point. |
| file-size | Tracked files up to 512 KiB with named exceptions, 2,000 Hirsel lines or 1,000 other source lines, and the repository's existing explicit caps |
| manifest-pin | Canonical lowercase SHA-256 roots and package identity against tracked workspace and test locks. Reports pins needing offline resolution. |
| std-api-index | Compare every operation row, ordering, extensions, contracts and related links to declarations lexed from the std source list. Check std module coverage in the capability table. |
| metadata | Parse tracked locks, disallow duplicate keys and dangling edges |
| perf-smoke | Execute the native performance verdict laws uncached and require complete JSON verdicts. Measured performance budgets remain separate. |
| darwin-archive | Build the host archive, inspect the BSD member and arm64 object, require unwind and exported runtime names, and check undefined symbols against libSystem. Native linking and execution remain separate. |

## Runtime archive and bootstrap seed

Use the approved self-hosted compiler and `rt-build` from the same
integration. Build
`compiler/hirsel-runtime-build` with the self-hosted CLI in a workspace
also containing `hirsel-source` and `hirsel-macho-input`. Resolve its lock
first. Keep build output relative to the working directory. Rebuild the exec
policy above whenever the builder changes.

```bash
mkdir "$D/bin"
printf '#!/bin/sh\nexec "%s/native-ci" --hirsel-exec="%s/exec.hcfg git,hirsel,rt-build" "$@"\n' "$D" "$D" > "$D/bin/hirsel-ci"
chmod +x "$D/bin/hirsel-ci"
export PATH="$D/bin:$PATH"
for target in linux-x86_64 linux-arm64 darwin-arm64; do
  tools/hirsel-ci/kits.sh "$target" "/opt/hirsel/hosts/$target/hirsel"
done
```

`kit --target=TARGET COMPILER NEW.tar SOURCE...` launches the pinned builder
once, consumes binary stdout, and validates the target object before opening
the new output. It accepts one or more source files or directories. It never
reads an installed runtime archive. The target selects the runtime. The host
compiler is an independent input and must be executable on the intended
host. The command packages `bin/hirsel`, `lib/<sha256>/libhirsel_rt_<target>.a`, tracked
`core/core` and `core/std` files and `SHA256SUMS`. Tar headers, order,
modes, timestamps, padding and terminator are fixed. The limits are 16 MiB
per builder capture, 512 MiB per tar and 100 bytes per entry name.

For distribution, obtain the approved manifest digest independently.
`verify-kit FILE.tar MANIFEST_SHA256` checks that digest, every payload
checksum, the runtime architecture and digest directory, the exact roster and canonical tar structure. A host archive
alone lacks the complete runtime,
compiler workers, products, SDKs and installer inputs needed for a release.

## Workflows

The templates under `workflows/` are inactive. Existing workflows and
`tools/ci` still apply. Strict `verify-clean` refuses the legacy files in
this checkout. Use `verify-clean --report` for the inventory during migration.

The Linux runner builds from the checkout. Other hosts need a prebuilt
runner and matching policy in `HIRSEL_CI_DIR` with the same absolute paths
and pinned images. Package jobs also need authenticated fixture inputs under
`/opt/hirsel/ci-inputs`. The CI runner has no distribution or signing grant.
Release jobs require an independently provisioned signing launcher.
