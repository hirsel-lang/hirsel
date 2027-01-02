# Distribution compiler experiments

`product.hdata` declares the published hosts, the macOS linker library, the
supported runtime targets and feature variants, and the installed helper
entries and socket names. Stage each host's `hirsel-install-<target>` worker and
`hirsel-launcher-<target>` launcher in the release directory, then run `python3 tools/toolchain-dist/hdata.py installer
"$RELEASE_TAG" "$RELEASE_DIR" > "$RELEASE_DIR/install.sh"`. The generated script
pins the bootstrap tag and each selected host's worker digest. The worker installs the launcher
the signed record names at `bin/hirsel`. `candidate build` runs the host's
Hirsel candidate signer against the sealed inventory. It creates a disposable
root and signing key in memory and writes the public catalog beside
`candidate.json`. `candidate stage` takes the target host's fault worker to
exercise the same install and launch paths under that root. The [release product](product) uses the native compiler to project
the checkout's config, resolve roles and check inventory. Set `HIRSEL_BIN` to
the host compiler and run `python3 tools/toolchain-dist/hdata.py test` for its laws.

For an unpublished upgrade rehearsal, give the previous **signed** record
and the sealed candidate to the disposable signer in a fresh directory.

```sh
tools/toolchain-dist/candidate pair "$candidate/candidate.json" "$previous_record" \
    "$verifier" "$candidate_signer" "$mirror"
```

The verifier checks the previous release against the production root first.
The mirror contains the two unchanged payloads signed under one temporary
root, with a canary pointer dated from the candidate tag. Give the
qualification workers the mirror's `root.pub`, `grants.json` and `catalog`.
Use the previous release's assets for the initial install and the candidate's
assets for the upgrade. Keep those directories separate because both releases
use the same launcher filename. The public installer cannot consume this mirror.

### Optional Verify solver

`verify --maintain` can search for scalar counterexamples with Z3 5.4.1. Download the host zip
named in [the solver profile](verify-solver/profile.hdata) from its release URL, then stage it
into a writable kit with a matching launcher:

```sh
python3 tools/toolchain-dist/hdata.py stage-verify-solver "$kit/toolchain" "$target" "$zip"
```

Staging authenticates the archive, executable and upstream MIT license before publishing the
`verify/z3` directory. The launcher pins the profile itself and starts only the matching executable
image. No host `z3` or network access is used by Verify. These upstream Linux executables need
glibc 2.38 and a compatible libstdc++; this profile is separate from the glibc 2.28 base release.
A missing solver or an `unsat` reply cannot discharge an obligation. Only a `sat` model that
replays against the bound property bodies can produce a counterexample.

### Compute kit checks

The Hirsel package in [programs](programs) checks an installation with the separate
Wasm32 kit and toolchain packages. Set `HIRSEL_BIN` to the host compiler used
to build the check. The launcher pins the compiler under test and Node by digest
and runs each check in a fresh directory with an empty child PATH.

```sh
python3 tools/toolchain-dist/hdata.py compute "$prefix/hirsel" witness
python3 tools/toolchain-dist/hdata.py compute "$prefix/hirsel" sizes
python3 tools/toolchain-dist/hdata.py compute "$prefix/hirsel" all \
  --node "$(command -v node)" --tsc "$typescript/lib/tsc.js"
```

`witness` runs native and Wasm32 parity after relocation. `sizes` checks the
four module ceilings and the scalar SDK loader budget. `all` runs the SDK and
parity cases. Select `packet_sdk`, `exports` or `parity` to run a subset.
`admission` checks that `hirsel check` and a compute build give the same refusals.
`residue` and `bundle` check the residue table and an exported debug bundle.
The export cases require the reservation toolchain package and TypeScript.

### Verified kits for Figments

Run on the Linux x86_64 producer with a lane-owned `TMPDIR` and the shared
Hirsel caches. Use full commit SHAs and a
disk-backed output directory. The Figments commit supplies the repin workspace,
including its dependency pins and control and MCP laws.

```sh
python3 tools/toolchain-dist/verified_kit.py "$HIRSEL_SHA" \
  --figments "$FIGMENTS_REPO" --figments-sha "$FIGMENTS_SHA" \
  --output-root "$KIT_ROOT"
```

The producer checks that the Hirsel SHA is in `origin/main` history and runs
the notices check before building the dist kit. The installed compiler binds
`store@1` and `runner@1` offline, records and replays a test to `Sealed`, runs the
Figments fixed-class control law, links the MCP laws with a fresh object store
under the 4 GiB cap, and links two test batches against the shared cache.

On success, stdout contains one JSON receipt. Use `path`, `version`, `compiler`,
`rev` and `storeFormat` from it in Figments' `hirsel-toolchain.json`. The same
receipt and read-only kit appear together under `<output-root>/<Hirsel SHA>/`.
An identical request verifies the kit digest and returns the receipt. An
existing directory with a mismatched receipt or kit digest causes a refusal.

Each bundle ships `hirsel-exec-helper` for the desktop targets of its runtime
archives. The same native build supplies the Store receiver for each host.
The three-target kit builder packages these helpers directly. The receiver is a native build with each target's Sim shell.
The macOS host links against `libSystem.tbd`.

For an embedded launch, read `exec_helper` from `hirsel env --json --target TARGET`
and pass the absolute path in `hirsel_embed_config.exec_helper`. If a macOS
app uses App Sandbox, copy the helper into the app as nested code, sign it with
the App Sandbox inherit entitlement, and pass the path of that copy.

Set `RELEASE_TAG` for bundle builds. Use an explicit unpublished tag, such as
`v0.0.0-local`, for local builds. The final bundle writes the tag and
the source commit into the compiler's reserved version slot and records the same
version and commit in `hirsel-build.json` before hashing. A checkout with
uncommitted changes gets no commit in either place. The unstamped compiler, release std,
and other build actions remain reusable across versions. Apple Silicon
bundles re-sign and verify the stamped compiler before sealing.

The host compiler (`HIRSEL_BIN` or `hirsel` on PATH) builds the `images` package
for release stamping and Mach-O checks. It locates the compiler record in
loaded bytes, excludes the embedded platform host, and uses the load segments
for native executables without ELF section headers. Run its tests with
`hirsel test tools/toolchain-dist/images --all --frozen` from the checkout.

To include the signed offline documentation sidecar (`share/hirsel/docs/manifest.v1`,
`index.zst`, and `sections/*.zst`), pass `--docs-signing-key KEY` (or set
`HIRSEL_DOCS_SIGNING_KEY`) with the host-held Ed25519 `Role::Record` PKCS#8 DER key.
On the signing host, `cut pre`/`cut canary` reuse `--key` automatically. The Linux builder
forwards the key to `build` and runs `pack-release --require-signed-docs --verifier
hirsel-release` so release packing refuses any omitted, tampered, or unverified
sidecar, and `smoke` exercises `hirsel docs search` when the sidecar is present.
GitHub Actions candidate workflows (`release.yml`, `release-linux.yml`,
`release-macos.yml`, `release-windows.yml`, `release-publish.yml`) hold no signing key by design and therefore require no new CI
secret. A candidate thus has no documentation sidecar. Its front door expects
`hirsel docs` to refuse and name `hirsel explain index`; a release must show its docs.

The Linux build stages the kit with the seed
compiler (`tools/self-hosting/bootstrap_zero_rust.sh` and `build_3target_kits.sh`),
copies `kits/linux-x86_64` into the prefix and installs the core products, packs
and helpers with the kit's own `hirsel`. Set `HIRSEL_BIN` to the seed compiler.
`--check-glibc PREFIX` keeps every dynamic helper at or below `GLIBC_2.28`, and the
static `hirsel` runs under host `qemu-x86_64 -cpu Nehalem` (`x86-64-v2`).

Both Linux hosts build on x86-64. `--linux-target aarch64-unknown-linux-gnu`
cross-builds the ARM64 host with the x86-64 kit's compiler, and needs the GNU
AArch64 cross tools and static `qemu-aarch64`. Only the ARM64 CLI runs under
QEMU: to install its products, state its version and lock the fixture companion.
The remote build worker runs as it is bound to a kit's compiler, so the ARM64 host
omits `libexec/hirsel/build-worker`. The relocation and `--check-fresh` checks need
the target's own machine.
`--programs DIR` also writes the installer, launcher, fault worker and release
verifier for that host.

### Release decision

Verification reviews the original results and resolves the applicable release holds.
A green main build or a prepared candidate alone cannot authorize a tag, signing,
publication or promotion. Keep the signing account and writes to the hosted
decision under Verification's control. The tools trust that owner to judge the
scope, independence and contents of the cited evidence. Recording the decision
does not execute or authorize a live cut.

On the signing host, pipe the reviewed JSON object to
`tools/toolchain-dist/cut record-decision TAG --commit SHA`. This writes only
the `verification` field of the private `candidates/TAG/ready.json` evidence.
For a controller build, finish preparation first. A cut awaiting approval stops
after preparation and retains both smokes. Resume the same command after approval,
pass `--sign-into DIR` to sign the record and first-use pointers locally without
publishing, or run `cut maintain --key KEY` to renew the `canary` pointer and
withdraw expired canary candidates.
For a hosted build or standalone signer, record the decision for its exact tag
and source before the first release action. Use the same state directory throughout
(default `~/.local/share/hirsel-release`, `cut --state-dir DIR` and
`HIRSEL_RELEASE_STATE=DIR` for direct tools). For stable and editor tags, supply
that same JSON object as the repository Actions variable `HIRSEL_RELEASE_DECISION`
before pushing. Use public-safe scope descriptions and digests, keeping private
reports on the host. Missing or expired decisions block publication even on retries.

The object contains `owner` (`Verification`), `result` (`approved`), `holds`
(`cleared` for this release only), `tag`, full `commit`, `configuration`, affected
`scope`, `decided_at`, `expires_at` and `rows`. Use Unix seconds and the validity
windows of the reviewed evidence. Use `linux-pgo` for stable, `linux` for
prerelease and rolling builds, append `+darwin` for a Mac attachment, or use
`editor` for the extension.

`rows` maps `focused`, `safety`, `integration`, `migrations`, `performance` and
`independent` to results. Each carries the same `commit`, `configuration` and
`scope`, the original report's lowercase `evidence_sha256`, `finished_at`,
`expires_at`, `result` (`passed`) and equal positive `executed` and `expected`
counts. Only `migrations` can instead use `result` of `unaffected` with a
`reason` in place of counts. Cite the scoped compatibility assessment explaining
why no consumer needs a change. Reuse valid results for matching inputs. Refresh
only affected evidence and record the revised decision if its scope changes.

The [Hirsel release cases](ready) exercise recording, refusal, reuse and
publication recovery in disposable Git repositories. The [fixture host](fixtures/verification.py)
names the local tools and replaces signing, uploads and workflow dispatch with
local services. Run the cases from the repository root with `HIRSEL_BIN` set
to the absolute path of the native compiler. The catalog cases build
`hirsel-release` from the checkout unless `HIRSEL_RELEASE_TOOL` names one.

```sh
python3 -B tools/toolchain-dist/fixtures/verification.py
python3 -B tools/toolchain-dist/fixtures/verification.py --case approval,resume
```

### Channel qualification

The stable release workflow starts with a fast `plan` job for the version,
host matrix, notices, installer and compute size gates. It runs the full Linux
suite and calls `release-linux.yml` for the Linux build, assembly and smoke, and `release-publish.yml` for sealing and publication.
Nightly calls the same workflow. Stable Linux builds run
in the pinned manylinux image on clean GitHub runners. Release validation
verifies the published archive checksum before the stable reproducibility
build. On ARM64 it also runs `tools/ci/installed/programs.hirsel` on the installed
release: a release build, a start of each shipped program, a start with
`--hirsel-secret`, and a build with a stated place allowance.

The signing host cuts a prerelease with
`tools/toolchain-dist/cut pre TAG --commit SHA --key KEY`. Choose a full SHA on
origin/main and an unused tag. New landings can advance main during the cut. Before any
tag exists the cut takes the same fast path as a canary: it runs the release
gates at SHA, builds both Linux hosts and smokes each through a clean
install-and-run. It does not wait on tier M's
`ci/main`, a nightly delta or the workspace law board; those keep judging main
continuously under `ci/watchdog`, and the hosted Release workflow runs the full Linux
suite for stable tags, where every red fails. Only an approved candidate pushes the
annotated tag, through `tools/ci-dispatch release.yml TAG --push-tag` from the
builder checkout at SHA, so the tag records a passed gate and a red never burns
a version. Without `--key` the cut stops after pushing the tag.
A canary checks notices and both exact clean install-and-run results.
A prerelease or canary builds one native compiler and uses it to assemble
both Linux prefixes. To offload compilation, run
`tools/toolchain-dist/build --prepare-linux /absolute/new-directory` in a
clean checkout of the exact commit on a trusted Linux x86-64 builder.
The builder checks both distribution notices before compiling either host.
If the tool inventory changed, regenerate the notices with
`python3 tools/toolchain-dist/hdata.py notices --write` and commit them first. Copy
the resulting directory with permissions intact. Set
`HIRSEL_RELEASE_LINUX` to that directory on the signing host. The controller
checks the commit, target, every file digest and mode before reuse. These
unsigned inputs contain no signing keys. Without the variable the controller
builds the same pair locally. Version stamping and signing happen on the
signing host.

To offload compression too, run
`tools/toolchain-dist/pack-release prime-cache INPUTS ARCHIVES` on that
builder. Copy the contents of `ARCHIVES` into the controller's private
`archives/` directory, preserving permissions. Reuse requires the exact tar
bytes, target, codec version and verified compressed digest. A different
helper or version stamp invalidates only the affected fragments. With or
without the cache, tar order and the compressed bytes are identical.

Use `HIRSEL_RELEASE_NATIVE_ARM=github` to run a clean ARM64 install on a
native GitHub runner. The controller sends only the install fixture, smoke
script and installer inputs via a temporary draft, verifies the transfer
digest and removes the draft. The default local ARM64 smoke needs QEMU 9.2
or later registered with binfmt's open-binary flag. Cross assembly needs
`qemu-aarch64` 9.2 or later on the builder to report mount IDs.

Signing requires both exact Linux hosts. Stable promotion takes
`--stable-run RUN` and checks
the full green release and attested exact Linux inventory before it signs a
pointer. Signing keys remain on that host.

The ready-candidate controller runs on the signing host. Start with a
prepared controller checkout and state owned by the signing user. The
`cut prepare COMMIT TAG` (canary) and `cut pre TAG --commit SHA` commands
persist the exact request before building. Run the same command after an
interruption. It reuses the builder checkout, rechecks completed host stages,
and marks the candidate ready only after both exact installer smokes pass.
Use `cut status TAG` for the stored result.

Each `cut` invocation creates a private directory under `/dev/shm` and
removes it on exit. To use another executable filesystem, set
`HIRSEL_RELEASE_TMPDIR` to a directory owned by the signing user with mode
`0700`. The controller creates a missing directory and leaves it in place.
Use a path without symlinks or parents that let other users replace it.

`cut warm` prepares the Developer Build from origin/main. It resumes an
interrupted generation first and takes at most one new head per invocation.
Pushes during that build coalesce at the next hourly run. The builder cools down
an identical reported gate or build failure for six hours while its tracked
inputs match. Explicit exact preparations can retry it immediately.
Install the `hirsel-release-prepare` user service and hourly timer from
`deploy/toolchain-canary` on a Linux builder with the controller at
`~/.local/share/hirsel-release-controller`. Retire any previously installed
`hirsel-canary` service, timer and publication drop-in. Set `HIRSEL_RELEASE_TOOL`
in a service override to an absolute path to a trusted verifier for the first
warm run. The preparation service uses disposable candidate authority only.
It never promotes. A failed gate leaves the prior ready directory and the
public selection intact. Use `cut status TAG` to inspect a preparation.
For the build age, read `published_at` (Unix seconds), `commit` and `tag`
from the verified release record named by the canary pointer. Renewal changes
the pointer's validity interval while the build instant stays fixed. The
controller derives the rolling version floor from the signed channels,
and publication refuses a canary that sorts at or below signed pre.

Hourly publication is disabled in the supplied service. The first public
Developer Build requires the ordinary reviewed decision and both public
Linux installation receipts. After that review, the signing user may add
an `ExecStartPost` running `cut --verifier TOOL hourly --key KEY` to that
same oneshot service. TOOL is the trusted installed release verifier.
Use absolute paths. Stop both the timer and its running process group with
`systemctl --user stop hirsel-release-prepare.timer hirsel-release-prepare.service`.

The signing user owns one private `canary-holds.json` in the release state
directory. It requires `enabled` set to true, `holds` set to the empty array,
`first_reviewed` set to the first reviewed public canary tag and `git_root`
set to the cleared 64-digit package root. Replace the file atomically. Any
hold, missing file or disabled setting stops automatic publication. The
publisher reads it again before signing and before moving the pointer.

The Developer Build page pins each Linux installer's URL and SHA-256 from
the first reviewed record. It uses a separate prefix, `$HOME/.hirsel-dev`,
with `--channel canary --no-modify-path`. Updating the channel leaves the
page and its installer unchanged. Catalog withdrawal protects the entire
release named by `first_reviewed`, even when hourly publication is disabled.
After a new installer review and site deployment, set `bootstrap` in the
same file to the new reviewed tag to transfer that protection. Keep both
releases until the old instructions have expired from the site cache.
Missing or invalid installer pins stop canary withdrawal.

Only the canary selector is eligible. The automatic path checks the first
review at its publication time. Each later build needs its own release gates,
sealed checksum inventory, matching build and installation receipts for
both Linux hosts and the exact Git library from the compiler and network
locks in both archives. Evidence expires 24 hours after the tag instant.
The hourly path cannot sign a commit pointer, renew a pointer, or promote
any other release. Manual release decisions remain separate.

Use `cut canary --key KEY` to promote the newest unexpired ready
ancestor of main. It requests the current head if none is ready.
`--commit SHA` requires that exact source and retains its real wait time.
`cut pre TAG --commit SHA` continues an exact preparation. Until TAG is on
origin a run at another commit discards the old request and its evidence. Once
TAG is on origin only its own ready candidate at the same commit resumes it, and
any other tag is refused. `cut promote TAG --key KEY`
resumes one exact ready candidate, including a partially uploaded GitHub
draft whose inventory matches. Use `cut stage-assets TAG` to pre-upload
ready canary assets or prepare the exact prerelease draft. After
promotion the controller runs a public install on both Linux hosts and
records request-to-install and commit-to-install elapsed time.
`cut probe TAG` measures the local sealed candidate through the same
clean installer, without publication.

For a host-complete prerelease, prepare the exact Darwin artifacts alongside
Linux. Import the successful artifact-only workflow with
`cut stage-darwin TAG RUN`, then use `cut stage-assets TAG --all-hosts` to
create an unpublished draft. The draft's identity covers the two Linux
archives and the Darwin archive, including their split checksum inventories.
Use `cut pre TAG --commit SHA --all-hosts --key KEY` or
`cut promote TAG --all-hosts --key KEY` when the all-host release is approved.

Before pushing a prerelease tag, `cut pre` runs `stranger-cold-start` on the
signing host. Staging and publication reuse its receipt only for the same
source, sealed inventory, host and archive. It runs the shell installer and
Homebrew in separate Linux containers. The shell installer uses the existing
candidate authority. Homebrew uses a local copy of the tap formula whose archive
URLs and checksums select the sealed candidate. Each install must report the
requested version, create and test a Place, sign in and save and read a note with
the host's Chrome for Testing pair, then add decimal from `https://pkg.hirsel.ai`
and check the same project. The controller retains `stranger-staged.json` with
the release inventory and observed results.

For a package format change where decimal needs the new compiler in the
signed catalog, pass `--bootstrap-format-cutover` to `cut pre` and any
resuming `cut promote`. Both installs must still complete the Place walkthrough
and project check. Only the exact unpublished decimal version can be deferred.
The controller records `registry-deferred` in the receipt and `promotion.json`.
A network error, another package error or an incomplete walkthrough fails
the cut. Run the public walkthrough once the package has been published.

After promoting the `pre` and `latest` channels, `cut promote` requests a
Homebrew tap refresh. An active refresh is reused. A completed run at the same
tap commit may predate the new release, so it cannot satisfy this request.
When the workflow has published the formula, run
`tools/toolchain-dist/stranger-cold-start TAG --receipt /path/to/stranger-public.json`.
This uses the tagged GitHub installer and the public tap. Once the install guide
selects the tag, repeat with `--installer-url https://hirsel.ai/install.sh` and a
separate receipt for the guide's route.

Dispatch `release-macos.yml` for an existing tag, or dispatch it with
`candidate_tag` and `candidate_commit` on an exact source ref while Linux
builds. Apple Silicon qualification can finish before Linux publication.
Once the signed Linux tag exists, the signing host verifies the exact
source ref, commit, version, host inventory and attestations before
attaching the Mac assets. The original Linux archives, checksums and
signed record digest remain available.

The `assemble` job renders `install.sh` after both native workers are staged
and seals the release inventory. Both hosts test those same script bytes before
publication. Post-publication validation fetches the published installer and
its sums. Scheduled validation also compares the served bytes with the published
asset named by the site's `X-Hirsel-Bootstrap-Tag` response header.

The release notice records are `NOTICES.md` and `NOTICES-aarch64.md`.
Regenerate both with `python3 tools/toolchain-dist/hdata.py notices --write`.
Add `--bundle DIR` to check a local installation before writing its record.

`notice-sources.json` classifies each shipped file. Notices use the vendored
texts in `licenses/`.

Run `python3 tools/toolchain-dist/hdata.py notices --check` to check the declared
files and vendored texts offline. Packaging refuses a stale record or an
unclassified file. Distribute the whole prefix
including the `notices/` directory.

The host, fixture, kit and bootstrap archives also carry `LICENSE`, both
notice records and `licenses/` at the archive root. The packer reads the
texts from the named commit, including the native texts under
`licenses/native/`. Qualification checks their bytes in the archives.

On Linux, pack each staged seed generation with the same full source commit.
Use `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` or
`aarch64-apple-darwin` as the target. The stage must already contain
`revision` with that commit and a newline, and must have every required
`toolchain/libexec/hirsel/*` program declared in `product.hdata` built locally
and stamped into `hirsel` (`seed` expands that exact list per target).
`pack-release seed` refuses any stage or archive missing or unstamped for any
required program. Compare the archives byte for byte.

```sh
tools/compiler-cycle programs "$kit" "$kit_target" "$programs" seed
tools/compiler-cycle add-programs "$stage" "$programs"
tools/toolchain-dist/pack-release seed "$target" "$commit" "$stage" "$archive"
tools/toolchain-dist/pack-release check-notices "$commit" "$archive"
```

The manifest records license text paths and hashes, source and build-input
hashes, and every bundled file's hash. It has no timestamps, checkout paths or host identifiers. Notice
collection checks that existing file bytes did not change; compiler identity,
ordinary std products remain untouched. `hirsel-build.json` records the
notice manifest hash and a canonical digest of the `core-packages` file map.
The product selects an inventory version and declares its release-specific additions in `product.hdata`. The build and installer
share `tools/sdk-dist/host-inventory-v1.hdata`, which fixes the
minimum role memberships, file kinds and host ABIs for v1. The build writes
`hirsel-host.json` using this contract and the target's installed registration. The archive digest in the release record signs this inventory too.
It lists the platform and catalog, ingress, certificates, Fleet,
storage, and assembly inputs. The assembly role owns the compiler and host runtime archives.
On Linux it also owns the optional [isolating launcher](../../runtime/hirsel-confine/README.md),
which macOS bundles omit. On macOS it also owns the link kit.

Linux x86-64 and arm64 use glibc 2.28 and the system
`libc.so.6`, `libdl.so.2`, `libgcc_s.so.1`, `libm.so.6`, `libpthread.so.0`,
`librt.so.1`, `libstdc++.so.6` and `libz.so.1`.
The x86-64 loader is `/lib64/ld-linux-x86-64.so.2`. The arm64 loader is
`/lib/ld-linux-aarch64.so.1`. These paths and SONAMEs are part of the signed inventory.

Each native build moves the prefix, compiles a program against the standard
library with the relocated compiler, and checks that the program prints
`42` followed by a newline. A successful run restores the prefix. A failed
run removes the bundle.

Run `tools/toolchain-dist/build --check-fresh PREFIX` on a host with `readelf`
and `bwrap`. The gate checks bundled ELF symbol versions, loaders, and shared
library names against the declared floor. It then mounts the bundle read-only in an empty
Linux root with just the loader and runtime libraries. From that root it runs
`hirsel new demo && cd demo && hirsel test --all && hirsel run && hirsel build`, then
executes `./program` and checks the package. It also opens a host operator socket from an
empty state directory in that network-isolated root. Linux builds use the prepared target shell.

## The macOS bundle

On Linux, export the Darwin runtime archives from an unpacked bundle built at
the same commit.

```sh
python3 tools/toolchain-dist/hdata.py export-runtimes aarch64-apple-darwin \
  /tmp/hirsel-linux /tmp/darwin-runtime-archives
```

Copy that directory to an Apple Silicon Mac, with the Mac kit that
[Linux cross-builds](../self-hosting/bootstrap.md) at the same commit. Set `HIRSEL_BIN` to
that kit's `hirsel`. Run the build from a checkout of the same commit.

```sh
RELEASE_TAG=v0.0.0-local tools/toolchain-dist/build --host aarch64-apple-darwin \
  --runtime-archives /tmp/darwin-runtime-archives --output /tmp/hirsel-darwin
```

The Darwin builder checks the staged compiler and helpers with `codesign` and
generates the Darwin link kit's text stubs. The compiler links and archives in process. It installs
the embedded runtime archive, which Apple SDK packages link, from `--runtime-archives`; other Mac
programs link the shells under `toolchain/`. The bundle ships `hirsel`, its `toolchain/`, the runtime,
Exec helper and link kit for `aarch64-apple-darwin` only, the core and std
images, the toolchain packages and the helpers in `libexec/hirsel/`. The last two
come from the [Hirsel distribution driver](programs), which also builds the Places harness for Linux CI. The native kit supplies the signed Exec
and Store images. The kit inspection checks the architecture,
entry points and system imports before packaging. Every Mach-O is
built with `MACOSX_DEPLOYMENT_TARGET` from the macOS target record and carries an
ad-hoc signature. The bundle includes `notices/` and `hirsel-build.json` with the
version, compiler, core package and notice digests.

The manual macOS workflow builds these archives during macOS qualification.
It tests the installation and runs the native smoke on Apple Silicon. Linux
cuts ship the Linux runtimes and have no dependency on this workflow.

The build then checks the bundle, as
`tools/toolchain-dist/build --host aarch64-apple-darwin --check-fresh PREFIX` does
for any unpacked bundle. Each Mach-O's load commands must match its file class:

| File | Linked libraries | LC_RPATH | Other |
|---|---|---|---|
| `hirsel` | libSystem | none | |
| `libexec/hirsel/store_retain`, `libexec/hirsel/prof`, `runtime/<target>/<sha256>/hirsel-exec-helper` | libSystem | none | cross-linked native helpers |
| `toolchain/lsp/hirsel-lsp`, `toolchain/libexec/hirsel/{dev-control,place-starter,secret-tool}`, `toolchain/targets/<target>/hirsel-exec-helper`, `toolchain/launcher-shell` | libSystem | none | |
| `toolchain/tasks-shell`, `toolchain/targets/<target>/{tasks-shell,exec-shell}` | nothing | none | MH_OBJECT, unsigned; a program links it |
| the other `libexec/hirsel/*` and the programs the check builds | a subset of the link kit's libraries | none | no initializer entries |
| `<program>.dSYM/.../DWARF/<program>` beside those | nothing | none | MH_DSYM with its program's UUID, unsigned |
| `core-packages/<std>/native/o/**` | nothing | none | MH_OBJECT, unsigned; the final link sets its platform version |

Every signed image is a thin arm64 file with LC_UUID, minos at the
floor, no segment whose maximum protection is both writable and executable, and a
signature that passes `codesign -v --strict`; a Mach-O of no class fails.
The host inventory names every file `toolchain/` holds. A missing or extra one stops the build.
The check then packs the bundle,
unpacks it into an empty read-only prefix and runs the fresh-machine sequence above
under `env -i` (PATH holding only the prefix, `/usr/bin` and `/bin`), then builds
the relocation program and checks every program it built.

`tools/toolchain-dist/check-repro --tag TAG --archive hirsel-TAG-x86_64-unknown-linux-gnu.tar.gz
--output DIR` rebuilds the tag in a fresh local checkout and keeps the bundle
under `DIR/rebuilt`. It compares every archive
member with the rebuild: paths, kinds, permission bits, link targets and bytes,
reporting the first differing byte offset in each changed file, starting at zero.
The tag's own packer stages the fixture pair and produces a fresh host archive
without a fragment cache. When the members match, the compressed length and
SHA-256 must also match the supplied release archive. Run it inside the release image, as the `repro` job does.
It then builds the host release std at 1, 2 and 8 jobs and compares the
`std@1.capture` files byte for byte. `check-repro --output DIR --std-jobs
PREFIX_OR_COMPILER` runs only this jobs comparison with an installed bundle or a
build-tree compiler.
