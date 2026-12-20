# Native SDK and distribution CLI

Build on Linux x86-64 with the installed Hirsel compiler, clang-21 and llvm-ar-21.
The staging script extends a private copy of the pack package in this checkout
with descriptor-relative link operations, candidate probes and a regenerated
foreign header. The compiler must support foreign header inspection and builds
with the Random grant.

```bash
export HIRSEL=$HOME/.hirsel/bin/hirsel
export HIRSEL_CACHE_DIR=$HOME/.cache/hirsel
work=$(mktemp -d "$HOME/.cache/hirsel-scratch/sdk-dist.XXXXXXXX")
export TMPDIR=$work
repo=$PWD
cli=$work/source/hirsel-sdk-dist
bounded() {
    "$repo/tools/host/run-consumer-bounded/run-consumer-bounded" --stats -- env \
        PATH="$PATH" HIRSEL="$HIRSEL" TMPDIR="$TMPDIR" HIRSEL_CACHE_DIR="$HIRSEL_CACHE_DIR" "$@"
}
bounded tools/sdk-dist/stage.sh "$work/source"
(
    cd "$work/source"
    bounded "$HIRSEL" build cli --no-debug-bundle -o hirsel-sdk-dist
    bounded "$repo/tools/sdk-dist/test.sh" cli
    bounded "$HIRSEL" test cli --exact local/sdk_dist@1/sdk_describe/rust_kernel_publication --test-timeout 300 -j 2
)
bounded tools/sdk-dist/stage.sh "$work/release" hirsel-release
(cd "$work/release" && bounded "$HIRSEL" build cli --no-debug-bundle -o hirsel-release)
bounded node tools/sdk-dist/release.test.mjs "$work/release/hirsel-release"
```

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

## Commands

Use paths relative to the working directory. Supply the public root separately
from the mirror. The mirror contains signed `keys.json` and `tags/TAG.json`.
Create the empty manager directory with mode 0700. Record IDs are the digest
printed by `verify-catalog`. A dash requires an empty default. Activation and
rollback compare the previous head under the manager lock.

```text
hirsel-sdk-dist dist verify-host HOST RELEASE_DIR COMMIT
hirsel-sdk-dist dist assemble HOST RELEASE_DIR COMMIT ARCHIVE_NAME
hirsel-sdk-dist dist verify-catalog ROOT_HEX MIRROR TAG HOST
hirsel-sdk-dist dist install ROOT_HEX MIRROR TAG HOST HOME ARCHIVE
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
