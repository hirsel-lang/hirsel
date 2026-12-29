# Native SDK and distribution CLI

Build on Linux x86-64 with the self-hosted Hirsel compiler and GNU binutils.
The [staging program](../distribution/stage/main.hirsel) reads package manifests,
copies their declared program and test sources, and embeds the signed fixture corpus
in the test module. The SDK and release binaries use target shells and
a descriptor-based host built from Hirsel sources. Staging checks the host
exports against the generated foreign header. Set `RT_BUILD` to an absolute path
to reuse an existing [bare runtime compiler](../../compiler/hirsel-runtime-build/README.md).
Otherwise staging builds it in the new workspace.

The SDK laws run in the built workspace. `tools/sdk-dist/build.sh --install "$cli"`
exercises the signed installation and rollback cases against an existing kit, and
`tools/toolchain-dist/fixtures/verification.py` runs the catalog cases. Cross builds
need a staged target shell for each target and AArch64 binutils for Linux ARM64.
The kit test requires QEMU user mode with openat2 support.

```bash
export HIRSEL=$HOME/.hirsel/bin/hirsel
export HIRSEL_CACHE_DIR=$HOME/.cache/hirsel
work=$(mktemp -d "$HOME/.cache/hirsel-scratch/sdk-dist.XXXXXXXX")
export TMPDIR=$work
repo=$PWD
cli=$work/linux/hirsel-sdk-dist
bounded() {
    "$repo/tools/host/run-consumer-bounded/run-consumer-bounded" --stats -- env \
        PATH="$PATH" HIRSEL="$HIRSEL" TMPDIR="$TMPDIR" HIRSEL_CACHE_DIR="$HIRSEL_CACHE_DIR" "$@"
}
bounded tools/sdk-dist/build.sh "$work/linux"
(cd "$work/linux/source" && bounded "$HIRSEL" test cli --all --grant Tasks --frozen -j 2 --test-timeout 300)
bounded tools/sdk-dist/build.sh --install "$cli"
bounded node tools/sdk-dist/release.test.mjs "$work/linux/hirsel-release"
rt=$work/linux/source/rt-build
bounded RT_BUILD="$rt" SDK_ARCH=arm64 tools/sdk-dist/build.sh "$work/arm"
bounded RT_BUILD="$rt" SDK_ARCH=darwin-arm64 tools/sdk-dist/build.sh "$work/mac"
bounded QEMU_AARCH64="${QEMU_AARCH64:-qemu-aarch64-static}" \
    tools/sdk-dist/build.sh --kit "$work/linux" "$work/arm" "$work/mac"
```

Qualification inspects both executables for each architecture, requires static
Linux links and libSystem alone on Darwin, then signs and verifies a local
three-host archive inventory. Each Linux signer checks the other architecture's
signature and rejects a modified one. Darwin execution needs an Apple Silicon Mac.

The standalone `hirsel-release` tool signs and verifies [release statements](../../docs/spec/release-statements.md)
and documentation manifests. Use a raw 32-byte root public key and an owner-only
Ed25519 PKCS#8 DER file for signing. The tool reads regular files and refuses symlinks
at the input filename. Archive verification streams the signed host's exact bytes.
The SDK build and `self-host stage --distribution hirsel-release` produce the same
commands from `release.hirsel`; only the file access differs.

Build the candidate signer separately on the qualification host with
`tools/sdk-dist/build.sh --candidate /absolute/path/to/hirsel-candidate`.
Run `hirsel-candidate TAG` in a fresh directory containing `candidate.json`.
It validates the schema and tag, signs the exact payload, prints its digest
and creates `root.pub`, `grants.json` and `catalog/`. The private keys stay
in memory. The x86-64 SDK build includes this signer for the installer smoke test.

## Standalone installer and launcher

From the repository root, use a self-hosted compiler and launcher shell built
from the same checkout. Each stage writes the named program into the output
directory. Publish only the installer and launcher as release assets.

```bash
for program in hirsel-install hirsel-launcher hirsel-release fault-worker
do
    "$HIRSEL" self-host stage --distribution "$program" --out target/programs
done
node tools/self-hosting/dist-install.test.mjs "$HIRSEL" --programs target/programs
```

`hirsel-install install --prefix PATH --version TAG` verifies the signed
archive and launcher before creating a prefix. It installs the launcher at
`PATH/bin/hirsel`. Add that directory to PATH to use the selected compiler.
Use `--dry-run` to print the proposed installation or `--check` to check the
active record. Stop users of the prefix before running `prune --quiesced`
or `uninstall --quiesced`.

The launcher accepts `+SPEC` before compiler arguments. The
[CLI specification](../../docs/spec/cli.md#toolchain-selection) covers
selection order, the `toolchain` commands and `upgrade`.

Only `fault-worker` accepts a qualification root and mirror directories.
Invoke `qualify ROOT GRANTS CATALOG ASSETS --` followed by launcher arguments,
or by `--as-worker` and installer arguments. The optional leading
`--hirsel-fault-controller` reads a binary plan from standard input and
reserves standard output for controller frames.

## Commands

Use paths relative to the working directory. Supply the public root separately
from the mirror. The mirror contains signed `keys.json` and `tags/TAG.json`.
Create the empty manager directory with mode 0700. Record IDs are the digest
printed by `verify-catalog`. A dash requires an empty default. Activation and
rollback compare the previous head under the manager lock.

```text
hirsel-sdk-dist dist test-keys DIRECTORY [stable]
hirsel-sdk-dist dist approve DECISION TAG COMMIT NOW
hirsel-sdk-dist dist publish ROOT_HEX KEYS_JSON SIGNING_KEY TAG COMMIT ISSUED MIRROR
hirsel-sdk-dist dist verify-release ROOT_HEX MIRROR TAG COMMIT
hirsel-sdk-dist dist verify-host HOST RELEASE_DIR COMMIT
hirsel-sdk-dist dist assemble HOST RELEASE_DIR COMMIT ARCHIVE_NAME
hirsel-sdk-dist dist verify-catalog ROOT_HEX MIRROR TAG HOST
hirsel-sdk-dist dist resolve-tagged ROOT_HEX MIRROR CORE HOST HOME NOW
hirsel-sdk-dist dist install ROOT_HEX MIRROR TAG HOST HOME ARCHIVE
hirsel launcher run hirsel-install-mirror -- ROOT_HEX MIRROR TAG HOST HOME ASSETS
hirsel-sdk-dist dist activate ROOT_HEX MIRROR TAG HOST HOME EXPECTED_ID_OR_DASH
hirsel-sdk-dist dist rollback ROOT_HEX MIRROR TAG HOST HOME EXPECTED_ID
hirsel-sdk-dist dist gc ROOT_HEX MIRROR TAG HOST HOME
hirsel-sdk-dist dist assemble apple STATICLIB_DIR PACKAGE OUTPUT
hirsel-sdk-dist dist assemble darwin-arm64 RUNTIME_ARCHIVE OUTPUT
hirsel-sdk-dist dist assemble wasm MODULE.wasm PACKAGE OUTPUT
hirsel-sdk-dist sdk generate ts|js|rust SDK_RESPONSE N_PLACE OUTPUT
hirsel-sdk-dist sdk client OUTPUT
hirsel-sdk-dist sdk ts-protocol --output OUTPUT
```

Use `test-keys` only for disposable local catalogs. It prints a root and creates
a signed authorization and owner-only signing key. `approve` checks the six
qualification rows independently. `publish` verifies the three host archives
in the working directory and writes a signed local catalog. `verify-release`
checks that catalog and its checksum inventory against the archives.

For compiler qualification, `resolve-tagged` reads an initialized manager and
a signed catalog. Pass a MAJOR.MINOR.PATCH core and the current Unix time in
seconds. It returns the canonical tag and record digest to pin for the launch.
The command checks cached stable and pre tags before reading the mirror.
It verifies the latest pointer and its matching tag if neither spelling exists.

The x86-64 Linux build also produces `hirsel-install-mirror` with the installed
compiler's host runtime. Only this executable receives network grants.
Pass a relative flat directory or an HTTPS base on port 443 as `ASSETS`.
The HTTPS client uses system trust and refuses redirects. The signed catalog
determines the archive name, size and digest. Repeat the command to resume
an interrupted transfer. Installation and activation are separate operations.

Use `verify-host` to check the compiler digest, registration, host roles and
library floor without publishing an archive. Assembly applies the same checks.
Install verifies the signed size and digest, stages read-only executable
files and relative links, and compares the candidate descriptor to the sealed
compiler bytes. It runs the staged binary so the candidate can locate its
products relative to its executable. Each probe has 120 seconds and 64 KiB of
output. Version, target, physical installation path and registered core and
std products must agree before the generation becomes visible. GC retains
the active, previous and leased generations. Activation and rollback stage
a relative symlink before updating the signed record selection. They atomically
replace `HOME/current` under the lock. If interrupted after the record update,
repeat the same command to repair the link. The offline manager still
requires its signed local mirror for each command.

Ask the live executable for its SDK response. It pairs a layout-14 Describe with
one argument limit per exported entry. A saved Store description has no limits.

```sh
printf %s hirsel.sdk.entries | ./place --hirsel-n-place=16777216 --hirsel-preview > sdk.bin
```
Use the same allowance in `sdk generate`. Both web commands publish an ES
module package with TypeScript declarations and a shared sibling client.
Rust packages share an offline content-addressed kernel with an optional Tap module.
Copy the whole parent directory to a consumer.

## Live checks

Use Node with TypeScript stripping, TypeScript 5.9 and Node types. Set `TSC` to the TypeScript executable.
Set `TYPE_ROOTS` if the Node typings do not sit next to TypeScript. Set
`HIRSEL_CONFIG_EXPORTER` to the native config exporter for this compiler.

```bash
bounded env TSC="$TSC" tools/sdk-dist/build.sh --smoke "$cli"
bounded target/runtime-tools/host target/runtime-tools/driver sdk-frames "$HIRSEL" "$cli"
```

The smoke check builds an HTTP Place, compiles its generated declarations
under strict TypeScript and exercises tuple JSON, defaults, direct calls,
403 refusal markers and subscriptions. It covers tuple cases and
optional HTTP input while keeping result and binary types strict.
The declarations must also refuse wrong Place options, live-view reads of opaque or
undeclared slots, and saved-call arguments nobody asked for.
The Place's `corpus.edge` entry carries keyword fields, the reserved `h_`
prefix, a nested module path and a type named like one the native SDK
declares. Without `--hirsel-describe` the Place answers one call through
the runner's dispatch, so the consumer calls the actual handler with
generated keys and codecs and checks the reply and the `NoEntry` and
`Malformed` refusals. The check then changes the handler's signature and
regenerates into a fresh destination. The new caller works, the old caller
is refused, the identical tree is reused and the old destination is refused
unchanged.
It installs three signed synthetic releases, executes a relative link,
rejects a fourth candidate with the wrong version, checks stale activation
and tampering, rolls back and collects.
A shared generation lease blocks collection until the holder releases it.
It also builds a real Wasm export and calls it, measures the combined scalar
index and codec under 32,768 bytes, and assembles the Darwin arm64 runtime.
The compiler can't build the macOS arm64 Compute library, so the smoke check
doesn't build one. To check the Compute XCFramework, pass a directory after
`--smoke "$cli"` containing the digest fixture's prebuilt `apple/` static library
output, `digest.wasm` and the Darwin arm64 runtime archive `runtime.a`. Then every
Apple check in the [native consumer checks](../toolchain-dist/ready/consumers.hirsel)
runs and must pass. Without that directory the last line is
`not run: Apple Compute library (this compiler can't build it)`, and the run is
no evidence for the Apple library or its XCFramework.
The Compute library is freestanding. Its archive, matching header, descriptor,
Mach-O export and [expected plist](DigestCore.plist) are checked on Linux. Running Swift requires a Mac.

The frame check generates bindings from Runner's shared Describe fixture.
It runs the frame vectors and client laws against the generated modules,
including direct and SSE `Forbidden`, durable key reuse, committed outcomes,
and WebSocket 4403 `ConnectDenied`. Runner then decodes and checks the exact
bytes of 10,000 JavaScript frames against its native sequence.

The corpus check is `core/tools/client_corpus`; its README writes the Exec
policy that pins `$cli` as `sdk-dist` next to the compiler and Node:

```bash
hirsel run core/tools/client_corpus --offline --grant Stdout --grant Stderr \
    --grant Tasks --grant Clock --grant "Exec=target/client-corpus/exec.hdata hirsel,sdk-dist,node" --dir . -- \
    --root "$PWD" --check --node --control all
```

It records a new Runner corpus, replays it through the client kernel and runs the
generated runtime with it. It uses loss and retry to exercise client-owned
positions. The controls introduce individual faults in the generated JavaScript
and require the replay to reject each one.
