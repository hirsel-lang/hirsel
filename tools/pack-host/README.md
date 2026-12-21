# Packed serving host

The local serving host uses the unified Hirsel runtime, a packed kernel and a code loader. Hirsel supplies the foreign [socket and file operations](native/sockets.hirsel). The foreign [process supervision](pack-runtime/) still uses C. The installed launcher and macOS workflow are unchanged.

## Build and run

Run from the repository root with the installed Hirsel CLI, the installed self-host compiler, a prebuilt v3 `rt-build` (tested SHA-256 `6f3f172f0073395e6756735cb851afb72d627dc421ac84cd114e8e60dfe4dbec`), GCC, binutils, Clang 21, LLD 21, LLVM utilities and `patch`. Use a private build tree. [Staging](native/driver/stage.hirsel) uses the local [pack-ops](pack-ops/) and [pack-runtime](pack-runtime/) packages and the [runtime headers](../../runtime/include/). [The build launcher](../ci/pack_host/main.hirsel) stages the [native driver](native/driver/) with the [module ABI](mod/rows.hirsel) and pins its build tools in an Exec policy. The driver compiles the kernel, system and loader objects and binds pack imports against the target runtime archive. The loader registry and pack imports use the same slot order. The registry leaves the decoder and libc helpers weak, so a program that links neither refuses code that needs them. The [module package](mod/hirsel.hdata), [packed grant providers](native/adapters/) and [loader](native/loader/) are tracked here. The loader uses the checkout’s Linux host primitives. Staging applies the installed CLI dialect to settings sources from `5d6f88bc`. [The decoder build](native/driver/decode.hirsel) compiles the checkout’s closed Hirsel guest evaluator with the native CLI and seals the [native entry](../../runtime/hirsel-native-host/decode.hirsel) against the operation table, object and companion archive. Staging regenerates the Foreign header and pins the local archive. [The archive driver](native/driver/archive.hirsel) builds the packed-place worker at `23b6f28e` with its eight workspace members if it is absent. The driver builds the socket and file archive from Hirsel and the supervision archive from C, attaches each package’s ABI text, pins them in the staged manifests and writes a Clang configuration beside each staged linker driver. Rerun staging after changing a native input, compiler or source dependency. Grant both Foreign interfaces only to a trusted worker.

[Operator enrollment](native/driver/operator.hirsel) stages the Hirsel Ed25519 and HMAC primitives at `42318ff0`. The [key adapter](native/operator.hirsel) checks the Random grant and single signing policy, meters work and stores the key pair in a wipe-on-drop secret. [ML-DSA-65](native/mldsa.hirsel) uses the runtime Keccak sponge for key generation, hedged signing and verification. Signing draws fresh randomness, uses an empty context and wipes temporary secrets. [The conformance harness](native/driver/vectors.hirsel) reads the checked-in FIPS 204 vectors with the shared JSON projection package. It compares all 25 key pairs and 60 signatures byte for byte and checks 30 verification decisions on both Linux architectures. It uses no downloaded crypto source. Vector agreement does not establish side-channel resistance or certification.

[The policy generator](../ci/pack_policy/main.hirsel) names the native compiler and system tools. The launcher creates a separate Exec policy for each operation. Use Bash for the command array below and run one command at a time in this checkout. Use `"${pack[@]}" system "$RT_BUILD"` to stop after building the ordinary runtime archive. The full stage also links the host.

```bash
set -eo pipefail
native="$HOME/.cache/hirsel/self-host/hirsel"
make -sf runtime/tests/Makefile HIRSEL="$native" RT_BUILD="$RT_BUILD"
work=tools/pack-host/.build
mkdir -p "$work"
"$native" build tools/ci/pack_policy --offline --dir . --grant Stderr -o "$work/policy"
"$work/policy" "$PWD" "$HOME"
grant=$(<"$work/launch.grant")
"$native" build tools/ci/pack_host --offline --dir . \
  --grant Env=HIRSEL,QEMU_AARCH64,DELEGATED_PARENT,DARWIN_HEADERS,LIBSYSTEM_TBD,DARWIN_FRAMEWORKS \
  --grant Tasks --grant Stdout --grant Stderr --grant "Exec=$grant" -o "$work/pack"
pack=("$work/pack" "--hirsel-exec=$grant" "$PWD" "$HOME")
H="${HIRSEL:-$HOME/.hirsel/bin/hirsel}"
"${pack[@]}" targets "$RT_BUILD"
"${pack[@]}" fips204 "$RT_BUILD"
"${pack[@]}" stage "$RT_BUILD"
"${pack[@]}" stage "$RT_BUILD" linux-arm64
git ls-files -z -- 'tools/pack-host/*.hirsel' 'tools/pack-host/*.hdata' \
  ':!tools/pack-host/pack-*/native.hirsel' | xargs -0 "$H" fmt --check
"$H" fmt --check --signatures tools/pack-host/pack-{ops,runtime}/native.hirsel
"$H" check "$work/workspace/host" --frozen
"${pack[@]}" static
R="$PWD/tools/pack-host/.build/ordinary.a"
"$H" test "$work/workspace/host" --frozen --backend cranelift --runtime "$R" --cc /usr/bin/cc --rerun -j 2 --test-timeout 300 \
  --grant Foreign=local/pack_ops@0/pack/Host --grant Foreign=local/pack_runtime@0/runtime/Host
"$H" test "$work/workspace/pack-ops" --frozen --backend cranelift --runtime "$R" --cc /usr/bin/cc --rerun -j 2 --test-timeout 300 \
  --grant Foreign=local/pack_ops@0/pack/Host --filter /pack/
"$H" test "$work/workspace/pack-runtime" --frozen --backend cranelift --runtime "$R" --cc /usr/bin/cc --rerun -j 2 --test-timeout 300 \
  --grant Foreign=local/pack_runtime@0/runtime/Host --filter /runtime/
"${pack[@]}" kernel
"${pack[@]}" loaded
"${pack[@]}" live
"${pack[@]}" retire
"${pack[@]}" serving
"${pack[@]}" places
```

[The ABI test](native/driver/checks.hirsel), [loader test](native/driver/checks.hirsel), laws and linked fixtures all use the same staged `ordinary.a`. The socket tests require OpenBSD `nc` and make private working directories.

The [fixture driver](native/driver/proof.hirsel) builds the six loaded modules and checks all five loaded ABI laws in a temporary host workspace. Pass `llvm` after `loaded` for the LLVM backend. The [image driver](native/driver/images.hirsel) builds the two live replacement images and the refusal manifests for the Place tests. For density measurements, run `"${pack[@]}" cohort DIR [TARGET]` with a fresh output directory and pass it to [the density check](native/driver/density.hirsel) with `"${pack[@]}" density HOST DIR [arm64]`. Use the matching static host and add `arm64` for QEMU. The Linux check uses `fuser` to identify the host in its private working directory. The default target is `x86_64-unknown-linux-gnu`.

[The optional helper test](native/driver/proof.hirsel) requires a private delegated Linux cgroup v2 parent and a prebuilt x86-64 sibling helper from `56280604` with the host archive from the same commit. Pass an independently verified digest. The test creates a fresh leaf, sends a cwd via SCM_RIGHTS, observes a real child exit and releases it, disconnects, reaps the helper and removes the leaf. The test runs in a temporary copy with three additional environment grants. The default parent is the caller's own scope. Set `DELEGATED_PARENT` to select another private delegation.

```sh
"${pack[@]}" embedded "$HELPER" "$HELPER_SHA256"
```

## Serving interfaces and evidence

Run the default stage first. It builds the static x86-64 host and prepares the sources shared by both ARM64 builds. Each build refreshes its lock offline and pins its archives in the target output’s `workspace` directory. The x86-64 build stages `.build/workspace` for tests. For macOS, set `LIBSYSTEM_TBD` to an ARM64 libSystem stub and `DARWIN_FRAMEWORKS` to the directory containing CoreFoundation and Security. Set `DARWIN_HEADERS` to override the Zig macOS headers. Run `"${pack[@]}" stage "$RT_BUILD" darwin-arm64` to produce `.build/darwin/pack-host`.

[The target check](native/driver/targets.hirsel) compares two builds of the full runtime, PQ companion, packed kernel and ML-DSA verifier. The full runtime exports 613 symbols on each Linux target and 611 on Darwin ARM64. The ordinary serving archive uses the same source with local launch providers, the resource fix, extra packed operations and no recording entry points. Its symbol count differs from the distribution runtime. The ARM64 build needs GNU cross tools, Clang and LLVM utilities. [The static check](native/driver/checks.hirsel) requires static QEMU with openat2 support. Set QEMU_AARCH64 to the absolute path of the emulator if necessary. The Linux native services use memfd, pidfd and Linux process controls.

[Packed export laws](host/tests/export_abi.hirsel) exercise bound and shared code, CodeSlot dispatch, aggregate values, scalar and SIMD results, overlapping views, recursive data, returned callbacks, mutation and cleanup under failure. The [leaf law](host/tests/leaf.hirsel) rejects signature and waits mismatches before replacement. All nine cases ran on Cranelift and LLVM. The callback case also ran in the evaluator. The platform and Place integration tests exercise separate loader and retirement paths.

The original fixture was removed in `22e2d40d`. Its harness also observed native pointer identity, parked worker borrows, loaded compiler edits and mixed-process recipes. These checks remain open. The [macOS workflow](../../.github/workflows/mac-ci.yml) still requests `mixed_place::density::dormant_dispatch_places` and `dormant_handoff_places`. Each needs 50,000 live Places on 16 KiB pages with a resident increase of at most 512 bytes per Place and 25 MiB total. The current [Place plan](host/place_image.hirsel) refuses handoff tables and charges 1 MiB per Place against an 8 MiB class. A Darwin host and a shared dormant representation are needed before replacing that workflow.

[The packed kernel](native/kernel.hirsel) owns open, admit, stop, close, widen and give-back decisions. The worker installs all six through `HIRSEL_PACK_KERNEL_OPS`. A live leaf widens its funded root by 1,024 bytes and returns them. Requests past its ceiling and available credit are refused. [The host adapter](native/system.hirsel) supplies the host launch and file operations used here. The persistent [spawn thread](native/spawn.hirsel) keeps the kernel's parent-death signal tied to a live creator after a Foreign wait helper returns. [The resource fix](native/resource.patch) tags destructured resource allocations so their prepaid grant is settled on free. [Slab loading](native/slab.hirsel) sorts compiler-emitted relocation runs in private memory before the existing bounds and overlap checks. HIRMOD still requires canonical fixup order.

The kernel's `code.load` dispatch uses the [installed code provider](native/provider.hirsel) and the code-mod pool registry. [The loader test](native/driver/checks.hirsel) checks a single definition of every packed operation, the loader and band symbols, and a static ELF without an interpreter or shared-library dependencies. It scans the final image and the four local archives for Rust and OpenSSL symbols. It runs the pinned platform harness on generated HIRMOD and HIRSLAB images. This covers authenticated admission, signature and pool refusals, 41 → 42 dispatch across eviction, filtered imports, relocated descriptors, revision and PC pins, slab relocation and malformed images.

Use `.build/pack-host-static` in a private directory owned by the caller with mode 0700. The socket services print `ready` after binding. They verify the peer UID and hold a lock across the listener lifetime. A restart can remove an abandoned socket. A regular file, symlink or live listener at the same path prevents startup. Lock files remain for reuse. The server closes its listener and removes its socket before acknowledging `stop`.

* `serve-module CURRENT DIGEST NEXT DIGEST MEMBER SIGNATURE` accepts two local file names and four 32-byte hexadecimal values from a **trusted launcher**. Only use independently authenticated release pins for code trusted to run inside the host. Arbitrary native instructions can access the host process. The leaf ABI is SysV `() -> u64`, with no imports, fixups, extra data or waits. Each connection to `module.sock` accepts one line. `health` and `call` execute the selected leaf and reply `ready VERSION VALUE`. `replace` publishes the prechecked second offer once at version 1 and calls it. `stop` drains the execution. Socket requests supply no executable bytes, digests, addresses or registrations.
* `PACK_HOST_SOCKET=1 pack-host serve` listens on `compiler-<resident SHA-256>.sock` in the user’s private `$XDG_RUNTIME_DIR/hirsel/` directory. Without an absolute runtime root it uses the host’s per-user runtime directory or `/tmp/hirsel-<uid>`. Each stream beginning with `session v1` gets its own sealed compiler child. A client can reuse compilation state across requests on the same connection. The listener serves up to 32 simultaneous sessions. `health` returns `ready`, and `pack-host serve --stop` works from any directory with the same runtime root. The host acknowledges stop immediately. Running sessions finish their replies before the host exits. With no sessions the configured `idle_exit` is measured in seconds. Plain `serve` retains stdin/stdout operation.
* Install the staged `.build/packed-place` as `packed-place` in the private directory for compiler requests. `offline-preflight TOOLCHAIN` accepts a packed request on stdin and checks the compiler exit, exact 36-byte Proved reply and expected toolchain. `packed-place VERB [FLAG]` passes binary requests and replies through to the pinned compiler. Supported verbs are `admit-serving [--recipes]`, `assemble-packed [--offline-pack7]`, `describe-packed [--preview]`, `assemble-dedicated`, `startup-projection`, `late-load` and `link-closure`. A wire reply can contain a refusal even on process success.

### Local Place deployments

Run `pack-host-static serve-places MANIFEST SHA256 [MANIFEST SHA256 ...]` with a trusted, independently authenticated SHA-256 for each manifest. All paths are single file names in the private working directory. Each UTF-8 manifest starts with a positive decimal revision number followed by one space-separated line per Place.

```text
REVISION
NAME POOL MODULE HIRMOD_DIGEST SCHEMA SEED_FILE SEED_SHA256 INPUT EXPECTED [MOUNT]
```

The module digest is the HIRMOD Merkle identity. The schema is the Store schema fingerprint. Both and the Seed file SHA-256 are 32-byte hex values. Probes take and return unsigned 64-bit integers. Revisions strictly increase. Each name occurs once per revision. Pool numbers are nonzero and may repeat. Places in the same pool form one [HostPool class](native/group.hirsel). The optional nonzero `MOUNT` binds a Store mount scoped to its pool. Names, order, pool assignments, schemas, mounts and the registered binding keys must survive upgrades. Keep the pinned module and Seed files available for rollback. If the predecessor cannot be reopened, a manual rollback leaves the current revision serving. If no healthy revision can be recovered after a liveness failure, the service shuts down. The manifest, module and Seed limits are 64 KiB, 16 MiB and 1 MiB respectively.

[Admission](host/place_image.hirsel) checks the v3 ABI, private entries, table layout, Runner accessor descriptors and relocations, adapter instance, signature and capture type. It resolves permitted imports and relocates against a reserved address range. [The worker](native/place.hirsel) seals one memfd per image with separate RX text and read-only non-executable data. It runs the named activator, checks registration facts, reads the key and enters the generated serving wrapper. Each worker supplies its own Clock, Seed, empty Args and one-use ServingEntry. The factory must return successfully. Calls use the generated `bound_compute[u64,u64]` adapter and the registered capture. An optional second registration uses `bound_granted[(),u64,u64]` with a `Direct(())` job grant, and its key must share the Compute codec suffix. This ABI is pinned to the tested Runner layout with a 1 MiB Place allowance. Only run trusted native modules here. These in-process grants do not sandbox arbitrary machine code.

[The deployment service](host/deployment.hirsel) reports readiness after every initial probe succeeds. Send one newline-terminated command per connection to `places.sock`.

| Command | Effect |
| --- | --- |
| `call NAME NUMBER` | Dispatch to the selected Place with a fresh checkout. |
| `call NAME granted NUMBER` | Dispatch to the Granted binding. |
| `call NAME transaction NUMBER`, `call NAME read` | Commit the Compute reply to the Place's Store mount, or read the committed value. |
| `call NAME put KEY VALUE [KEY VALUE ...]` | Commit a batch to one mounted Store. Each byte string uses lowercase hex, with `-` for the empty string. |
| `call NAME get KEY` | Read `value HEX` or `empty` when the key is absent. |
| `call NAME schedule MS NUMBER` | Queue a Compute call with a Store write after a delay of 0 to 60,000 ms. At most 64 calls can wait. |
| `health`, `call` | Execute all routed probes. The foreground loop also probes every second between requests. |
| `canary` | Start and probe the first Place of the next revision. Route only its calls to the candidate while retaining the complete predecessor. |
| `replace` | Stage the remaining workers, probe the complete set and switch routes together. Without a canary this stages the whole revision. |
| `rollback` | Discard the pending canary or reopen and probe the last committed predecessor from its pinned files. A failed stage or probe triggers rollback automatically. A rejected candidate is consumed. |
| `status`, `revision`, `tail` | Return active count and pending revision, committed revision, or the journaled revision history. |
| `stop` | Drain pending then current workers in reverse manifest order and remove the socket. SIGTERM performs the same cleanup and exits 143. |

The local schedule queue is volatile. A restart loses waiting calls and retains committed Store writes. Each call targets the named Place’s manifest slot. At dispatch it follows ordinary routing through canary, replacement and rollback. A change to the slot’s name, pool, Store mount or schema fails the call before execution.

Every committed promotion, rollback and rejected candidate is written to `places.state` before the reply. [The journal](host/journal.hirsel) holds one SHA-256-checksummed frame. The frame binds the history to the pinned manifest digests of every revision it consumed. [`durable_publish`](native/resident.hirsel) writes `.places.next`, syncs it, renames it over the journal and syncs the directory. An empty `places.state` directory is replaced by `RENAME_EXCHANGE`. On start the service replays the frame and reopens the committed revision. It refuses truncated, corrupted, rebound, out-of-order or uncommitted frames, and it never reads a torn `.places.next`. A canary that was never promoted is not resumed. Set `PACK_HOST_LISTENER_FD` to a bound, listening Unix stream socket for `places.sock` owned by the caller. The service then adopts that socket instead of binding. It leaves the socket in place on `stop`, so the supervisor keeps the backlog across a restart.

[Store mounts](host/mounts.hirsel) persist a declared `result: u64` cell and a `Table[Bytes, Bytes]` per pool and mount. Requests must fit in a 65,535-byte line including the newline. A complete snapshot must fit in 65,536 bytes and each encoded key must fit the Store key limit. A successful transaction commits to the local Store and publishes `places.store.POOL.MOUNT` before acknowledgement. The canonical SHA-256 frame binds pool, mount, schema, the optional result and every row in strictly increasing key order. The reader rejects duplicate keys, alternate encodings and the obsolete cell-only format. The host writes and fsyncs `.store.next`, renames it over the snapshot and fsyncs the directory under the listener lock. It restores the cell and rows together before readiness, ignores torn staging files and refuses malformed or misbound snapshots. A publication error stops the service so a dirty in-memory value cannot be served. A failure after rename can leave the new value visible without an acknowledgement. Deployment rollback preserves committed Store data. Scheduled writes use the same path once executed. The pending queue is volatile.

[The live smoke](native/driver/places.hirsel) builds two modules from source. Both Places share pool 7 and Store mount 15. It checks a Granted call, a Store transaction read by the other Place, a scheduled write and a stalled call that is refused while the other Place keeps serving. It checks values 41/41 → 42/41 → 42/42, real calls, a failing probe, a wrong Seed, rollback to the predecessor, 2/3/2 sets of mappings and fds, socket removal, and TERM 143 with a stalled call in flight. [The restart smoke](native/driver/restart.hirsel) runs the static host under an [inherited listener](integration/listener.c). It sends `SIGKILL` during a canary and restarts at revision 1. It then promotes revision 2 and sends `SIGKILL` again with a torn staging file. Sixteen clients queued on the listener while the host was down all receive `web 42`. The restarted host recovers revision 2 and rolls back to 41, and a further restart still reports revision 1. A truncated frame, a flipped checksum and a nonempty directory are each refused. The same check reads the scheduled 43 after restart, commits 41 via web and reads it via api after the first crash. It then commits 42, reads it after the second crash, rolls the code back to 41 and reads 42 again after restart. A blocked staging path prevents acknowledgement and preserves 42. Truncated, modified and symlinked snapshots all fail startup. The normally linked host also rolls back when the second Place fails after canary success and stops with a canary pending. The [live laws](integration/place_laws.hirsel) check lease identity and simulate a post-promotion probe failure by changing the expected result. The [guest](integration/guest.hirsel) erases a resource containing a string literal, retries a mismatched take and drops the restored resource through Held.

[Cross-Place calls](pack-runtime/worker.hirsel) use `compute_from` with a source and receiver checkout in the same or different HostPool classes. The receiver owns one reply. The worker automatically pins the source's read-only data band for the reply literal or recorded guest failure. A successful numeric reply carries the factory descriptor by default. A native adapter can return a borrowed literal and a Held handle together through `hpr_place_reply`. The parent checks image bounds and detaches pre-fork handles from the original owner. A child-created handle stays in the child address space. The receiver pin keeps the originating group alive. Final drop signals the child over a private socket, runs the original cleanup there and reaps it before unpinning the image. The receiver reads via `message`. Ordinary checkout release or receiver shutdown runs originating cleanup and drops the pin. No separate escape or drop-escape call is needed. [The ABI test](integration/ownership.c) checks both paths with a 41 → 42 replacement, refuses a foreign handle and a foreign data band, and verifies the old RX and R/NX mappings and memfd in `/proc/self/maps` and `/proc/self/fd` until the last reply drops. An independent code handle test shows that `code.bind` and `code.share` preserve a retired Place descriptor and that the final `code.drop` removes its backing. The compiler-emitted Place law exercises a real `fail("guest cause")` and a successful reply across promotion.

The worker checks a Held cleanup function against its own text and scopes live handles to that worker. The runtime checks the type witness. Shutdown drains accepted calls, revokes checkouts, invokes the originating table release and drops residual Held owners in reverse registration order before unmapping and closing the fd. [The separate static ABI test](integration/ownership.c) uses instrumented trampolines to observe four cleanup callbacks across two generations, reject foreign handles, cleanup functions and Seed grants, and check both mappings and fd closure after retirement. The host literal read copies a factory descriptor only under its owning checkout and registration. A string literal, a recorded cause or the registration table can escape to another Place through the [escape API](pack-runtime/worker.hirsel). The C ABI `hpr_transfer_held` also transfers a Held owner. Each escape takes a counted pin on the originating image and is charged to the retired budget. Only the named recipient can read or drop it. A literal or cause must lie in the image's R/NX data segment. Dropping a Held escape runs its originating cleanup on the shared pool thread. A table escape defers the originating release until the last one is dropped after retirement. The image then leaves its class. When the pin count reaches zero, the mapping and memfd are reclaimed. The static ABI test escapes a literal, a cause and a Held owner from generation 1 to generation 2. It then promotes 41 → 42 and retires generation 1. The RX and R mappings and the memfd stay in `/proc/self/maps` and `/proc/self/fd` until the Held drop runs the originating cleanup, and then disappear. The live laws check the same order on compiler-emitted Places during a real canary and promotion. They show that the old pin is revoked, the literal stays readable and pool membership falls from 3 to 2 when the table drops. They also show that a guest `fail` cause outlives the last worker in its pool.

### Other interfaces

| Path | Live evidence | Remaining coverage |
| --- | --- | --- |
| [Serving worker](native/run.hirsel) | [Hirsel admission](host/leaf.hirsel) checks the Merkle root, member and signature before mapping. Sealed RX pages reject writes. The real installer runs on first offer. The ABI test checks Prepare status 23, eight overlapping checkouts, 41 → 42, old calls returning 41, final unmapping, descriptor closure and zero remaining module maps and fds. | One grantless worker thread per execution serializes leaf calls. The root factory mapping stays pinned until close. Fixed 8 MiB root ceiling, 4 MiB initial funding and 128 MiB retired pool budget. No preemption of a nonreturning native leaf. |
| [Ownership laws](host/tests/leaf.hirsel) | Bad Merkle data, wrong signature, wrong epoch, cross-owner invocation and release, and revoked leases are refused. A mismatched Held take preserves the original checkout across replacement. Stop revokes remaining checkouts. | These host laws exercise checkout identifiers. The pool tests also exercise post-fork Held cleanup across classes. The receiver cannot dereference arbitrary child heap pointers. |
| [Launcher](host/native_worker.hirsel) | Sealed executable, registry settings rewrite, argv, cwd, exit 23, direct child TERM forwarding and exact shell exit 143. The module server also removed its socket and exited 143 on TERM. | Embedded mode uses fd 3 without stdio. Both paths use an empty child environment. Slabs, isolated services, Places, resolver and called slots need their service owners. |
| [Resident compiler](native/resident.hirsel) | Stale socket recovery, conflicting owner refusal, health, four simultaneous streams with second-request reuse, stop acknowledgement, idle exit and socket removal. | Foreground supervision only. Clients must select the directory and compiler. There is no cross-connection incremental cache. |
| [Compiler and admission](host/compiler.hirsel) | Real Proved and Unassembled responses, wrong toolchain rejection, admission with recipes, startup projection, qualified and unqualified late loads and an ordered link-closure digest. | No automatic grant-verdict loop, scratch CAS, link or exact build fallback in the live command. The private batch API still requires these callbacks. |
| `pack` | [Standalone library](host/archive.hirsel) and exclusive publication. The 183-byte v7 fixture matched the installed packer byte for byte and passed `prepare-closure`. Existing files survived a repeated publish. | No full source type check, application packing, published dependency closure, Store publication or general lock resolution. Limited manifest fields and empty toolchain authority. |
| `tape verify/inspect/prune` | Format 36 checksums, raw blob digests, sequences, terminal frames, credential gate and exclusive private outputs. Inspection and pruning matched the installed CLI byte for byte on the fixture. The installed verifier accepted the pruned result. | Root-only recordings without grants, restricted event set, no sealed or shared histories, child pruning, replay or full violation reports. Other streams and events are refused. |
| `settings describe`, `--show-settings`, `op inspect`, `toolchain show` | Live settings, plan file, current-directory package/workspace pin, absolute XDG and HOME fallback. | Only project pin evidence. No ancestor search, installed lease, override, install, upgrade or signed catalog. The language reserves `HIRSEL_*` environment names. |
| Dev controls and `status --context dev` | [Peer client](host/cli/control.hirsel) accepts an already connected, current-project Unix stream on fd 3 with `PACK_HOST_DEV_FD=3`. A socket fixture exercised status 0/1/75, link hold, stop acknowledgement and checkpoint refusal. | No automatic discovery, full dev loop, wait for complete shutdown, calls, replay or live deployment. Acknowledgement alone does not establish teardown. The launcher must bind the channel to the correct project. |

The program has native process authority. Use a private working directory. File publication accepts a leaf in that directory or a direct child and never replaces an existing output. The unstamped build reports `0.0.0-dev`. Unsupported commands fail explicitly.

## Historical production coverage before Wave 5

Physical lines at the Wave 2 and 3 base, including comments and whitespace. The counts omit tests, fixtures, fault laws and inline test sections. The launcher count comes from the Wave 2 module inventory below. Host LOC counts production sources under `host` once. Shared LOC counts canonical modules staged from `compiler/hirsel-cli-args` separately. The counts describe source ownership and do not measure behavioral parity.

| Rust crate | Rust | Host | Shared | Implemented and remaining |
| --- | ---: | ---: | ---: | --- |
| hirsel-cli-launcher | 64,454 | 7,687 | – | Supervision, admission, session, replacement and recovery plus `cli/` deployment, dev, fleet, operator, toolchain and tape policies. Live owner services remain. |
| hirsel-pack | 2,281 | 548 | – | `binding`, `instance`, `pools` check activation, Transact members, candidate ownership, frozen layout, wake, dispatch, publication and worker borrows. Runtime still owns code and guest memory. |
| CLI argument grammar | 3,636 | 184 | 10,263 | `main` uses the full command, flag, option and schema tables. Many parsed requests still need handlers. |
| hirsel-cli-output | 852 | 213 | 915 | `output`, shared render and startup commands handle usage, refusal, settings, plans, quoting and version. Remaining command-specific edits, diagnostics and follow-up actions need their producers. |
| hirsel-launch | 682 | 472 | – | `launch` and `image` check ELF64, Mach-O and slab sections, services, seed frames, argument handoff and termination. Process launch, signal forwarding and live Places and resolver channels remain. |
| hirsel-host-tools | 1,227 | 100 | – | `paths` handles program lookup, runtime directory and boot identity. Descriptor and image operations use Runtime. OS process, installation, accounting and filesystem operations remain. |
| hirsel-dirs | 52 | 32 | – | `paths.resolve` selects absolute XDG and home paths from supplied environment values. The native CLI has no ambient environment grant. |
| hirsel-config-schema | 2,367 | 381 | 1,541 | `configure`, `settings`, resident settings and startup version check assignments, budgets, handover, runtime slots and registration. Host file decoding, user configuration, package projection and installed discovery remain. |
| hirsel-durable-publish | 137 | 70 | – | `durable` syncs staged files and trees, replaces files and creates directories without replacement. File no-replace and replacing empty directories still need equivalent rename operations. |
| **Total** | **75,688** | **9,687** | **12,719** | Excludes the source preparer, generated settings text, evaluator, Unicode and Runtime dependencies. |

This checkout still contains the historical `hirsel-cli-operator` manifest. Its files are outside this migration. The `operator_cli` entries below belong to `hirsel-cli-launcher`.

## Host contract
Use one serialized `Supervisor` across destinations and one `Host` per locked pool with a fresh worker identity on each restart. Bind each child before starting it and unbind on refusal or retirement. `spawn_worker` uses the sealed handle, requires descriptor 3 and reserves one slot. `reap_worker` retains that slot until wait, group cleanup and destination release all succeed.

`receive_start` consumes a bounded packet from the checked order stream. The opener must verify the image, assume ownership of all activated rights and execution state on success, and clean up on refusal. The host rolls back the root on refusal. Run `overdue` independently of blocked reads. Deliver each action before reusing a child identity. Pass monotonic milliseconds for loans and staging, nanoseconds for Places input. Reap only after execution ends. See [workspace guarantees](../../docs/spec/packing.md#L1891).

`SlotOps.stage` authorizes and registers a candidate against the supplied checkout. `publish` must check the predecessor, digest, registration and live lease atomically with the swap. Failure leaves the candidate available for abandonment. A failed development publish also kills the execution. Call `reap_replaced` until no predecessor remains.

`dispatch` consumes one session body. Pass its `Service` results through `admission_request` and route remaining requests to their owners. Use the same time base for admission deadlines and observations. Deliver `Work` to the worker identified by its serial and attempt. Recheck approval against current policy on resume. Supply verified recipe facts, canonical grant units and sizing evidence to `summary`. Use `verified`, `worker_failed` and `assembled` for replies. Hold the publication lock through collection. Call `reset_admissions` and `reconnect` together on session loss.

For Hub sources the worker seals a package view before compilation. It verifies staged package contents, identities and versions and enforces Git source approvals. Only pass trusted compiler results from that view to `verified`. The library checks pin coverage and provenance, the receipt's submission, lock, toolchain and recipe digests, and the separate Green manifest digest. A declared supplied root alone cannot establish that its contents are present.

## Cutover and deletion blockers

1. **Worker execution.** Up to 32 HostPool classes each have an 8 MiB class budget and share a worker within the class. Compute and Granted calls use forked children with a parent-death signal and a 250 ms deadline. Guest heap changes therefore cannot persist. In-process preemption, installed-binding handoff and LaunchPlan delivery through the [order-stream owner](host/native_slot.hirsel) remain open.
2. **PACK-14 and PACK-16.** [Typed laws](host/tests/typed.hirsel) exercise signatures, activation and Held. Automatic delivery covers the shared-pool reply ABI, image-backed literals and recorded literal causes, and Held owners created before or after fork across classes. General child-heap extraction and formatted causes need a wider typed transport. Table leases still use the explicit API.
3. **Command owners.** The on-disk mount covers the result cell and a byte-keyed table. General Store databases, durable pending jobs, coordinated multi-mount commits, escrow, Front, fleet, operator and socket activation beyond `PACK_HOST_LISTENER_FD` remain open. Resolve the matrix above and connect verified compiler results to worker receipts, link proof and publication before switching the installed entrypoint.
4. **Build consumers.** On this base, consumers outside the nine include cli, cli-bin, cli-operator, cli-package, distribution, bundled, code-admission, compiler, core-check, core-driver, core-net, driver-fixtures, llvm-lazy, meter, pkg, pkg-registry, prof, rt-reactor, sdk, store, test-runner and working-sets. Migrate remaining imports, manifests, build targets, lock entries and fixtures as one coordinated cut. The historical inventory below describes an older migration snapshot.

## Conditional single-pass deletion

Do not run this while the gates above are open. Once all owners and non-deleted consumers have migrated and the replacement entrypoint passes the full product suite, stage the eight directories together from the repository root. Review the remaining references and validate the resulting workspace before committing the cut.

```sh
git rm -r -- \
  crates/hirsel-cli-launcher \
  crates/hirsel-cli-output crates/hirsel-launch crates/hirsel-host-tools \
  crates/hirsel-dirs crates/hirsel-config-schema crates/hirsel-durable-publish
git diff --cached --check
git grep -nE 'hirsel[-_](cli[-_]launcher|pack|cli[-_]args|cli[-_]output|launch|host[-_]tools|dirs|config[-_]schema|durable[-_]publish)\b' \
  -- 'Cargo.toml' '**/Cargo.toml' 'Cargo.lock' '**/BUCK' '**/*.bzl' '**/*.rs'
```

## Wave 2 launcher inventory
200 files retain 64,454 physical lines of 117,223 under `crates/hirsel-cli-launcher/src`. Follow module declarations from `lib.rs` on both platforms, omit test, fixture and fault-law items and retain comments and whitespace. Generated operator wire outside this directory is excluded. These classifications record the starting point before unification. A has an existing Hirsel owner in Platform launcher wire, Runner rooms, Store writable-directory checks or plan rendering. B needs Hirsel wiring or policy using existing APIs. C needs one or more host capabilities below, directly or through its service. Mixed files use the remaining work. This source classification does not establish behavioral parity.

| Source prefix (omit `.rs`) | A · reuse (11) | B · implement (64) | C · host dependency (125) |
| --- | --- | --- | --- |
| `.` | — | `dev_client` `incident` `launch_settings` `lib` `native_kit` `offline_preflight` `packed_place` `tape_desk` `tape_prune` `toolchain` | `checked_file` `child_env` `describe` `dev_telemetry` `fd_message` `inspection` `operator` `operator_cli` `owner_publications` `packed_writer` `replay_outputs` `sealed_store` `secret_cli` `tape_cli` `tape_portable` `tape_telemetry` |
| `driver_release` | — | — | `boundary` `installed` `linked` `mod` |
| `host` | `wsl_storage` | `secret_prompt` | `fleet_clock` `mod` `packed_writer` `sealing` |
| `host/linux` | — | — | `cross_kernel` `cross_kernel_supervision` `platform_image` `spawn` |
| `host/darwin` | — | — | `platform_image` `spawn` |
| `launcher` | `admission` `frame` `grants` `protocol` `session_child_wire` `session_codec` `session_event_wire` `session_room` `wanted` | `admission_summary` `admit_work` `admitting` `code_job` `cores_settings` `cutovers` `deleting` `dev_catalog` `dev_desk` `dev_history` `dev_history_wire` `dev_images` `dev_stage` `embedded_host` `flight` `hub_calls` `lifecycle` `local_opener` `open_publish` `package_staging` `places` `published_source` `recovery` `recovery_code` `restoring` `session` `session_calls` `session_execution` `session_host` `session_mode` `store_open` | `activation` `admit` `assemble` `assets` `bootstrap` `bounded` `capture` `cgroup` `cli` `code_publication` `control_session` `dev` `dev_approval` `dev_packed` `envelope` `fork_claim` `fork_job` `fork_point` `fork_target` `found` `gate` `group_dir` `handover` `ingress` `joining` `journal` `link` `local_bucket` `loopback` `mod` `objects` `operator_remote` `pack_host` `place_dir` `ready` `reaping` `sealed` `seat` `seat_erasure` `secret_rights` `spawn` `stderr_tail` `stores` `supervision` `telemetry` `up` |
| `launcher/assets` | — | `collect` | `generation` |
| `launcher/ingress` | — | `site` | `order` |
| `launcher/pack_host` | — | `admitted` `candidate/supplier/hub` `packed_place` `wire` | `candidate` `candidate/supplier` `candidate/supplier/bind` `describe` `dev_control` `dev_control/relay` `dev_module` `front` `notices` `prepare` `workspace` |
| `launcher/spawn` | — | — | `inspection` `journal` `layout` `packed_prepare` |
| `launcher/supervision` | — | `pack_slots` `packed_replacement` `places_input` `stderr` | `control` `custody` `dev` `front` `front/inventory` `front/relay` `front/service` `handover` `listening` `packed` `pending` `places` `start` `start/ownership` `tail` |
| `launcher/up` | — | `ready` | `reconcile` `runner` `runner/revision` |
| `operator` | — | `wire` | — |
| `operator_cli` | `plan_render` | `bounds` `class_history` `config` `config/lower` `execution` `helper_output` `operators` `pairing` `transport` `transport/tls` | `bucket` `context` `control_bucket` `pairing/invitation` `pitr` `pitr_decision` `receipt` `store_desk` `store_export` `store_horizon` `store_process` `store_served` `wait` |
| `native_kit` | — | — | `installed` |
