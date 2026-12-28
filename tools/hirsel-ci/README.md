# Hirsel CI

Run from the checkout root. The program uses Git's index for membership,
the indexed blob for symbolic link targets, the working tree for regular files
and a pinned native Hirsel CLI for gates. Git metadata must be inside the
granted checkout or, for a [linked worktree](#linked-worktrees), in the one Git directory
approved at build time. The native reader rejects empty or conflicted indexes,
non-UTF-8 paths and unreadable refs. Git subprocesses handle only history
and diff commands.
The CI package has no generated build graph or separate result cache.

## Build and run

Build on Linux x86-64 with Bash, GNU tools, Python 3, Perl, GCC and the
AArch64 GNU cross compiler. Pass the staged Linux x86-64 kit directory
(containing `hirsel` and its toolchain), its matching `rt-build`
and, for Darwin, the Zig SDK's `libSystem.tbd`. Use `all` to compile the
emitter once for all three targets. A single target name also works.
Runners can supply `HIRSEL` (the executable), `RT_BUILD` and `LIBSYSTEM_TBD`
as absolute paths instead. Without them, [build.sh](build.sh) stages
the CLI with `tools/compiler-cycle native` (Linux x86-64 only) and builds
`rt-build` from `compiler/hirsel-runtime-build`, so a standard Linux x86-64
runner needs no installed toolchain. The build installs
a read-only executable copy of the runtime builder beside the target
directories for the Exec policy.

Use trusted, protected executable images and paths containing only letters,
digits, slash, dot, underscore, plus or hyphen. The build stages an offline
workspace with the checkout's `compiler/hirsel-source` and the locked `hirsel.ai/git` entry in `core/vendor`. It builds a native
emitter from a temporary copy of the frozen compiler workspace. The emitter
checks the standard library and core verifiers captured from the same checkout
so their digests match its pins even when the seed is older. The build links
the checked program to the ordinary runtime. The native entry uses one private operation
to launch each approved program via the runtime Exec helper, drain both
pipes and reap the child. The package entry uses `std.exec.output`.
The generated policy names Git,
Hirsel and the runtime builder by real path, restricts their command prefixes
and fixes the checkout and child environment. Rebuild when these change.
The first argument must approve the embedded policy and all three profiles.
[native_policy.hirsel](../ci/projection/native_policy.hirsel) generates both the approval file and
the kernel constants that embed it; the build runs it through the staged
emitter. `build.sh` is the only shell left here. Exec reads its policy when the
program is built, naming each tool by real path, so something
other than an Exec-granted Hirsel program must write the first policy, and
the runtime input list comes from `inputs runtime TARGET ordinary`. Its
`workspace`, `inspect`, `runner`, `kit` and `fixtures` modes cover the other
bootstrap steps.

```bash
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
tools/hirsel-ci/build.sh linux-x86_64
tools/hirsel-ci/build.sh all "$kit" "$builder" "$sdk"
for target in linux-x86_64 linux-arm64 darwin-arm64; do
  tools/hirsel-ci/build.sh inspect "$target"
done
D="$PWD/target/hirsel-ci/linux-x86_64"
hirsel_ci() { "$D/native-ci" "--hirsel-exec=$D/exec.hdata git,hirsel,rt-build" "$@"; }
hirsel_ci graph
hirsel_ci affected HEAD^
hirsel_ci fmt --dry-run
hirsel_ci check --changed HEAD^ --dry-run
hirsel_ci test --package runtime/hirsel-rt-reactor
```

### Linked worktrees

A linked worktree keeps its index and objects in the main clone. Approve that Git directory
when building the runner in the worktree:

```bash
HIRSEL_CI_GIT_DIR="$(git rev-parse --path-format=absolute --git-common-dir)" \
  tools/hirsel-ci/build.sh linux-x86_64
```

The image receives a read-only grant for that directory and works only in the worktree that
built it. The worktree's `.git` file must name a direct entry of `worktrees/` in the approved
directory. That entry must name this worktree and the approved directory in turn. Every other
path is refused and never opened. Without the setting, the build has no Git grant
beyond the checkout and refuses a linked worktree.

`graph`, `affected` and the other commands read the worktree's own index and staged links.
The `doc-refs` gate reads release tags from the approved directory.

Linux ARM64 can run under QEMU user emulation with support for the native
process syscalls. Cross-link inspection alone does not exercise Darwin.
Run the CI laws in a fresh relative workspace from the checkout root.

```bash
export HIRSEL="$kit/hirsel"
mkdir -p target
tools/hirsel-ci/build.sh workspace target/ci-laws
"$HIRSEL" test target/ci-laws/ci --package-store core/vendor --all --grant Fs --frozen --rerun --no-cache-write -j 2 --test-timeout 300
```

* Native commands and gates skip the retired trees that `verify-clean`
  refuses (`crates/`, `tools/buck2/` and Buck, Cargo and Rust
  files). Changes there select no package.
* `graph` reads every tracked `hirsel.hdata` with the toolchain's HDATA parser.
  Nodes are package directories, so fixtures may reuse a package name.
  Edges include test and driver paths, normalized relative to the declaring
  manifest, and toolchain dependencies resolved by name. Published roots
  appear separately. An open driver slot has no concrete edge. Duplicate
  directories, ambiguous toolchain names, unresolved inheritance, cycles
  and paths escaping the checkout fail. Missing inputs remain visible as
  diagnostics and block graph and lint. Output is dependency first, with Git order
  breaking ties within each pass.
  For a workspace member tracked as a symbolic link, the graph resolves
  the indexed target relative to the link and requires a tracked package
  inside the checkout. The package keeps its original workspace and lock.
* This tree has no `hirsel.toml`. Graph discovery also reads a TOML subset
  with `[package].name`, `[workspace].members`, inline path dependencies,
  `[dependencies.name].path` and inline dev paths. Use literal strings
  without escapes. There is no registry resolver for TOML. Native gates
  require native HDATA manifests.
* `affected [BASE]` uses `git diff --no-renames --name-only -z BASE --`.
  The default is HEAD. Use a two-revision range for a committed comparison.
  Both rename endpoints participate. Stage new manifests first. The longest
  matching package directory owns a change. Workspace manifests and locks
  include members. Selection propagates to reverse dependents. Core
  declarations, workflow and CI implementation changes, and unowned
  non-Markdown inputs select all packages. Unowned Markdown selects none.
* `fmt`, `check`, `lint` and `test` accept `--changed BASE` or repeated
  `--package DIR` and an optional `--dry-run`. Without a selector they cover
  all packages. Commands run sequentially. Test reports each failed package,
  continues through the selection and exits unsuccessfully if any package
  failed. The other commands stop at the first failure.
  Formatting checks HDATA data, package sources and, for full selections,
  core signatures. Lint checks graph resolution and verifies each distinct
  selected workspace lock with `hirsel lock --frozen`. Check and test also
  use frozen resolution. Test runs packages declaring tests, two children
  per invocation, with `--rerun` and `--no-cache-write`. It passes declared
  stream, Tasks, Clock and Random test grants, including run overrides.
  Use `test --grant Fs`, `--grant Net`, `--grant Telemetry` or
  `--grant Foreign` to approve those additional classes for tests declaring
  them. `Foreign` approves each interface the selected manifests name. The compiler applies
  each test's effective policy. Program grants and dependency authority
  do not authorize a test. Empty selections, missing bodies, cached
  passes, incomplete runs and truncated reports fail. Checked refusals
  alone cannot pass. Git and gate output limits are 16 MiB stdout and
  4 MiB stderr per process. Overflow fails explicitly.
  The compiler source, source-laws, read-source, check-library, format, core-diag, registry-check
  and cli-args suites also require one executed result for every declared
  test. The runner reads the staged manifests and lexes their test sources.
* `dev plan BASE` and `dev run BASE` serve development before landing. See
  [development runs](#development-runs).
* `verify-clean --report` prints all findings and exits successfully after a complete scan.
  `verify-clean` lists and refuses tracked Rust sources, Cargo manifests
  and locks, BUCK files, Starlark modules, Buck configuration, the retired
  tool directories and workflow YAML that refers to retired build tools.
  The scan covers active workflows and native templates.
  It checks the index, including staged additions. It does not inspect
  ignored build outputs or prove that arbitrary scripts cannot launch tools.

## Development runs

`dev plan BASE` prints what a change needs and exits unsuccessfully if something cannot be
checked here. `dev run BASE` prints the same plan and then runs it. Run it before landing
and again after a rebase, outside any landing lock.

```bash
git add NEW_FILES
hirsel_ci dev plan origin/main --grant Fs
hirsel_ci dev run origin/main --grant Fs --need local/hirsel_ci@1/main/NAME
```

`BASE` is one commit. The change is the working tree against its merge base with `HEAD`,
with deletions and both ends of a rename. Untracked files are not part of it, so a manifest
row naming one is reported as uncovered.

* Packages follow `affected`. A change also selects every package whose directory encloses it.
  Selected packages get lock, check and test runs. Each line names the
  changed file, client edge or global input that selected it.
* A run takes the packages that own a changed file first, then the other selected packages. Each
  gets its copy, lock, check and tests before the next one starts, and its `pass`, `fail` or
  `uncovered` line at once. A package that fails does not stop the later ones.
* Each `hirsel check` and `hirsel test` command may take 15 minutes, or `--limit DURATION`, such as
  `--limit 30m`. The run prints each command's work before starting it. A command that runs out of
  time leaves its package `uncovered`, with the phase it stopped in, and the run goes on.
* A package's tests run as separate commands, up to four at once. Tests without parameters share the
  first command and never receive a grant. Tests that take a capability follow, with those that can
  share a test binary together. A command builds its binaries one after another, and each costs about
  as much as 40 more tests, so a command holds at most 120 tests, less 40 for each further binary.
  The tests `--need` names lead the first command or have the next one to themselves.
  Every command keeps its own limit, output and verdict. The run prints the verdicts in the order of
  the parts, and a part that fails or runs out of time does not stop the others.
* The commands of one package run at most four tests at once between them. Compiling uses every CPU
  the runner may use. To cap the whole run, start it under a CPU list such as
  `taskset -c 0-15 hirsel_ci dev run origin/main`. Every command inherits the list and sizes its
  thread pool from it.
* The `style` gate checks the format of the package sources the change edits, not the rest of
  their packages, and of every manifest and core header.
* A package outside every workspace can only lock itself. When it has path dependencies, the run
  copies it and their closure to `target/hirsel-ci/closure/` as one workspace, locks the copy
  offline, and checks and tests it there. Each run makes a fresh copy.
* A package whose tests hold a `ReadOnlyDir` over a changed path runs only the tests that can
  receive it. A test qualifies unless every parameter is a known capability other than a
  directory. A test that takes `Exec` always qualifies, because the manifest does not say what
  the programs it starts read. When no declared read reaches the change, the plan names the
  package as `untracked` and does not select it.
* `core/std` has no lock. Its lint and check runs verify it through its users' tracked locks and
  refuse a kit whose sources differ, as described [below](#inputs-and-locks).
* The relevant gates are those a workflow runs.
* Required tests come from the manifest's sources. The native listing must agree with them,
  and the report must hold exactly one passing row for each. `--need DEFINITION` also fails the
  run, before any check starts, unless the plan includes that test.
* Tests without parameters run without grants, so Hirsel can reuse a recorded pass. Its key covers
  the retained code, toolchain, target, grants and limits. An unrelated rebase keeps the pass and a
  changed input does not. There is no other result cache. Tests with parameters always execute.
* A run prints its `candidate`: `HEAD` and a SHA-256 digest of the difference between `BASE` and the
  tracked working tree. It computes the digest again at the end, and fails if the tree changed
  meanwhile. A commit that keeps the same files does not change it. Nothing carries over from an earlier run but Hirsel's own recorded
  passes, so a run after a rebase reads its required tests and packages from the new tree.
* `binary=built` or `binary=reused` says whether a command built its test binary. The stage times
  beside it come from `--metrics`. A reused binary still executes its tests.
* `required` counts the planned tests. `unproved` counts those that failed, ran out of time or never
  started. A package without a plan line for its tests is `uncovered` instead.
* `executed` counts tests that ran now. `reused` counts recorded passes and is never fresh
  evidence. The `test` command and the gates still accept only executions.

### Exec tests

Tests that start programs run only under an approval for their package:

```bash
policy=target/tooling-exec.hdata
hirsel_ci dev run origin/main \
  --exec "tools/ci/projection/exec_laws $commit $compiler $(sha256sum "$policy" | cut -d' ' -f1) $policy cat,sh"
```

Write the policy file yourself and read it before approving it. The runner never writes one. The approval names the
package, the kit, the file's SHA-256 digest, and the file and profiles exactly as the manifest
declares them. `commit` and `compiler` are the full values that `hirsel version --json` reports for
the kit you mean to use. The runner asks its own approved `hirsel` the same question, prints the
answer as `kit`, and compares it and the digest before the tests and again before crediting them.
A kit staged from uncommitted edits has no commit, so it cannot run Exec tests. Commit the change
and stage the kit from that commit to cover them.
A missing approval, a different kit, file or profile list, a kit without an exact identity, or
one that refuses the grant leaves the package `uncovered`, with no test credited.
Exec tests always execute. `untracked=N` counts the packages with Exec tests that the plan did not
select. They are neither covered nor part of `uncovered`.

### Secret tests

A test that takes a `Secret` runs only when its package's binding is approved by name, as the
manifest declares it:

```bash
hirsel_ci dev run origin/main --grant Net --grant Telemetry \
  --secret 'core/programs/platform kek=file:fixtures/edge-ticket-kek.bin wrap'
```

The binding must be a `File` that names a tracked regular file inside the package. A binding from the
environment or a sealed credential cannot be approved here. The run passes the approval on as
Hirsel's own `--grant Secret:…` for that package alone, and the manifest still decides which tests
receive it. The runner never reads or prints the file's contents. Without a matching approval for
every Secret its tests declare, the package is `uncovered`. Secret tests always execute.

### Compiler and library changes

A change to a toolchain library, or to a part that `tools/compiler_cycle/kit-inputs.json` lists beside
its tree (such as `compiler/`, `runtime/` or `tools/sdk-dist/`), can only be judged by a kit built from
it. Stage that kit inside the checkout and
build the runner with it:

```bash
tools/compiler-cycle kit target/kit
export HIRSEL="$PWD/target/kit/hirsel"
"$HIRSEL" self-host gen-units --write
tools/hirsel-ci/build.sh linux-x86_64
```

The kit's `inputs.sha256` lists the digest of every source it was staged from, uncommitted edits
included. Its first line is the digest of the kit's `record.json`, which names the `hirsel` image and
the compiler inside it. The plan accepts the kit when the image, the compiler that
`hirsel version --json` reports and every tracked kit input agree with that list, and a run checks
them again before it reports a pass. A rebase that leaves those files alone keeps the kit.
Otherwise each input that differs is `uncovered`, and the plan prints the command that stages the kit
again. The runner names the kit by path, so a kit staged again in the same place needs no new
runner.

An installed kit gives the same evidence once the runner may read it. Build the runner with
`HIRSEL_CI_KIT_DIR` set to the directory that holds `HIRSEL`, which grants that directory read-only:

```bash
kit=$(realpath ~/.cache/hirsel/self-host)
HIRSEL="$kit/hirsel" HIRSEL_CI_KIT_DIR="$kit" tools/hirsel-ci/build.sh linux-x86_64
```

An installed kit covers a change only when it was built from the same files, so a change that is not
in it yet still needs a staged kit. A kit the runner may not read, or one without the list, cannot
tell whether it holds the change. The plan then reports the kit inputs as `uncovered` and says how to
stage a kit.

Members of the `compiler/` workspace run in place. Those that use a generated unit need the file
`gen-units --write` produces, with the digest the kit's record gives.

### Uncovered parts

A run also exits unsuccessfully when part of its plan is `uncovered`: a command that ran out of
time, a grant that is not approved, Exec or Secret tests without a matching approval, tests that need a generated fixture or a missing
input (the plan names it), a missing lock (the plan prints the command that writes it), or a changed
kit input that the kit does not hold. Check those parts with the commands above.

Tests that use a fixture workspace run in a fresh copy of it that each `dev run` stages under
`.hirsel-ci-work/`.

## Inputs and locks

Use `hirsel_ci graph` to see the current packages, workspaces, edges and pins.
Pack-host tracks all workspace members, including `pack-ops` and
`pack-runtime`. CI stages the members listed in the [workspace manifest](../pack-host/hirsel.hdata)
and verifies the tracked lock. The [native driver](../pack-host/native/driver/)
builds the generated host sources and foreign archives separately.

The graph maps staged paths to source packages, SDK producers and
a single pinned Iroh tree. Graph resolution does not establish that
external inputs exist. The staging step checks this separately.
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
  `core/std` is compiled into the toolchain and has no lock of its own. The command verifies the
  tracked lock of each package inside it that binds only `std`, then requires that lock's `std`
  row to match the manifest's name, major version and empty dependencies. It refuses a
  toolchain package that has a lock or no such user.
  `lint` runs the same verification for `core/std`. `check` then checks those packages with
  `--source-core --libraries core`, which refuses a kit whose `core/core` or `core/std` sources
  differ from the checkout. A change to either needs a kit built from the candidate; the
  installed kit fails the check and never passes it.
* `stage` requires a fresh `.hirsel-ci-work`. It stages fixture workspaces
  and isolates standalone packages nested under workspaces that do not
  list them. It copies the declared compiler sources into their toolchain
  templates and extracts the launcher's binder for the slot tests.
  It preserves tracked locks, creates missing locks offline and checks
  every staged lock frozen. A failed fixture does not prevent checking
  the rest. It names every missing input of a fixture and what produces it before copying anything.
  When Hirsel refuses a tracked lock that holds this checkout's toolchain package pins, stage says
  so: the kit was built from other sources. Use a kit built from this checkout and keep the lock.
  Package lint, check and test use these locations. Formatting
  uses tracked source paths.
  A package outside every workspace with path dependencies is staged with their closure under
  `target/hirsel-ci/closure/` instead, replacing any earlier copy.
  Use `stage --package DIR` to stage a single root from the graph's
  staged lock list with only its required inputs.
* A trusted runner supplies `.hirsel-ci-inputs` for the tested revision.
  It contains `diag_data.hirsel`, `lock_witness_data.hirsel` and
  `settings_data.hirsel` from `compiler/hirsel-cli-args/` and
  `rule_links.hirsel` from `compiler/hirsel-lsp/` after running
  `hirsel self-host gen-units --write` in a provisioning checkout.
  Staging installs these in a copy of the compiler workspace.
  Also supply `place_sdk/` from `hirsel sdk hirsel HOLDER -o place_sdk` on the
  built fleet holder. The SDK package takes its name from that directory.
  Supply the package store below. Extract the authenticated public Iroh tree
  to `iroh@006705ddb6efe15ac2cc350ede3d5ed668de6b5a/` there. Apply
  [the QUIC API patch](../tests/fixtures/iroh-quic.patch) in that input tree
  with `git apply`. The native client, witness and transport fixtures share
  that revision and resolve QUIC and multipath from `core/vendor/`.
* Run from an ordinary clone or an approved [linked worktree](#linked-worktrees).
  A `--shared` clone borrows objects from outside its grants and is refused.
* On Linux x86-64, run `tools/hirsel-ci/build.sh fixtures INPUTS` with
  `RT_BUILD` set to populate the input directory's `macho/` and
  `launcher/host/` test fixtures. The package tests also use the checkout's
  `core/programs/wasm_laws`. The pinned CLI needs its matching installed
  `core-packages` archives for packages with toolchain dependencies.
* Supply `settled/case` from the [transfer history recording](../retrospective/README.md#record)
  under the same input directory. The observer reads `settled/` as its
  read-only `evidence` fixture.

## Specialized gates

```bash
hirsel_ci gate --all --dry-run
hirsel_ci gate --changed HEAD^
hirsel_ci gate manifest-pin
hirsel_ci gate doc-refs,agent-docs
hirsel_ci gate no-new-scripts
hirsel_ci gate darwin-archive --darwin-source runtime/hirsel-rt-host-darwin
hirsel_ci gate --all
```

A dry run counts plans only. A real run attempts every selected gate and
returns failure if any failed. Names may be comma-separated. Changed mode
takes one base commit, default HEAD; `--base REV` sets the comparison point
for named gates. Workflow and runner edits select every gate.

The table order is the registry order in `policy.hirsel`. Every listing,
selection and run follows it. A gate with a workflow home must be run by that
workflow's generated YAML, in registry order, and by no other workflow;
`workflow-gates` checks this.

| Gate | Check |
|---|---|
| lint | Graph resolution and Git whitespace checks against the base |
| style | Formatting of every tracked package manifest, every `core/core` signature and each package source changed since the base. Run `fmt` for the sources a change does not edit. |
| attribution | Author and committer must match the base author. Reject coauthor and generated attribution markers. On GitHub's test merge of a pull request, the range ends at the PR head. |
| file-size | Tracked files up to 512 KiB with named exceptions, 2,000 Hirsel lines or 1,000 other source lines, and the repository's existing explicit caps |
| repo-hygiene | Tracked text files name no private home or workspace path, private repository, internal host or tailnet domain. A Python call or dict that sets `XDG_STATE_HOME` also sets `XDG_CACHE_HOME`, and a subscript assignment of it passes the caller's own through. |
| manifest-pin | Canonical lowercase SHA-256 roots and package identity against tracked workspace and test locks. Reports pins needing offline resolution. |
| std-api-index | Compare every operation row, ordering, extensions, contracts and related links to declarations lexed from the std source list. Check std module coverage in the capability table. |
| metadata | Parse tracked locks, disallow duplicate keys and dangling edges |
| perf-smoke | Execute the native performance verdict laws uncached and require complete JSON verdicts. Measured performance budgets remain separate. |
| darwin-archive | Build the host archive, inspect the BSD member and arm64 object, require unwind and exported runtime names, and check undefined symbols against libSystem. The host imports supplement the base symbols only for the runtime. Native linking and execution remain separate. |
| no-new-scripts | Every tracked Python or shell file, by `.py`/`.sh` name or by a `sh`, `bash`, `dash`, `zsh` or `python` shebang, is listed in [script_ratchet.txt](script_ratchet.txt). New, renamed or rewritten scripts fail; deleting a listed script passes and the gate names the lines to delete. Never add a line. |
| core-names | `compiler/hirsel-compiler/check_core.hirsel` reserves exactly the top-level items of each `core/core` module (LANG-7) |
| bug-classes | A discarded `try_send` in production Hirsel needs a `// wake-only:` or `// try_send-drop-ok:` reason or a `tools/hirsel-ci/data/bug_class_baseline.tsv` row. The Runner Place loop never blocks on `channel.send` to a child inbox. |
| boundaries | Tests and test-only modules stay out of the `[sources]` of `core/programs` packages |
| spec-narration | Files in `tools/hirsel-ci/data/spec_narration_clean.txt` carry no history narration, version stamps, commit hashes, dated notes or lane references |
| doc-refs | Repository paths, line numbers, Markdown links and anchors, onboarding release pins and Hirsel CLI names in documentation resolve |
| doc-registry | `docs/gated-documents.txt` names tracked files, known gates and byte caps, and every Markdown file with a Hirsel fence is registered or exempt |
| agent-docs | Commands and options taught in Markdown exist in `hirsel help --json` from the policy's CLI. Fences carry a language tag, stale phrases stay out, and agent documents stay within their byte budgets. |
| workflow-gates | Each tracked workflow's `native-ci gate` lists name exactly the registry gates homed in that workflow, in registry order. `darwin-antirot` runs `darwin-archive` and `linux-ci` runs the rest, except `file-size`. |

`file-size` has no workflow home because the tree does not pass it: compiler,
Runner, Store, std and platform sources exceed the line limit without a cap in
[file_length_ratchet.json](data/file_length_ratchet.json), and the HMAC and
KDA-HKDF vector files under `core/vector-tests/core_cases/vectors/` exceed 512 KiB. It can
move to `linux-ci` once those sources are split and the vectors are trimmed or
named in [sizes.hirsel](sizes.hirsel).

## Runtime archive and bootstrap seed

Use the approved self-hosted compiler and `rt-build` from the same
integration. Build
`compiler/hirsel-runtime-build` with the self-hosted CLI in a workspace
also containing `hirsel-source`, `hirsel-unicode-text` and `hirsel-macho-input`. Resolve its lock
first. Keep build output relative to the working directory. Rebuild the exec
policy above whenever the builder changes.

```bash
mkdir "$D/bin"
printf '#!/bin/sh\nexec "%s/native-ci" --hirsel-exec="%s/exec.hdata git,hirsel,rt-build" "$@"\n' "$D" "$D" > "$D/bin/hirsel-ci"
chmod +x "$D/bin/hirsel-ci"
export PATH="$D/bin:$PATH"
tools/hirsel-ci/build.sh kit linux-x86_64 "$HIRSEL"
for target in linux-arm64 darwin-arm64; do
  tools/hirsel-ci/build.sh kit "$target" "$host_cli_dir/$target/hirsel"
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

The templates under `workflows/` are inactive. Existing workflows still
apply. Strict `verify-clean` refuses the legacy files in
this checkout. Use `verify-clean --report` for the inventory during migration.

The Linux x86-64 runner stages its CLI and `rt-build` from the checkout.
Other hosts need `HIRSEL` and a prebuilt runner and matching policy in
`HIRSEL_CI_DIR` with the same absolute paths and images. The
three-target build still needs the Darwin `libSystem.tbd` and the ARM64 and
Darwin kits need those hosts' CLIs. Package jobs also need authenticated fixture inputs under
`/opt/hirsel/ci-inputs`. The CI runner has no distribution or signing grant.
Release jobs require an independently provisioned signing launcher.
