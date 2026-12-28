# Building and running Hirsel programs

The compiler always applies its optimizations. Release builds differ only in
omitting the frames of the smallest leaf functions. See the [language specification](spec/index.md)
for language and capability rules.

## The installation

Choose a verified command for your platform and release in the [install selector](https://hirsel.ai/docs/install/).
Open a new terminal and run `hirsel --version` to verify the version.

Each release publishes its own `install.sh` beside its archives. Set `HIRSEL_VERSION`
on the shell side of the pipe to pin the release. To move to a newer release, run
`hirsel upgrade`. Run `hirsel toolchain self-update` when the upgrade names it,
and `hirsel toolchain rollback` to select the previous release again.

The standalone installer exposes `~/.hirsel/bin/hirsel` by default. Set
`HIRSEL_INSTALL_DIR` on the shell side of the pipe to install at a specific
prefix. Use your package manager for an installation that it owns. The shipped
macOS binaries carry ad-hoc signatures. macOS may enforce quarantine and
Gatekeeper policy on files acquired through a browser.

A native installation pairs the compiler with its toolchain packages and
target shells. Keep the installation together when moving it. Linux builds
use the `direct` linker. Apple Silicon builds use `direct-darwin`, which the
compiler runs in process. A custom
C driver cannot replace the selected linker.

Each signed target archive carries the host payload in the same versioned prefix. It
includes the platform catalog, ingress, the dedicated serving pack host, the certificate
and Fleet helpers, Store and Runner, and the inputs for bounded assembly jobs.
`hirsel-host.json` lists the installed files by role and records the GNU/Linux loader
and shared libraries the machine supplies. Host startup needs no downloads after
the installer verifies and publishes the generation. See the [release contract](spec/release-statements.md#records).

Linux archives also carry `libexec/hirsel/hirsel-confine`, an optional launcher that isolates
one `Exec` helper. Nothing starts it for you. See
[how to install and run it](../runtime/hirsel-confine/README.md#where-it-is-installed).
macOS archives do not carry it.

The toolchain packages are package archives in `core-packages/<name>-<major>.hpkg`, listed in [`core/programs/toolchain-packages.hdata`](../core/programs/toolchain-packages.hdata): `store@1`, `runner@1`, `platform@1`, `claim_rule@1`, `reservation@1`, `fleet_kernel@1`, `runner_driver@1`, `jwtbind@1`, `lease_directory@1`, `registry_policy@1`, `replay@1`, `telemetry@1`, `source@1`, `hcompiler@1`, and `workspace_analysis@1`.

Bind a bundled library by major version in `hirsel.hdata`, for example
`("runner", Toolchain(package: "runner", major: 1, authority: []))` in `dependencies`.
The installed prefix supplies its toolchain dependencies.

The WebRTC stack, WebTransport, MoQ, SFrame and the media packages are published from the
[realtime repository](https://github.com/hirsel-lang/realtime) as `hirsel.ai/<name>`.
[QUIC](https://github.com/hirsel-lang/quic) and [HTTP/3](https://github.com/hirsel-lang/h3)
are published as `hirsel.ai/quic@3` and `hirsel.ai/h3@6`.
Add [`hirsel.ai/cli`](https://github.com/hirsel-lang/cli),
[`hirsel.ai/certs`](https://github.com/hirsel-lang/certs), and
[`hirsel.ai/mcp`](https://github.com/hirsel-lang/mcp) as package dependencies.

See section 2 of [Packages](spec/packages.md). The toolchain build packs
each one from its directory under `core/programs/`, binding its dependencies by major.

`hirsel version` shows the local installation and `hirsel version --json`
reports the same facts for scripts. On a managed prefix, use `hirsel upgrade
--check` to discover a release or `hirsel upgrade --dry-run` to see the asset,
checksum and target prefix. These options leave the installation untouched.
Plain `hirsel upgrade` installs the selected release next to the current one
and switches to it atomically. Programs and language servers already running
keep the release they started from. An interrupted upgrade is completed or
rolled back by the next installer or upgrade in that prefix.

The standalone prefix holds the launcher at `bin/hirsel`, one compiler per
installed release under `toolchains/<tag>/<host>/<archive-sha256>/`, and
installer state in `.install/`. Add the prefix's `bin` directory to PATH.
The launcher verifies the selected generation against the signed record
and holds its lease through compiler execution.

The installer's private worker (`hirsel-install`) and public launcher
(`hirsel-launcher`) are Hirsel programs under
[`tools/distribution/programs/`](../tools/distribution/programs/) that carry the
signed release reader. `hirsel-install install` verifies the signed record,
installs the launcher and probes the staged compiler before activation;
`hirsel-install uninstall --quiesced` removes an installation it owns. Stage
them with a self-hosted compiler from the same checkout as described in
[the SDK distribution guide](../tools/sdk-dist/README.md#standalone-installer-and-launcher),
and see the [CLI contract](spec/cli.md#toolchain-version-and-upgrade) for exits
and release selection.

`hirsel --version` prints the toolchain version and short source commit, the
compiler identity and registered runtime archive identities by target.
`hirsel env` reports the compiler, installed root, package cache, target and runtime a
request would use; `--json` prints the same as JSON and `--target` selects another
target's runtime. Its `writer` names the compiler and command-line program together: two
installations with the same `writer` build the same source to the same code.

### Windows 11 with Ubuntu on WSL2

WSL2 is pending a Windows desktop smoke test. Install Ubuntu from PowerShell,
then run the Linux installer inside Ubuntu with a tag that publishes an asset
for the guest architecture. Keep your project and writable Store under `~/src`.
Follow the [PowerShell and Ubuntu steps](FAQ.md#ubuntu-on-wsl2).

### Compiler identity

The native compiler stages its launcher and companion toolchain together.
The self-host stage records the source and shell digests in `record.json`.
The native plan identifies the target, runtime policy, linker and tools.

A Mach-O's `LC_UUID` is a SHA-256 prefix of the linked image and the ad-hoc code
signature hashes its pages, so both follow from the bytes.

`hirsel help` lists the commands and `hirsel help <command>`, `COMMAND --help` or
`COMMAND -h` prints one command's options. A command name that is not in that list
exits 2 with `hirsel: unknown command`.

## One program, several platforms

Give callers one target-neutral interface. Inside the backend, `match target.os`
**directly** to call the Linux or macOS implementation. Hirsel checks every arm
and keeps only the arm for the build target.
A match on a [run-time value](../core/std/api/target.md) (even a sum variant
created by the backend) does not prune the other platform's calls.

For native code, declare the same foreign interface and give each target its own
archive. Run `hirsel inspect . --foreign-header MODULE` with the foreign module's
full path. The current package must declare the foreign interface. Generate the C
header before building the target archive. For a macOS SDK or system-library
availability refusal, see [Foreign code](spec/foreign.md).

A granted module needs no archive row on a target that reaches none of its
functions. See [`target.os` and foreign reach](../core/std/api/target.md) for the
branching rules and `target.unsupported`.

## Start a program

```sh
hirsel new app
cd app
hirsel check
hirsel test --all
hirsel run
hirsel build
./program
```

A package is a directory with a `hirsel.hdata` that lists its `.hirsel` files. `check`, `test`, `run` and `build`
default to the current directory. `new` creates a runnable `src/main.hirsel`, a test in
`tests/tests.hirsel` and its limit in `hirsel.hdata`. With `--lib` it also creates
`src/lib.hirsel`. See [Package layout](packages.md#package-layout).
`hirsel check DIR` checks every definition and declaration in it; `--json` prints one
versioned document whose `result` holds the outcome, diagnostics, incomplete features, and
resource refusals; `hirsel build DIR --json` prints the same document with the build's `native`
output added. `hirsel fix DIR` applies the diagnostics' safe fixes, checking each round before it writes it; `hirsel fix DIR --dry-run` checks the same rounds and writes nothing. When the compiler refuses
code it prints a short rule code; `hirsel explain RULE` prints the rule and a refused
example, and `hirsel explain --list` lists them all.

`hirsel fmt PATH...` formats in place. Each path is a file or a directory; a directory
stands for every `.hirsel` file in its tree. `--check` takes the same paths and walks them
the same way. A source refusal prevents writes to the whole batch.
If the formatter cannot lay out a valid file, it names the line and the reason, writes
nothing and exits 70.
`hirsel fmt --stdin` reads one source from standard input and sends formatted bytes to
standard output. `--check` exits 1 when the input differs from its formatted form (listing
differing paths for a file or directory, and writing no formatted bytes for stdin). Use
`--signatures` for core declarations that omit function bodies.

## Try a local checkout of a published dependency

Suppose `app` depends on the published package `fixture.test/wrap@1`, and
`wrap` has a floor edge to `fixture.test/json@1` tested at `1.0.0`. To try
an unpublished change to `json`, put the checkout next to `app` inside the
workspace and list both directories in the root `hirsel.hdata`.

```hdata
pkg_v1.Workspace(members: ["app", "json"])
```

Keep `name: "fixture.test/json"` and major `1` in `json/hirsel.hdata`. Give
the edited checkout a distinct version such as `1.0.1`. A different content
root can replace the tested root of a floor edge if the member's version is
a release at or above the bound version. For major `0`, the minor version
must also match. The member must satisfy every incoming edge.

Keep the published `wrap` binding in `app/hirsel.hdata`. Hirsel resolves
`wrap`'s edge to the workspace member by package identity. If `app` also
imports `json` directly, bind that alias with `Path`. The path is relative
to `app/hirsel.hdata`.

```hdata
("json", Path(package: "fixture.test/json", major: 1, path: "../json", authority: []))
```

Run `hirsel check app` from the workspace root to check `wrap` against the
checkout and regenerate `hirsel.lock`. Run `hirsel check app --locked` to
verify that the lock records that resolution. Restore the original manifests
and lock when finished with the local checkout.

Offline `hirsel pack` writes exact edges. An exact edge accepts only its
pinned content root. If `wrap` pins a different root, Hirsel refuses the
override and names the exact pin. To use the local checkout, add `wrap` as
a workspace member, make `app`'s binding to `wrap` a `Path` binding, and
make `wrap`'s binding to `json` a `Path` binding too. To keep using a
published `wrap`, republish it with a floor edge that accepts the member's
version. [Workspace resolution](spec/packages.md#5-resolution)

## Build and run

`hirsel build DIR -o OUT` builds a native executable from the definitions that
`main` reaches. `hirsel run DIR [-- arguments...]` builds and runs it. What follows
`--` reaches the program byte for byte, so it need not be UTF-8 when `main` takes `RawArgs`
([PROG-3](spec/programs.md#prog-3-entry)).
Use `--release` to omit the stack frame of a leaf function that cannot fail, calls
nothing and uses no stack. Profilers and debuggers unwind through such a leaf with its
call frame information. Release and development builds share the saved code of every other
function, and each profile keeps its own finished executable. You can omit the root limit in either profile. To set a budget
on a source build, pass `--set build.root_limit=BYTES` or specify it in the
manifest. The command line wins when both are set. A limit below the entry charge fails with `build root limit below entry charge`.

See the [output kinds](spec/cli.md#output-kinds) for the separate Wasm contract.

```sh
hirsel build app --release --set build.root_limit=1048576 -o hello
hirsel run app --dir . --grant Stdout -- input.txt normal
```

Remote builds require `--release` and one grant-free x86-64 Linux executable
without foreign code. Configure [one trusted builder](spec/cli.md#remote-compilation)
and its HTTPS Depot. Supply the runner token through `HIRSEL_BUILD_REMOTE_TOKEN`.
The builder can see the checked program, including literals and names. Keep the
[builder and Depot](remote-build-runner.md) private to the people who may read it.

```sh
hirsel build app --release --set build.root_limit=1048576 --remote https://builder.example -o hello
```

The client sends a checked recipe closure to the builder. Omit `--remote`
to build locally.

`main` receives its authority as parameters ([entry grants](spec/capabilities.md#cap-4-entry-grants)).
`--dir PATH` grants a confined directory, one per Dir parameter in order, and
`--grant KIND` grants `Clock`, `Random`, `Stdout`, `Stderr`, `Stdin`, `Process`, or
`Tasks`, as well as parameterized rules for `Net` (TCP/UDP/TLS/Resolve and Unix-domain
sockets, [Net sockets](spec/net.md)), `Env` ([Env](../core/std/api/env.md)), `Secret`,
`Cred`, `Foreign`, and `Exec` (run `hirsel help run` for exact syntax). A run missing grants
does not start (guest status 103) and names every ungranted parameter at once, one
``not started: grant `NAME` ...`` line each in parameter order; an ungranted `Foreign`
interface is refused before native code is emitted, one `not granted: Foreign[D]` line per
interface. A built executable run directly, whose `Net` `Resolve`, DNS-named STS `Cred` or
`Compiler` grant needs a service only the launcher supplies, refuses the same way and asks
to be started with `hirsel run` or `hirsel launcher run`
([launcher services](spec/launch.md#launcher-services)). Everything after `--` is passed
to the program as `Args`.

See [program grants in HDATA](spec/hdata.md#grants) for manifest grants and
their command-line rules. If any `main` parameter lacks a grant, `hirsel build`
exits with status 2 before writing the executable and names each missing
parameter in declaration order. Supply grants through `Program.grants` in
`hirsel.hdata`, or pass `--dir` and `--grant` when no manifest grants are set.
When assembling with `--recipe`, use a recipe that binds each required grant.

`hirsel run` exits with the guest's status ([PROG-3](spec/programs.md#prog-3-entry)):
0 for `Ok(())`, `s` for `Error(Exit(status: s))` with `s` from 1 to 100 or
104 to 255, 1 for any other `Error`, 101 for a failure, 102 for a run stop and 103
when the program could not start. A program that a signal ends exits `run` with 128
plus the signal number, which an `Exit` of 129 or above can equal. A `main` that
returns `Error(e)` writes `e` as Hirsel source after `error: `, with every `Secret[T]` shown as `[secret]`; an `Exit` writes nothing.
For every nonzero status, `run` adds one stderr line naming the outcome, so
`Error(Serve(Configuration))` ends with `error: Serve(Configuration)` and
`hirsel: main returned an error, exit status 1`. A directory grant that cannot be
opened stops the program before `main` with guest status 103 and
``not started: directory grant `PATH` (RESOLVED): ERROR``, where the resolved path
appears for a `ScopedDir` grant. A `UnixRoot` directory of a `Net` grant that cannot be
opened stops it the same way, with
``not started: socket directory grant `LABEL` (PATH): ERROR``.
On Linux, a program whose working directory lacks search permission for it still starts
with its `.` grant. The grant holds that directory, so each use of it is denied.

`--target` defaults to the host. Cross-build with `hirsel build` and run the
result on its target. Local `run` requires the host target. `hirsel test --target`
links the other Linux target's tests and
[runs them through `binfmt_misc`](spec/cli.md#native-build-options).

## Call compute from a native host

Ordinary native builds refuse `--emit staticlib`. Under `--product compute`,
standalone `hirsel` encodes both freestanding Wasm32 modules
([Wasm compute](spec/cli.md#wasm-compute)) and experimental
[native compute libraries](spec/sdk.md#native-compute-library) directly, with
no separate compute kit or Wasm engine:

```sh
hirsel build DIR --product compute --emit staticlib --target x86_64-unknown-linux-gnu -o OUT
```

A native library takes stateless scalar `u64` exports on
`x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`, writing
`libhirsel_compute.a`, `hirsel_compute.h` and `compute.json` to `OUT`. It
refuses stateful exports. A Wasm32 module takes stateful exports and any codec
types, and `hirsel sdk ts DIR --target wasm32-unknown-unknown -o OUT` writes it with
[TypeScript bindings](spec/sdk.md#freestanding-compute-bindings).
`hirsel sdk swift --product compute` refuses Compute bindings. Without
`--product compute`, `hirsel sdk swift` builds an embedded Place package when a
registered Apple toolchain is installed. Check the
[qualification table](spec/sdk.md#native-compute-qualification) and
[Embedding](spec/embed.md#emb-8-refusals) (including `aarch64-apple-ios` and
`aarch64-apple-ios-sim` `embed-runtime` availability) before shipping on a
target.

## Record and replay

On Linux x86-64, `hirsel run PACKAGE --record PATH` captures a tape of a qualified
standalone program, `hirsel test … --record PATH` one selected test, and
`hirsel tape replay PATH` replays either. On a local build or run,
`--set build.recording=true` selects the recording shell with capture initially off.
Neither `--release` nor a runtime path enables recording. See
[recording builds](recording.md#recording-builds) for supported programs, exit codes
and diagnostics. Use `hirsel test --all app --laws` to
observe law outcomes without a tape.

## Symbolize a runtime panic

The shipping native runtime prints a raw backtrace when `RUST_BACKTRACE=1` or
`RUST_BACKTRACE=full`. Save the panic output and keep the exact executable that
produced it, including its ELF build ID or Mach-O UUID.

```sh
RUST_BACKTRACE=full ./program 2>panic.txt
hirsel prof symbolize panic.txt ./program
```

This works offline. Hirsel checks the image identity, adjusts the return PCs,
and prints functions and source locations, including inline calls when DWARF
records them. It leaves PCs outside the executable unresolved. The native
unwind can stop at the first generated Hirsel frame.

On Linux, startup saves the main executable's load bias and up to 64 bytes
of GNU build ID. If the ID is absent or larger, the panic log contains
only the bias and raw PCs. This includes images without an ID.
`prof symbolize` refuses these logs and any executable with a missing or
mismatched ID.

For binaries with detached symbols, keep the matching DWARF alongside the
executable (`.build-id/` on Linux, `.dSYM` on macOS).

## Run tests

```sh
hirsel test --all app
```

`hirsel test` discovers each `@test` function ([test functions](spec/programs.md#prog-4-tests))
in the package and runs each execution in its own process. A package whose
`hirsel.hdata` has a [`tests: Some(Tests(…))`](spec/hdata.md#tests) entry, as the scaffold
from `hirsel new` does, runs under that configuration. It refuses a test root limit,
`--dir` or competing `--grant` values on the command line.
Without that entry, `--set tests.root_limit=BYTES` is required and `--dir`
and `--grant` configure capabilities as for `run`. Each test receives only the grants its
parameters take.

`--filter TEXT` selects tests whose full definition path contains TEXT.
`--exact DEFINITION` matches a full path such as `local/app@1/tests/test_twice`. Repeat
`--exact` to select multiple paths. Repeated `--filter` options match any of their
substrings. When you use both options, only exact paths matching a filter
are selected. Each filter must match at least one of the eligible paths.
An unmatched filter stops the command with status 2 before any test runs.
`--group NAME` runs the tests that `tests.runs` puts in that [group](spec/cli-tools.md#test-groups).
Other runs leave them out and name them.
`--test-timeout SECONDS` bounds each test's execution. An earlier failure does
not stop later tests unless `--fail-fast` is given, and no matching test exits 2.
A failing row names the outcome (`returned an error, exit status N`, `failed`,
`stopped`, `did not start` or the terminating signal), then the test's stderr, and
the lines below it repeat the test's stdout and give a `repro:` command that reruns
that test alone at its seed with the same settings. `--failed` reruns what failed last
time and `--list` prints the selection without running it
([selection and scheduling](spec/cli-tools.md#test-selection-and-scheduling)).
Each row says `cached` or `executed`. See [test rounds and explanation](spec/cli.md#test-rounds-and-explanation)
for pass lookup, forced execution and seed options. Use `-j N` to run tests in parallel.

`hirsel test --all app --laws` adds a strength column (held, truncated, vacuous, …) beside pass
and fail, each test's `sometimes` counts and the tripwires it reached, and after a full run
the package's tripwires no test reached ([law table](laws.md), [reach](laws.md#tripwire-reach)).
Reach is reported only: it never changes a verdict or the exit status. `--locked` keeps its
package meaning.

Additional CLI commands cover package workflows (`add`, `update`, `audit`, `lock`, `fetch`,
`pack`, `publish`, `--locked`, `--offline`, `--frozen`; [Packages](spec/packages.md)), inspection and
profiling (`inspect`, `prof`, `explain primer`; [Profiling](spec/profiling.md)), resident builds
(`serve`), SDK generation and RPC calls (`sdk ts`, `sdk json`, `sdk hirsel`,
`sdk swift`, `sdk swift-remote`, `sdk rust-remote`, `sdk ts-protocol`, `sdk rust-protocol`,
`call`), Store inspection, verification, backup and restore ([Place Store](place-store.md#backup-restore-and-operator-commands)),
and platform hosting (`up`, `launcher run`, `deploy`, `op decide`, `manifest show`;
[Deploy](DEPLOY.md), [Host bounds](launch-settings.md#host-places-running), [Launch](spec/launch.md), [CLI](spec/cli.md)).

## Compiler resource limits

When a program exceeds an implementation ceiling — parser nesting depth, type
size, or the number of instances one entry reaches (65,536 by default) — `hirsel check`,
`build`, `run` and `test` report a resource refusal ([program limits](spec/programs.md)) and exit **2**. A rule refusal exits **1**, also when `check` finds a limit too. In `--json`
mode `error.code` is `compiler_resource_refused`, and `check` and `build` list the refusals in
`diagnostics` with kind `resource`. Set `--set build.native.instance_limit=N` to
choose the count for a source-native entry walk in build, run or test.
Recursive type growth keeps its separate bound. See
[internal compiler limits](implementation/compiler-limits.md) for each one.
