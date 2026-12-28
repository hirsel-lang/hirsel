# Packed serving host

The local serving host uses the unified Hirsel runtime, a packed kernel and a code loader. Hirsel supplies the foreign [socket and file operations](native/sockets.hirsel) and [process supervision](native/supervise.hirsel). The installed launcher and macOS workflow are unchanged.

## Build and run

Run from the repository root with the installed self-host compiler, a prebuilt v3 `rt-build` (tested SHA-256 `6f3f172f0073395e6756735cb851afb72d627dc421ac84cd114e8e60dfe4dbec`), GCC, and binutils for x86-64 and ARM64. Use a private build tree. [Staging](native/driver/stage.hirsel) uses the local [pack-ops](pack-ops/) and [pack-runtime](pack-runtime/) packages and the [runtime headers](../../runtime/include/). [The build launcher](../ci/pack_host/main.hirsel) stages the [native driver](native/driver/) with the [module ABI](../../compiler/hirsel-packed-place/rows.hirsel) and copies the compiler's [module format](../../compiler/hirsel-packed-place/hirsel_mod.hirsel) into `mod` and pins its build tools in an Exec policy. The driver compiles the kernel, system and loader objects and binds pack imports against the target runtime archive. The loader registry and pack imports use the same slot order. The registry leaves the decoder and libc helpers weak, so a program that links neither refuses code that needs them. The [module package](mod/hirsel.hdata), [packed grant providers](native/adapters/) and [loader](native/loader/) are tracked here. The loader uses the checkout’s Linux host primitives. Staging copies the host’s command, settings and package sources from [the CLI package](../../compiler/hirsel-cli-args/) and its siblings in this checkout, and builds them with the self-host compiler unless `HIRSEL` names another. [The decoder build](native/driver/decode.hirsel) compiles the checkout’s closed Hirsel guest evaluator with the native CLI and the [native entry](../../runtime/hirsel-native-host/decode.hirsel) that calls it. The CLI refuses to build it if this checkout’s core differs from its own. Staging regenerates the Foreign header and pins the local archive. [The archive driver](native/driver/archive.hirsel) builds the checkout’s packed-place worker if it is absent. The driver builds both foreign archives from Hirsel, attaches each package’s ABI text and pins them in the staged manifests. The Linux runtime archive holds one member with the packed runtime, kernel and decoder. It exports only `hpr_*`, so it shares a program with the standard shell without meeting that shell’s own runtime. `hirsel build` links the host. Rerun staging after changing a native input, compiler or source dependency. Grant both Foreign interfaces only to a trusted worker.

Operator enrollment links the live runtime Ed25519, SHA-512 and HMAC primitives directly. The [key adapter](native/operator.hirsel) checks the Random grant and single signing policy, meters work and stores the key pair in a wipe-on-drop secret. [ML-DSA-65](../../runtime/hirsel-rt-tls/mldsa/keys.hirsel) uses the runtime Keccak sponge for key generation, hedged signing and verification. Signing draws fresh randomness, uses an empty context and wipes temporary secrets. [The conformance harness](native/driver/vectors.hirsel) reads the checked-in FIPS 204 vectors with the shared JSON projection package. It compares all 25 key pairs and 60 signatures byte for byte and checks 30 verification decisions on both Linux architectures. It uses no downloaded crypto source. Vector agreement does not establish side-channel resistance or certification.

[The policy generator](../ci/pack_policy/main.hirsel) names the native compiler and system tools. The launcher creates a separate Exec policy for each operation. Use Bash for the command array below and run one command at a time in this checkout. Use `"${pack[@]}" system "$RT_BUILD"` to stop after pinning both foreign archives in `.build/workspace`, which is enough to test `pack-ops` and `pack-runtime`. The full stage also links the host.

```bash
set -eo pipefail
native="$HOME/.cache/hirsel/self-host/hirsel"
make -sf runtime/tests/Makefile HIRSEL="$native" RT_BUILD="$RT_BUILD"
work=tools/pack-host/.build
mkdir -p "$work"
"$native" build tools/ci/pack_policy --offline --dir . --grant Stderr -o "$work/policy"
tools=/usr/bin/; [[ ! -x /usr/bin/gnuenv ]] || tools=/usr/bin/gnu
"$work/policy" "$PWD" "$HOME" "$tools"
grant=$(<"$work/launch.grant")
"$native" build tools/ci/pack_host --offline --dir . \
  --grant Env=HIRSEL,QEMU_AARCH64,DELEGATED_PARENT \
  --grant Tasks --grant Stdout --grant Stderr --grant "Exec=$grant" -o "$work/pack"
pack=("$work/pack" "--hirsel-exec=$grant" "$PWD" "$HOME")
H="${HIRSEL:-$native}"
"${pack[@]}" targets "$RT_BUILD"
"${pack[@]}" fips204 "$RT_BUILD"
"${pack[@]}" stage "$RT_BUILD"
"${pack[@]}" stage "$RT_BUILD" linux-arm64
git ls-files -z -- 'tools/pack-host/*.hirsel' 'tools/pack-host/*.hdata' \
  ':!tools/pack-host/pack-*/native.hirsel' | xargs -0 "$H" fmt --check
"$H" fmt --check --signatures tools/pack-host/pack-{ops,runtime}/native.hirsel
"$H" check "$work/workspace/host" --frozen
"$H" test "$work/workspace/host" --all --frozen --rerun -j 2 --test-timeout 300 \
  --grant Fs --grant Net --grant Tasks --grant Clock --grant Random \
  --grant Foreign=local/pack_ops@0/pack/Host --grant Foreign=local/pack_runtime@0/runtime/Host
"$H" test "$work/workspace/pack-ops" --all --frozen --rerun -j 2 --test-timeout 300 \
  --grant Foreign=local/pack_ops@0/pack/Host --filter /pack/
"$H" test "$work/workspace/pack-runtime" --all --frozen --rerun -j 2 --test-timeout 300 \
  --grant Foreign=local/pack_runtime@0/runtime/Host --filter /runtime/
"${pack[@]}" kernel
"${pack[@]}" loaded
"${pack[@]}" live
systemd-run --user --wait --pipe --quiet --collect -p Delegate=yes \
  --working-directory="$PWD" \
  bash -euc 'd="/sys/fs/cgroup$(sed -n "s/^0:://p" /proc/self/cgroup)"; mkdir -p "$d/run"; while read -r p; do echo "$p" > "$d/run/cgroup.procs"; done < "$d/cgroup.procs"; exec "$@"' \
  -- "${pack[@]}" retire
"${pack[@]}" serving
```

`retire` creates a child cgroup under the process's own cgroup v2 directory, so it requires a delegated cgroup and refuses with a clear error when run in a read-only session scope. The `systemd-run --user` command above starts a delegated scope and moves every PID in `cgroup.procs` into a `run/` child before invoking `retire`.

[The ABI test](native/driver/checks.hirsel), [loader test](native/driver/checks.hirsel), laws and linked fixtures all use the objects staged in `ordinary.a`. The socket tests require OpenBSD `nc` and make private working directories.

[The optional helper test](native/driver/proof.hirsel) requires a private delegated Linux cgroup v2 parent and an x86-64 [exec helper](../../runtime/hirsel-exec-helper/) built from the same commit as the host archive, as linux-ci does. Pass an independently verified digest. The test creates a fresh leaf, sends a cwd via SCM_RIGHTS, observes a real child exit and releases it, disconnects, reaps the helper and removes the leaf. The default parent is the caller's own scope. Set `DELEGATED_PARENT` to select another private delegation.

```sh
"${pack[@]}" embedded "$HELPER" "$HELPER_SHA256"
```

## Serving interfaces and evidence

Run the default stage first. It builds the x86-64 host with `hirsel build` and prepares the sources shared by both ARM64 builds. Each build refreshes its lock offline and pins its archives in the target output’s `workspace` directory. The x86-64 build stages `.build/workspace` for tests. Foreign archives link into x86-64 Linux programs only, so the `linux-arm64` and `darwin-arm64` stages stop after their archives and produce no host.

[The target check](native/driver/targets.hirsel) compares two builds of the full runtime, PQ companion, packed kernel and ML-DSA verifier. The ordinary serving archive uses the same source with local launch providers, the resource fix, extra packed operations and no recording entry points. The ARM64 build needs GNU cross tools. The ARM64 checks require static QEMU with openat2 support. Set QEMU_AARCH64 to the absolute path of the emulator if necessary. The Linux native services use memfd, pidfd and Linux process controls.

[Packed export laws](host/tests/export_abi.hirsel) exercise bound and shared code, CodeSlot dispatch, aggregate values, scalar and SIMD results, overlapping views, recursive data, returned callbacks, mutation and cleanup under failure. The [leaf law](host/tests/leaf.hirsel) rejects signature and waits mismatches before replacement. [Typed laws](host/tests/typed.hirsel) exercise signatures, activation and Held. The platform and [retirement](integration/retire.c) tests exercise separate loader and unmapping paths. [The ownership test](integration/ownership.c) rejoins split sockets, drops an unread channel item and ends a provider under waiting clients.

The original fixture was removed in `22e2d40d`. Its harness also observed native pointer identity, parked worker borrows, loaded compiler edits and mixed-process recipes. These checks remain open. The [macOS workflow](../../.github/workflows/mac-ci.yml) no longer runs the dormant-Place density gates, for dispatch and handoff Places. Each needs 50,000 live Places on 16 KiB pages with a resident increase of at most 512 bytes per Place and 25 MiB total. A Darwin host and a shared dormant representation are needed before the gates can return.

[The packed kernel](native/kernel.hirsel) owns open, admit, stop, close, widen and give-back decisions. The worker installs all six through `HIRSEL_PACK_KERNEL_OPS`. A live leaf widens its funded root by 1,024 bytes and returns them. Requests past its ceiling and available credit are refused. [The host adapter](native/system.hirsel) supplies the host launch and file operations used here. The persistent [spawn thread](native/spawn.hirsel) keeps the kernel's parent-death signal tied to a live creator after a Foreign wait helper returns. [Resource allocation](../../runtime/hirsel-rt-kernel/bare/drain.hirsel) tags destructured resource allocations so their prepaid grant is settled on free. [Slab loading](../../runtime/hirsel-native-host/shared_slab.hirsel) sorts compiler-emitted relocation runs in private memory before the existing bounds and overlap checks. HIRMOD still requires canonical fixup order.

The kernel's `code.load` dispatch uses the [installed code provider](native/provider.hirsel) and the code-mod pool registry. [The loader test](native/driver/checks.hirsel) checks a single definition of every packed operation and the loader and band symbols. It scans the three local archives for Rust and OpenSSL symbols. It runs the pinned platform harness on generated HIRMOD and HIRSLAB images. This covers authenticated admission, signature and pool refusals, 41 → 42 dispatch across eviction, filtered imports, relocated descriptors, revision and PC pins, slab relocation and malformed images.

Use `.build/pack-host` in a private directory owned by the caller with mode 0700. The socket services print `ready` after binding. They verify the peer UID and hold a lock across the listener lifetime. A restart can remove an abandoned socket. A regular file, symlink or live listener at the same path prevents startup. Lock files remain for reuse. The server closes its listener and removes its socket before acknowledging `stop`.

* `serve-module CURRENT DIGEST NEXT DIGEST MEMBER SIGNATURE` accepts two local file names and four 32-byte hexadecimal values from a **trusted launcher**. Only use independently authenticated release pins for code trusted to run inside the host. Arbitrary native instructions can access the host process. The leaf ABI is SysV `() -> u64`, with no imports, fixups, extra data or waits. Each connection to `module.sock` accepts one line. `health` and `call` execute the selected leaf and reply `ready VERSION VALUE`. `replace` publishes the prechecked second offer once at version 1 and calls it. `stop` drains the execution. Socket requests supply no executable bytes, digests, addresses or registrations.
* `PACK_HOST_SOCKET=1 pack-host serve` listens on `compiler-<resident SHA-256>.sock` in the user’s private `$XDG_RUNTIME_DIR/hirsel/` directory. Without an absolute runtime root it uses the host’s per-user runtime directory or `/tmp/hirsel-<uid>`. Each stream beginning with `session v1` gets its own sealed compiler child. A client can reuse compilation state across requests on the same connection. The listener serves up to 32 simultaneous sessions. `health` returns `ready`, and `pack-host serve --stop` works from any directory with the same runtime root. The host acknowledges stop immediately. Running sessions have 30 seconds to finish their replies. The host then kills any that remain and exits. With no sessions the configured `idle_exit` is measured in seconds. Plain `serve` retains stdin/stdout operation.
* Install the staged `.build/packed-place` as `packed-place` in the private directory for compiler requests. `offline-preflight TOOLCHAIN` accepts a packed request on stdin and checks the compiler exit, exact 36-byte Proved reply and expected toolchain. `packed-place VERB [FLAG]` passes binary requests and replies through to the pinned compiler. Supported verbs are `admit-serving`, `assemble-packed [--offline-pack7]`, `describe-packed [--preview]`, `describe-executable`, `assemble-dedicated`, `late-load` and `link-closure`. A wire reply can contain a refusal even on process success.

### Other interfaces

| Path | Live evidence | Remaining coverage |
| --- | --- | --- |
| [Serving worker](native/run.hirsel) | [Hirsel admission](host/leaf.hirsel) checks the Merkle root, member and signature before mapping. Sealed RX pages reject writes. The real installer runs on first offer. The ABI test checks Prepare status 23, eight overlapping checkouts, 41 → 42, old calls returning 41, final unmapping, descriptor closure and zero remaining module maps and fds. | One grantless worker thread per execution serializes leaf calls. The root factory mapping stays pinned until close. Fixed 8 MiB root ceiling, 4 MiB initial funding and 128 MiB retired pool budget. No preemption of a nonreturning native leaf. |
| [Ownership laws](host/tests/leaf.hirsel) | Bad Merkle data, wrong signature, wrong epoch, cross-owner invocation and release, and revoked leases are refused. A mismatched Held take preserves the original checkout across replacement. Stop revokes remaining checkouts. | These host laws exercise checkout identifiers. |
| [Launcher](host/native_worker.hirsel) | Sealed executable, registry settings rewrite, argv, cwd, exit 23, direct child TERM forwarding and exact shell exit 143. The module server also removed its socket and exited 143 on TERM. | Embedded mode uses fd 3 without stdio. Both paths use an empty child environment. Slabs, isolated services, Places, resolver and called slots need their service owners. |
| [Resident compiler](native/resident.hirsel) | Stale socket recovery, conflicting owner refusal, health, four simultaneous streams with second-request reuse, stop acknowledgement, idle exit and socket removal. | Foreground supervision only. Clients must select the directory and compiler. There is no cross-connection incremental cache. |
| [Compiler and admission](host/compiler.hirsel) | Real Proved and Unassembled responses, wrong toolchain rejection, admission with a host policy, qualified and unqualified late loads and an ordered link-closure digest. | No automatic grant-verdict loop, scratch CAS, link or exact build fallback in the live command. The private batch API still requires these callbacks. |
| `pack` | [Standalone library](host/archive.hirsel) and exclusive publication. The 183-byte v7 fixture matched the installed packer byte for byte and passed `prepare-closure`. Existing files survived a repeated publish. | No full source type check, application packing, published dependency closure, Store publication or general lock resolution. Limited manifest fields and empty toolchain authority. |
| `tape verify/inspect/prune` | Shares [the runtime's format 36 reader](../../runtime/hirsel-core-rt/tape_tools.hirsel) directly, with credential gating and exclusive private outputs. Inspection and pruning matched the installed CLI byte for byte on the fixture, and the installed verifier accepted the pruned result. | No sealed `.htseal` (`--key-file`), `tape export` or replay. |
| `settings describe`, `--show-settings`, `op inspect`, `toolchain show` | Live settings, plan file, current-directory package/workspace pin, absolute XDG and HOME fallback. | Only project pin evidence. No ancestor search, installed lease, override, install, upgrade or signed catalog. The language reserves `HIRSEL_*` environment names. |
| Dev controls and `status --context dev` | [Peer client](host/cli/control.hirsel) accepts an already connected, current-project Unix stream on fd 3 with `PACK_HOST_DEV_FD=3`. A socket fixture exercised status 0/1/75, link hold, stop acknowledgement and checkpoint refusal. | No automatic discovery, full dev loop, wait for complete shutdown, calls, replay or live deployment. Acknowledgement alone does not establish teardown. The launcher must bind the channel to the correct project. |

The program has native process authority. Use a private working directory. File publication accepts a leaf in that directory or a direct child and never replaces an existing output. The unstamped build reports `0.0.0-dev`. Unsupported commands fail explicitly.

## Host contract
Use one serialized `Supervisor` across destinations and one `Host` per locked pool with a fresh worker identity on each restart. Bind each child before starting it and unbind on refusal or retirement. `spawn_worker` uses the sealed handle, requires descriptor 3 and reserves one slot. `reap_worker` retains that slot until wait, group cleanup and destination release all succeed.

`receive_start` consumes a bounded packet from the checked order stream. The opener must verify the image, assume ownership of all activated rights and execution state on success, and clean up on refusal. The host rolls back the root on refusal. Run `overdue` independently of blocked reads. Deliver each action before reusing a child identity. Pass monotonic milliseconds for loans and staging, nanoseconds for Places input. Reap only after execution ends. See [workspace guarantees](../../docs/spec/packing.md#L1891).

`SlotOps.stage` authorizes and registers a candidate against the supplied checkout. `publish` must check the predecessor, digest, registration and live lease atomically with the swap. Failure leaves the candidate available for abandonment. A failed development publish also kills the execution. Call `reap_replaced` until no predecessor remains.

`dispatch` consumes one session body. Pass its `Service` results through `admission_request` and route remaining requests to their owners. Use the same time base for admission deadlines and observations. Deliver `Work` to the worker identified by its serial and attempt. Recheck approval against current policy on resume. Supply verified recipe facts, canonical grant units and sizing evidence to `summary`. Use `verified`, `worker_failed` and `assembled` for replies. Hold the publication lock through collection. Call `reset_admissions` and `reconnect` together on session loss.

For Hub sources the worker seals a package view before compilation. It verifies staged package contents, identities and versions and enforces Git source approvals. Only pass trusted compiler results from that view to `verified`. The library checks pin coverage and provenance, the receipt's submission, lock, toolchain and recipe digests, and the separate Green manifest digest. A declared supplied root alone cannot establish that its contents are present.

## Cutover and deletion blockers

1. **Worker execution.** Each execution has one worker thread. In-process preemption, installed-binding handoff and LaunchPlan delivery through the [order-stream owner](host/native_slot.hirsel) remain open.
2. **Command owners.** General Store databases, durable pending jobs, coordinated multi-mount commits, escrow, Front, fleet, operator and socket activation remain open. Resolve the matrix above and connect verified compiler results to worker receipts, link proof and publication before switching the installed entrypoint.
3. **Build consumers.** On this base, consumers outside the nine include cli, cli-bin, cli-operator, cli-package, distribution, bundled, code-admission, compiler, core-check, core-driver, core-net, driver-fixtures, meter, pkg, pkg-registry, prof, rt-reactor, sdk, store, test-runner and working-sets. Migrate remaining imports, manifests, build targets, lock entries and fixtures as one coordinated cut.
