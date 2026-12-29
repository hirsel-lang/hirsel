# Compiler bootstrap

`tools/compiler-bootstrap` runs `hirsel self-host bootstrap-driver` on the
self-hosting seed that `find_hirsel_seed` selects, `HIRSEL_BIN` first.

```sh
tools/compiler-bootstrap [--fresh] [--cache <path> [--key-file <path>]] \
    [--compiler compiler] [--out <path>]
```

Without `--cache`, `bootstrap-driver`, `stage` and `stage-config-export` share
`native-build-cache` in the user cache root, so every worktree reuses one
another's packs. Receipts then report absolute
`pack` paths. With no cache root they use `target/hirsel-cache` in the
workspace. `--cache` selects a workspace-relative cache instead.

The bootstrap first links the x86-64 program shell from source. The seed and its
registered shell build the compiler, which builds `hirsel-runtime-build`, and that
builder emits the shell. The driver and every x86-64 program in a staged kit use
this shell, so no byte of the seed's shell reaches the kit. The build cache holds
the shell under the seed, its shell and the builder's sources. `--fresh` links it
again and requires the same bytes.

C1 is built in process from the `--compiler` sources. The compiler that builds the
shell's builder is C1 when the cache holds no fixed point for the seed's shell, whatever
shell it stands on: what it builds depends only on its input. C2 is built on the new shell
by C1, and C3 by C2, each in a sealed sandbox. C2 and C3 must be
byte-identical. The fixed point is stored in the build cache under the compiler
sources, the seed and the shell, and again under the fixed point itself, so a CLI
built from these sources reuses it. `--out` writes the driver image.

The receipt on stdout is one JSON object. Its `fixpoint` says what this run
established:

| `fixpoint` | Meaning | Other fields |
| --- | --- | --- |
| `reused` | The cache held the image. No comparison ran. | `digest`, `bytes`, `pack`, `elapsed_ms` |
| `compared` | C1 -> C2 -> C3 ran now and C2 == C3. | `c2_eq_c3: true`, `cache`, `digest`, `c1_digest`, `c2_digest`, `c3_digest`, `bytes`, `pack`, `c1_ms`, `c2_ms`, `c3_ms`, `elapsed_ms` |

Only `compared` is fresh fixed-point evidence. A `reused` receipt has no
`c2_eq_c3` field. A run without `--fresh` reuses on a hit to stay fast.
`--fresh` always compares. If the cache already held the key, the cached image
must equal the fresh C3: `cache` is then `confirmed`, otherwise `stored`. A
mismatch fails the run.

`hirsel self-host stage` also accepts `--fresh`. Its receipt, like those of
`stage-toolchain` and `stage-config-export`, reports `driver_fixpoint` as
`reused` or `compared`.

A stage run by the compiler it stages links the launcher in its own process. With
`--fresh`, and when the compiler moved, a sealed builder made by the new fixed point
links it instead. Both must produce the same bytes. The cache holds the launcher's object under
the fixed point, the code that links it and its units, so a CLI built from these sources reuses
what its builder linked and only binds it to the shell.

An edit of the command line changes that key, so the launcher is linked again, but not all of it
is compiled again. A stage also keeps the launcher's compiled bodies, in pages under
`launcher-bodies` in the same cache, and the next link takes each one that the edit left as it
was. Their key names the code that links a launcher, the fixed point and the target, so a change
to any of these starts afresh. The object is the one a clean link writes, and a page that is
missing or damaged only costs its bodies a compile. A sealed builder gets the pages on its
standard input after the sources, announced by `--bodies=BYTES`, and returns the new ones behind
the object. The kit being staged from says nothing about this: a stage looks for `--bodies=` in
the checkout's `launcher_builder.hirsel` before it sends any. `--fresh` compiles every body and
keeps the pages it makes. `--debug-info` neither reads nor keeps any.

C2 builds the helpers, the workers and that builder at once, while C3 is still being
built. `HIRSEL_MAX_JOBS` bounds how many run at a time. A stage reports nothing and
stores no launcher or fixed point until C2 and C3 are the same bytes. Each image is cached under
its compiler, its shell and its sources. With `--fresh` a stage builds every image, and one that
differs from the cached image fails it.

## Self-rebuild checks

`seed-build.yml` runs both on every push to main and in the nightly run. Each build
starts from its own empty cache, and each command prints one JSON object.

- `tools/compiler-cycle check-fixpoint` takes the pinned seed from its release. It
  requires a `compared` bootstrap with C2 == C3, then a `reused` one on the unchanged
  sources. `c1_bytes` is the size of the compiler the seed built. A compiler that
  reads one of its own literals as one more must be refused, because its C3 differs.
- `tools/compiler-cycle check-prefix KIT` stages `HEAD` with `--fresh` in a sandbox
  that holds only the committed sources, an empty cache, the host's C library and
  `KIT`. The rebuilt compiler must be the one in the `record.json` of `KIT`, and no
  committed source may change. A kit whose `hirsel` is a link to a path outside it
  must be refused.

Both need `bwrap`. An equal C2 and C3 show a stable compiler, not a correct one. The
two digests may differ from each other: the CLI that runs the bootstrap supplies
`std@1` and the build request, and the seed's are older than the checkout's.

## Evidence scope

Every bootstrap and kit receipt has one evidence scope. Keep these scopes separate when
describing a build or deciding whether a release is qualified.

| Scope | Establishes | Does not establish |
| --- | --- | --- |
| `fixpoint=compared` | C1, C2 and C3 were built from the selected sources and C2 equals C3 | compiler correctness, target execution, or hardware behavior |
| `fixpoint=reused` | the existing cache entry matches the requested key and image digest | a fresh fixed-point comparison |
| `check-prefix` | the staged kit is source-closed, uses the recorded compiler, and has no outside image link | execution on the kit's target hardware |
| cross-target kit | target-specific linking and static inspection succeeded for the named triple | running that image on the target OS or device |
| target execution receipt | the named image ran on the named target under the recorded harness | results for another target or a later image |

Cross-target builds therefore remain useful release inputs, but they must be reported as
cross-build evidence until the matching execution receipt exists. A physical-device claim
requires the device receipt and its image digest. A QEMU receipt is execution evidence for
the emulated target and is not a physical-device receipt.

The first four scopes all use the existing `native-build-cache` key space. Do not add a
second cache for target evidence or fixed points. A cache hit can make an ordinary build
fast, while `--fresh` remains the explicit path when a new comparison is required.

## Kit of a commit

```sh
tools/compiler-cycle kit OUT [PROGRAM...] [--remote-client PATH] [--reuse-core-kit KIT]
```

This puts the checkout's complete kit at `OUT` and prints its path. The compiler, shells and
helpers come from the first of these that has them:

1. the user's cache, under the seed, the kit inputs and the remote client
2. the kit already at `OUT` or beside the seed, when its `inputs.sha256` lists the same inputs
3. the remote cache of `config.hdata`, under this commit's kit key
4. a stage, which a user with a signing key then publishes

With `--reuse-core-kit` they come from `KIT`, and a `KIT` of other inputs or another remote
client is refused. A checkout that edits a kit source has no key, so its kit names no commit.
`tools/compiler_cycle/kit-inputs.json` lists the kit inputs: every tree the stage reads, and no
other, so a change elsewhere stages nothing.

Each `PROGRAM` is then copied from one of those kits when it was built from the same sources by
the same compiler, else built or fetched under a key of its own, and
[added](#programs-of-a-kit). With `HIRSEL_OFFLINE` set nothing is fetched or published.

`OUT` holds the commit in `revision` and in the version slot of `hirsel`, and the compiler in
`record.json` as `driver_digest`, with its size as `driver_bytes`. The published kit names no
commit, because it serves every commit with its key.

The seed is the kit executable `HIRSEL_BIN` names. A path that cannot be used is an
error. Without `HIRSEL_BIN` it is the checkout's own native or staged CLI, the one in
the user's cache, or `hirsel` on `PATH`, in that order.

The key is the SHA-256 over the digest of the seed's compiler, the `git ls-tree`
entries of the trees in `tools/compiler_cycle/kit-inputs.json` and the remote client's digest.
Its signed catalog has the domain `kit:<triple>:<key>`.
A fetch takes only a kit staged by the same compiler.

The stage reuses, from the user's caches:

- the fixed point, the launcher and each tool, by the compiler and their sources
- the bodies of the last launcher that an edit of the command line left alone
- each added program, by the compiler, the shells it links and its sources

It links the core shells afresh with the compiler it staged. An earlier kit's shells only save
time: when they are the same bytes, the CLI that pins them needs no second build. If a rebuilt
compiler links other shells once more, the stage is refused.

The launcher shell and `hirsel` link glibc dynamically against the symbol versions of
glibc 2.28 that the runtime builder carries, so the C library of the machine that stages
them reaches neither. They run on glibc 2.28 or later.

`tools/compiler-bootstrap --fresh` and `hirsel self-host stage --fresh` use none of
these results and stay the evidence for a cold build.

## Programs of a kit

A kit holds the compiler, the CLI, its shells and the few programs the CLI embeds or pins at build time. The
CLI starts any other program, such as the profiler, only from `toolchain/libexec/hirsel` and only with
the SHA-256 in its own table. That table is empty until the programs are added, all at once.
A command whose program is absent names it and the command that adds it.

```sh
tools/compiler-cycle kit OUT prof
```

This stages the kit and adds the profiler for this machine. Two more commands do it in steps, for
another target or for a release:

```sh
tools/compiler-cycle programs KIT TARGET OUT PROGRAM...
tools/compiler-cycle add-programs KIT PROGRAMS
```

`programs` builds for `TARGET`, which is `linux-x86_64`, `linux-arm64` or `darwin-arm64`, with a
kit that runs on this machine. For another target it needs Linux x86-64 and that target's Tasks shell in
`toolchain/targets` of `KIT`. It never fetches. Here and in `kit`, `dev` stands for all
the programs that serving a Place with `hirsel dev` and calling it starts, and `seed` (or `release`)
stands for every target program declared in `tools/toolchain-dist/product.hdata`. `add-programs`
installs what `programs` left in
`PROGRAMS`, stamps the table and renews the digest in `record.json`. It refuses programs of
another compiler, fetched ones, and a kit that already has some.

`record.json` lists them under `programs`, each with its `key`, `sha256`, `compiler`, the
`shells` it links and its `source`, `built` or `fetched`. `product.hdata` lists those of a release.

## Sources of the command-line program

`tools/self-hosting/launcher.hdata` lists the sources of `hirsel` itself, each with its module. To
add one, add its row there. The stage reads the list from the checkout and refuses, by the name of
the file, a row without a file, a `prepared_*.hirsel` file without a row, and a use of a `std`
module that no row brings in.

After changing any of these sources, run this from the checkout's root:

```sh
hirsel self-host check
```

It first checks the compiler from its own sources and `core` alone, as the first step of a stage
compiles it, and starts a refusal there with `compiler: `. The program brings `std`, so a use of
`std` in the compiler shows only in this step. It then puts the whole program together as a stage
does, checks it for this machine and prints the first refusal with its file and line. Files of the
packages under `compiler/` are named within their package. Then it checks secret-tool, place-starter, dev-control and hirsel-lsp, which a stage
compiles from sources of their own, and starts a refusal with the name of the helper. It generates no code and stages no kit, so a fault that only code generation finds still
needs a stage. As with `hirsel check`, the compiler is that of the kit that runs it, not the
checkout's.

`hirsel check tools/self-hosting` doesn't cover these sources: it reads
`tools/self-hosting/hirsel.hdata`, a package of its own with a few of the files.

On x86-64 Linux, `hirsel self-host build-worker PACKAGE -o PATH` takes its startup
recipe from `worker_recipe` in `prepared_self_host.hirsel`. The build worker at
`compiler/hirsel-build-worker` receives the three streams and `LaunchReadOnlyDir=toolchain`.
The packed Place CLI at `compiler/hirsel-packed-place` or its distribution mount
`assembly/hirsel-packed-place` receives arguments and the streams. Neither the package
manifest nor the command line can change the recipe. The emitter checks the target,
qualified entry, signature and grants and binds only the entry module's private
`worker_startup_image` to the launcher's discovery slot.

The pinned seed is older than that list and knows only the files it was built from, so
`bootstrap_zero_rust.sh --reader` hands it the others. That covers the rows alone: when `hirsel`
starts to use a new module of a package under `dependencies`, give the module a row as well until
the pinned seed has it. A seed built since the list exists reads it, and that step can go.

## Git library

The CLI binds `hirsel.ai/git@1` from [hirsel-lang/git](https://github.com/hirsel-lang/git).
To refresh all bindings and locks from a local checkout, run this from the source root
with `HIRSEL` set to the absolute path of a current kit. `REV` must have a workspace
lock at its root. The pinned revision, `c0c44b2f06e923b7929ccaa5d9936e5453f06efd` on
the `toolchain` branch, has none.

```sh
make -f tools/self-hosting/git.mk GIT_REPO=../git REV=5b61f8da3932bd159248c57f26f4975452e34447
```

The command fetches what the lock of that revision names and packs the library. It
installs the verified content of the library and its dependencies under their package
roots in `core/vendor`, allows the library `Dir` and `Tasks`, relocks the three
workspaces offline and removes the entries nothing names any more. Regenerate
the vendored table with `tools/ci/cli self-hosting-tables toolchain-lock` using
the Hirsel exec profile described in [the runner guide](../ci/cli/hirsel_test/README.md).
Commit the generated table, store entries, manifests and locks together. Use
`--package-store core/vendor --frozen` for builds and tests from the checkout root.

Bootstrap reads only the checked-in store. The pinned seed needs source files,
so its private reader verifies the compiler lock and expands the entry into a
temporary directory. The reader stages the full checkout directly from the
published binding, checking the content root, identity, Dir ceiling and sole
dependency on std. Neither step needs the library repository or network access.

## Prepared HTTPS launcher

Use a prepared seed that understands the 37-slot launcher ABI and a native
`hirsel-runtime-build` executable. The runtime builder compiles the hybrid
share operation with the same Hirsel sources as the companion PQ archive.
The host supplies socket I/O, system trust roots, randomness and time.

```sh
set -eu
t=tools/self-hosting
mkdir -p target/launcher
make -sf runtime/tests/Makefile HIRSEL="$SEED" RT_BUILD="$RT_BUILD"
target/runtime-tools/host target/runtime-tools/driver launcher runtime "$RT_BUILD" linux-x86_64 target/launcher
shell=target/launcher/linux-x86_64
pin=$(sha256sum "$shell" | cut -d' ' -f1)
"$SEED" self-host stage --launcher-shell "$shell" "$pin" --out target/kit
"$t/bootstrap_zero_rust.sh" --cross target/kit "$LIBSYSTEM_TBD"
target/runtime-tools/host target/runtime-tools/driver link-prepared-arm64 darwin-arm64 target/kit/darwin-arm64 \
    "$RT_BUILD" "$ARCHIVES" "$LIBSYSTEM_TBD"
```

The kit of an Apple Silicon Mac is always cross-built this way: `hirsel self-host stage`
refuses to run on a Mac. On Linux x86-64 with `aarch64-linux-gnu-objdump`, this makes one with
the profiler at `target/mac`:

```sh
tools/compiler-cycle kit target/kit
tools/self-hosting/bootstrap_zero_rust.sh --cross target/kit "$LIBSYSTEM_TBD" target/mac
mkdir -p target/kit/toolchain/targets
cp -R target/mac/toolchain/targets/aarch64-apple-darwin target/kit/toolchain/targets/
tools/compiler-cycle programs target/kit darwin-arm64 target/mac-programs prof
HIRSEL_BIN=$PWD/target/kit/hirsel tools/compiler-cycle add-programs target/mac target/mac-programs
```

Set `ARCHIVES` to the [runtime archive directory](../../runtime/README.md) and
`LIBSYSTEM_TBD` to the macOS 26 SDK stub. The runtime builder links the Darwin CLI,
and the stage links the Mac helpers that this CLI pins.

`hirsel self-host stage --debug-info` stages an x86-64 Linux kit whose `hirsel` also carries its
functions and source lines, so a profile of a build names the compiler's own code. Its code
and data stay the same. Only the compiler those sources build can add the names, so stage once
without the flag and then again with that kit. The launcher shell's own routines stay unnamed.

The Linux ARM64 CLI pins its own target's Sim and Exec shells and Exec helper, so its stage
needs them built first. `bootstrap_zero_rust.sh STAGE LISTS linux-arm64` followed by
`build_3target_kits.sh STAGE INSTALL LISTS` builds them, stages the CLI with
`tools/compiler-cycle stage-arm64` and adds the release's programs to each kit. The stage binds
that CLI to the ARM64 launcher shell itself: `hirsel self-host stage` does so for
`--target aarch64-unknown-linux-gnu`, and by default on an ARM64 Linux host.

The client offers TLS 1.3 X25519MLKEM768 and X25519 shares, SHA-256,
AES-128-GCM and ChaCha20-Poly1305. Both shares are present in the first
ClientHello, so a single cookie-only HelloRetryRequest is allowed. The
launcher links the FIPS 203 and X25519 kernels under `runtime/hirsel-rt-tls/pq` with
`prepared_hybrid.hirsel`. The client checks the chain, name, time, signature
and Finished on each connection. The host supplies the clock, randomness,
system CA bundle, DNS and socket I/O.

Use `--roots FILE` for loopback HTTPS on 127.0.0.1 with an explicit port.
System trust admits pkg.hirsel.ai, github.com, release-assets.githubusercontent.com
and objects.githubusercontent.com on port 443. Redirects stay within the
chosen trust policy. HTTP/1.1 responses require Content-Length or chunked
framing. The decoder rejects ambiguous lengths and forbidden trailers.
GET and HEAD follow up to five 301, 302, 303, 307 or 308 redirects. A 303
selects GET. Mutations never follow redirects. All hops share the deadline
and decoded body limit, including discarded responses. Serve empty redirect
bodies for exact-size downloads. No proxy is used.

For online distribution commands, `--bearer-file FILE` reads a single
visible ASCII token of up to 4096 bytes with an optional final LF or CRLF.
The client sends it to the initial origin and drops it permanently on
a change of authority. No cookies or proxy credentials are forwarded.
`dist install --ml-dsa-key FILE` additionally requires a raw 1952-byte
ML-DSA-65 public key and a 3309-byte detached signature at `ARCHIVE.sig`
over the exact compressed archive with empty context. A missing or invalid
signature stops installation before staging. This supplements the signed
Ed25519 release record and SHA-256 archive check.

Registry commands accept repeated
`--registry SCOPE,ORIGIN,LOG_KEY,STATUS_KEY,LEGAL_HEX` options after the verb.
`dist install ROOT_HEX MIRROR TAG HOST HOME ARCHIVE` accepts a directory
or HTTPS mirror. An HTTPS mirror must serve keys.json, tags/TAG.json and
the named archive. Supply `--roots FILE` after the verb for loopback.
Installation verifies the signed record and archive before staging.
`dist activate ROOT_HEX MIRROR TAG HOST HOME EXPECTED` accepts `-` for the
first activation or the current signed record digest for a change. Rollback
takes the prior release coordinates and the current digest. The manager
publishes the head under lock and atomically renames the relative current
symlink. Repeat an interrupted activation to repair the link. GC retains
active, prior and leased generations.

The integration fixtures use a development kit on PATH, Node.js, the
openssl command for a disposable server certificate, a C compiler and flock.
For ARM64, append `--qemu` to each command with static QEMU 11 on PATH.

```sh
node tools/self-hosting/dist-install.test.mjs target/kit/hirsel --https
node tools/self-hosting/dist-install.test.mjs target/kit/hirsel
```


To exercise both TLS groups with two HTTPS redirects and chunked downloads,
use Node with OpenSSL 3.5 and ML-DSA support. The last fixture also uses
the system OpenSSL stateless TLS server for a cookie retry.

```sh
target/kit/hirsel test --all tools/self-hosting
for group in X25519MLKEM768 X25519; do
    HIRSEL_TEST_GROUP=$group node tools/self-hosting/dist-install.test.mjs target/kit/hirsel --https
done
node tools/self-hosting/transport.test.mjs target/kit/hirsel
```
