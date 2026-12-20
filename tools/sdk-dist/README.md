# Native SDK and distribution CLI

Build on Linux x86-64 with the installed Hirsel compiler, GCC, Clang and LLVM 21.
The SDK and release binaries share a bare Hirsel runtime and a descriptor-based
host built from Hirsel sources. Staging checks the host exports against the
generated foreign header. Set `RT_BUILD` to an absolute path to reuse an existing
[bare runtime compiler](../../compiler/hirsel-runtime-build/README.md).
Otherwise staging builds it in the new workspace.

The native test runs the complete SDK law suite with the compiler's simulator,
then checks the bare binaries with the transactional installer and catalog tests.
Cross builds require AArch64 GCC and the macOS 26 SDK. Point `SDK_LIBSYSTEM`
at the SDK's libSystem stub and `SDK_FRAMEWORKS` at its Frameworks directory.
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
bounded tools/sdk-dist/test.sh "$work/linux"
bounded node tools/sdk-dist/release.test.mjs "$work/linux/hirsel-release"
rt=$work/linux/source/rt-build
bounded RT_BUILD="$rt" SDK_ARCH=arm64 tools/sdk-dist/build.sh "$work/arm"
bounded RT_BUILD="$rt" SDK_ARCH=darwin-arm64 SDK_LIBSYSTEM="$SDK_LIBSYSTEM" \
    SDK_FRAMEWORKS="$SDK_FRAMEWORKS" tools/sdk-dist/build.sh "$work/mac"
bounded QEMU_AARCH64="${QEMU_AARCH64:-qemu-aarch64-static}" \
    tools/sdk-dist/kit.test.sh "$work/linux" "$work/arm" "$work/mac"
```

Qualification inspects both executables for each architecture, requires static
Linux links and libSystem alone on Darwin, then signs and verifies a local
three-host archive inventory. Each Linux signer checks the other architecture's
signature and rejects a modified one. Darwin execution needs an Apple Silicon Mac.

To run the Buck corpus gates, prepare the checkout and select the installed
compiler. The host builds the SDK with that compiler. Each gate stages the
matching core sources from the Git commit recorded in its hirsel-build.json.

```bash
.buck2/bin/buck2 test -c hirsel.sdk_compiler="$(realpath "$HIRSEL")" //:core-client-corpus //:core-client-corpus-rust
.buck2/bin/buck2 test -c hirsel.sdk_compiler="$(realpath "$HIRSEL")" //:test-release-catalog
```

The standalone `hirsel-release` tool signs and verifies [release statements](../../docs/spec/release-statements.md)
and documentation manifests. Use a raw 32-byte root public key and an owner-only
Ed25519 PKCS#8 DER file for signing. The tool reads regular files and refuses symlinks
at the input filename. Archive verification streams the signed host's exact bytes.

Build the candidate signer separately on the qualification host with
`tools/sdk-dist/build-candidate.sh /absolute/path/to/hirsel-candidate`.
Run `hirsel-candidate TAG` in a fresh directory containing `candidate.json`.
It validates the schema and tag, signs the exact payload, prints its digest
and creates `root.pub`, `grants.json` and `catalog/`. The private keys stay
in memory. The x86-64 SDK build includes this signer for the installer smoke test.

## Standalone installer and launcher

From the repository root, use a self-hosted compiler and launcher shell built
from the same checkout. Each stage writes the named program into the output
directory. Publish only the installer and launcher as release assets.

```bash
for program in hirsel-install hirsel-launcher fault-worker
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

The launcher accepts `+VERSION` before compiler arguments. Use
`toolchain show`, `toolchain activate VERSION`, `toolchain rollback` and
`toolchain gc VERSION` to manage installed generations.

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
hirsel-sdk-dist sdk generate ts|js|rust DESCRIBE_FILE N_PLACE OUTPUT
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

Generate the input once using `./place --hirsel-n-place=16777216 --hirsel-describe > describe.bin`.
Use the same allowance in `sdk generate`. Both web commands publish an ES
module package with TypeScript declarations and a shared sibling client.
Rust packages share an offline content-addressed kernel with an optional Tap module.
Copy the whole parent directory to a consumer.

## Live checks

Use Node with TypeScript stripping, TypeScript 5.9, Node types, Python 3.11+
and a standalone Rust 2024 compiler. Set `TSC` to the TypeScript executable.
Set `TYPE_ROOTS` if the Node typings do not sit next to TypeScript. Set
`HIRSEL_CONFIG_EXPORTER` to the native config exporter for this compiler.

```bash
bounded env TSC="$TSC" tools/sdk-dist/smoke.sh "$cli"
bounded tools/sdk-dist/frames.sh "$cli"
bounded env HIRSEL_CONFIG_EXPORTER="$HIRSEL_CONFIG_EXPORTER" \
    tools/sdk-dist/corpus.sh "$cli" --node "$(command -v node)" --control all
bounded env HIRSEL_CONFIG_EXPORTER="$HIRSEL_CONFIG_EXPORTER" \
    tools/sdk-dist/corpus.sh "$cli" --rust "$(rustup which rustc)" --frames 240 --frame-seconds 1
```

The smoke check builds an HTTP Place, compiles its generated declarations
under strict TypeScript and exercises tuple JSON, defaults, direct calls,
403 refusal markers and subscriptions. It covers tuple cases and
optional HTTP input while keeping result and binary types strict.
It installs three signed synthetic releases, executes a relative link,
rejects a fourth candidate with the wrong version, checks stale activation
and tampering, rolls back and collects.
A shared generation lease blocks collection until the holder releases it.
It also builds a real Wasm export and calls it, measures the combined scalar
index and codec under 32,768 bytes, and cross-builds the macOS arm64 Compute
XCFramework. The Darwin runtime fixture requires Git commit `c72bf05a`
for the runtime sources and `rt-build` tool.
The smoke script drives the installed compiler's `--emit` commands. The
standalone CLI takes their artifacts as inputs and does not compile source.
The Compute library is freestanding. Its archive, matching header, descriptor,
Mach-O export and plist are checked on Linux. Running Swift requires a Mac.

The frame check generates bindings from Runner's shared Describe fixture.
It runs the frame vectors and client laws against the generated modules,
including direct and SSE `Forbidden`, durable key reuse, committed outcomes,
and WebSocket 4403 `ConnectDenied`. Runner then decodes and checks the exact
bytes of 10,000 JavaScript frames against its native sequence.

The corpus helper stages the installed compiler's exact core sources from
its build commit for private cursor admission. Runner, Store, std, fixtures,
and the SDK data come from this checkout. The scratch root has no crates
directory. With a matching compiler and source tree the direct cutover is

```bash
python3 -B core/tools/client_corpus.py --compiler "$HIRSEL" --sdk-dist "$cli" --check --node "$(command -v node)" --control all
python3 -B core/tools/client_corpus.py --compiler "$HIRSEL" --sdk-dist "$cli" --check --rust "$(rustup which rustc)" --frames 240 --frame-seconds 1
```

The Rust check compares all published sources with the maintained customer
byte literals, checks the package graph, lints and content address, then
compiles two generated consumers and runs plain and Tap transport, refusal
and erasure checks. The Node path runs the generated runtime with the
regenerated Runner corpus. It uses loss and retry to exercise client-owned
positions. The controls introduce individual faults in the generated JavaScript
and require the replay to reject each one.
