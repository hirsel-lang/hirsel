# Native runtime assembly

The [build driver](tests/driver/build.hirsel) compiles the [kernel](hirsel-rt-kernel) and its
runtime services in one invocation of [rt-build](../compiler/hirsel-runtime-build/README.md).
Desktop archives also contain [native host members](hirsel-native-host).
The [pack host](../tools/pack-host) loader builds their `shared_*.hirsel` files too.
Linux uses libc, pthread and libm. Darwin uses libSystem. Both arm64 targets
require LSE. The Linux ring and profiler assume 4 KiB pages.

| Archive | Unique global definitions |
|---|---:|
| `libhirsel_rt_linux_x86_64.a` | 615 |
| `libhirsel_rt_linux_arm64.a` | 615 |
| `libhirsel_rt_darwin_arm64.a` | 614 |

The build checks the kernel against the source declarations, C header and
[kernel inventory](hirsel-rt-kernel/symbols.tsv). It checks the archive
index, rejects duplicate definitions, compares Linux exports and inspects
the target format and unwind sections.

## Desktop native host

* `runtime.o` owns the kernel and receives Loader parameters (kind 16)
  through the launcher's table of name views, count and opener. Only live
  runs accept Loader. Apple embed profiles keep their separate build.
* `slab.o` supplies `hirsel_core_slab_main(argc, argv, symbols, count)`.
  It loads the script at `argv[1]`, keeps its file identity through the call,
  invokes its entry with the host argument removed and returns 103 for a
  refused launch. The host supplies live name, length and address rows.
* `hirsel_pack_open_pool.o` references the FORM entry and the two private
  pool functions in `pools.o`. An ordinary program has no reference to the
  opener. Each distinct byte name selects a process-lifetime pool registered
  with this image's kernel. Only available Pure, Metered and Task rows from
  the [compiler table](../compiler/hirsel-packed-place/rows.hirsel) resolve.
* `entry.c.pic.o` contains the Hirsel data-decode and settings entries.
  Packaging must bind its `HDWseal1` slot and supply the matching
  `libhirsel_data_decode_component.a` when linking FORM or Loader.

Only a trusted issuer may call `hirsel_core_pool_admit`. It supplies a
pool handle, packed HIRMOD bytes and length, the trusted 32-byte module
digest and writable space for the 32-byte key. Success returns zero.
The host checks target, ABI, zero policy, authenticated blocks, imported
rows and relocations before publishing the entry. A pool limits installed
images to 64 MiB and retired images to 256 MiB. Eviction removes key lookup
while outstanding handles, dispatches and PC pins keep their image live.

Run the [native test driver](hirsel-native-tests/README.md) with all three
archives in the tools directory. The `native-archive` mode builds the
packed module frames, runs the Linux native and QEMU probes and checks
Darwin member selection, visibility and cross-linking.

```sh
"$d/launch" "$d/driver" "$d" native-archive "$H" "$LIBSYSTEM_TBD"
```

Each kit also includes `libhirsel_pq_<target>.a`. Link it for the ten
[SHA-3, SHAKE, ML-KEM-768 and hybrid functions](hirsel-rt-tls/native/pq.h).
These symbols are disjoint from the runtime ABI. The companion archive has
no imports and requires no external cryptographic library.

The main runtime exports [ML-DSA-65 key generation, signing and verification](include/hirsel_rt.h).
These implement the pure FIPS 204 interface with a context of 0–255 bytes.
Pass disjoint buffers for the 32-byte seed, 1952-byte public key, 4032-byte
expanded secret key and 3309-byte signature. Signing takes a separate
32-byte random draw, or all zeros for deterministic signing. Use expanded
keys from trusted key generation. Signing checks the short coefficient
encoding but does not authenticate an imported secret key. The caller
supplies randomness and erases its secret inputs and outputs.

The [ACVP consumer](tests/driver/acvp.hirsel) reads the external pure
groups from the checked-in NIST fixtures. It links a bare Hirsel test
directly to each Linux runtime and runs ARM64 under static QEMU. It also
signs the 47-byte pack message and checks refusals. The Depot record
verifier continues to require Ed25519. The tests establish functional
conformance on those vectors. Side-channel review and certification are separate.

See [private fault shells](private-faults/README.md) for the Store crash and disk fault fixtures.

## Runtime build and test driver

Build the [test driver](tests/driver) once from the repository root on x86-64
Linux. The bootstrap builds a native [rt-build](../compiler/hirsel-runtime-build/README.md).
The [process host](tests/native/host.hirsel) starts tools with argument
vectors and connects the two cross-architecture peers with a pipe. It can
also pass descriptors 7 through 10 to the containment and supervision tests.
It runs with the caller's privileges and environment. Use only a trusted
driver, checkout and toolchain.

```sh
export LC_ALL=C HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
runner=target/runtime-tools
make -sf runtime/tests/Makefile HIRSEL="$HIRSEL"
rt_build=$runner/rt-build
"$HIRSEL" test runtime/tests/driver --all --rerun -j 2 --test-timeout 300
```

Use `"$runner/host" "$runner/driver" COMMAND` in the same shell for the
commands below. The [Linux integration suite](tests/fullstack/README.md)
covers the staged CLI, archives, supervised workers and recovery.

The [bootstrap](tests/Makefile) compiles the host and driver before a seed
has an Exec shell. Pass `RT_BUILD=/absolute/path/to/rt-build` to reuse an
existing compiler. Set `OUT` to a checkout-relative directory for private builds.
The native driver takes the runtime source directory and the compiler path.

```sh
"$runner/host" "$runner/driver" build runtime "$rt_build" "$out"
"$runner/host" "$runner/driver" build runtime "$rt_build" "$out/slot" --slot runtime linux-x86_64
"$runner/host" "$runner/driver" build runtime --private-faults "$rt_build" "$out" linux-x86_64
```

By default the desktop build produces all three archives. To build a subset,
append one or more of `linux-x86_64`, `linux-arm64` and `darwin-arm64`.
The input list contains one path per line relative to the runtime directory.
Select ordinary, sdk, recording, embed or embed-gate. An empty SDK selects
only Linux x86-64 for helper builds and the target inventory, and `linux-arm64`
selects both Linux targets.

```sh
"$runner/host" "$runner/driver" inputs runtime linux-x86_64 ordinary
"$runner/host" "$runner/driver" inventory targets "$sdk"
"$runner/host" "$runner/driver" inventory programs
"$runner/host" "$runner/driver" inventory helpers
```

## Apple embed archives

On a Linux host, use separate output directories for shipping and
gate builds. Each command builds all three slices by default. To select a
subset, append one or more triples after the profile.

```sh
"$runner/host" "$runner/driver" build runtime "$rt_build" "$out/embed" embed
"$runner/host" "$runner/driver" build runtime "$rt_build" "$out/embed-gate" embed-gate
"$runner/host" "$runner/driver" ios-embed "$rt_build" "$out/embed" "$out/embed-gate"
```

Each profile produces `<triple>/libhirsel_core_rt.a` for
`aarch64-apple-darwin`, `aarch64-apple-ios` and `aarch64-apple-ios-sim`.
The compiler emits a separate arm64 archive for each platform. The build
checks each platform and its 26.0 deployment floor. Both profiles use the iOS host subset.
Only `embed-gate` exports the four Pipe controls. The test links both
macOS archives against the project's libSystem stub with `rt-build`. It checks
the imports of the four iOS archives against their stub, because `rt-build`
links only macOS images.

For installable slices supply a closed decoder archive at
`$components/<triple>/libhirsel_data_decode_component.a` for each target.
The [installer](tests/driver/embed.hirsel) seals the
[data-decode entry](hirsel-native-host/decode.hirsel) into each slice as
`entry.c.pic.o` and places the component archive beside it. Both profiles
accept `--install`.

```sh
"$runner/host" "$runner/driver" build runtime "$rt_build" "$out/installed" embed --install "$components"
```

Cross-linking does not exercise the Swift fixtures or provide their launch grants.

## Desktop kits

Use a fresh stage directory containing a prepared Linux x86-64 `hirsel`
and its sibling `toolchain/`. For all three targets, supply `darwin-arm64/`
under that directory with its prepared `hirsel.o` and matching `toolchain/`.
The builder stages the Linux ARM64 CLI itself. The stage owns these compiler inputs. The runtime build
uses this checkout's emitter, runtime sources and SDK source lists.
Set `DOWNLOADS` to a directory holding the pinned Zig libSystem.tbd under
its SHA-256 name, such as `~/.cache/hirsel/native-kit/downloads`, or to
`linux-arm64` to build both Linux kits without Darwin.
The Darwin kit carries the Darwin Sim archive and shell, which the compiler links
itself, so native builds, tests and Tasks programs link on a Mac.

```sh
set -eu
root=$(mktemp -d)
bash tools/self-hosting/bootstrap_zero_rust.sh "$stage" "$root/inputs" "$DOWNLOADS"
bash tools/self-hosting/build_3target_kits.sh "$stage" "$root" "$root/inputs"
```

The [kit builder](../tools/self-hosting/build_3target_kits.sh) links the
ARM64 CLIs and installs each target's archive as `lib/libhirsel_core_rt.a`.
It links the [Exec helper](hirsel-exec-helper) from that archive and
verifies the helper's content-addressed path and the manifest digests.

To run the Linux consumers, set `HIRSEL` to the development CLI.
The own-address test needs iproute2 and permission to create private user
and network namespaces. Its dummy link disappears when the process exits.

```sh
set -eu
out=$(mktemp -d)
rt=$(realpath "$stage/rt-build")
kits=$(realpath "$root/kits")
for arch in x86_64 arm64; do
    lib="$kits/linux-$arch/lib"
    ln -s "$lib/libhirsel_core_rt.a" "$out/libhirsel_rt_linux_$arch.a"
    ln -s "$lib/libhirsel_pq_linux_$arch.a" "$out/"
done
"$runner/host" "$runner/driver" parity "$out"
"$runner/host" "$runner/driver" arm64-qemu "$rt" "$out"
"$runner/host" "$runner/driver" own-address "$HIRSEL"
"$runner/host" "$runner/driver" pq "$out/libhirsel_pq_linux_x86_64.a" "$HIRSEL"
"$runner/host" "$runner/driver" mldsa "$rt" "$out"
```

## Build and run

From the repository root on Linux x86-64, build the runtime and profiler.
Use the [test driver](#runtime-build-and-test-driver) with a delegated systemd user session.

```sh
set -eu
H=$HOME/.cache/hirsel/self-host/hirsel
export HIRSEL_CACHE_DIR=$HOME/.cache/hirsel
out=$(mktemp -d)
"$runner/host" "$runner/driver" build runtime "$rt_build" "$out"
cp -R core/hosts/prof_image "$out/prof_image"
(cd "$out/prof_image" && "$H" build . -o prof-image)
"$runner/host" "$runner/driver" unified "$rt_build" "$out" "$out/prof_image/prof-image"
```

The [static consumer](tests/unified.c) and [parity suite](tests/driver/linux.hirsel)
link the runtime, pthreads and libc. Both stage the checked workspace
and build the reader. Set `HIRSEL_LIBRARIES` to a prepared core directory and `HIRSEL` to
select another compatible installed CLI. The live test
requires IPv4 loopback, both reactor backends, clone, pidfds, memfd exec,
a user systemd manager delegating memory and pids, and self-sampling perf
permission. There is no backend fallback. The main process exercises Exec
clone/wait and supervises the separate [contained guest](hirsel-rt-contained/tests/guest.hirsel).
It refuses a mismatched cgroup, receives 42, then checks ENOMEM at the
16 MiB address-space limit and ECHILD after reap. It checks the reactor with a fragmented wire fixture
and samples its own CRC computation. The handshake callback unwinds through
`tls_advance` and `tls_pump` in process. The script checks two CFI caller
steps on the saved perf stack using prof-image, from `crc_reflected` through
`hirsel_core_crc32` to `sample_crc`. The parity suite runs Linux arm64 under QEMU. Darwin arm64 is cross-inspected.

[hirsel_rt.h](include/hirsel_rt.h) declares the consumer surface, including
the TLS pump callback ABI.
The [TLS test](tests/driver/tls.hirsel) runs both Hirsel peers.
The [pump](hirsel-rt-tls/reactor.hirsel) owns one outstanding token per
stream. It drains pending output, submits sends and receives, retains input
suffixes and rejects EOF without a TLS close. Keep the stream, socket, spans
and operation pinned through completion. Route each event to its token's
owner. A write accepts the provider's reported prefix. The provider has no
socket access.

## Format 36 verification

[pool.c](tests/pool.c) launches ordinary kernel units on four work-stealing
threads. It records randomized arrival order, clock and random calls,
Posted cell commits, completion and join edges, then replays in reverse
arrival order. Twelve more units exercise queues deeper than the pool.
Each Linux architecture replays the other's tape against a trusted SHA-256
pin. The checked reader rebuilds the ARM tape on x86-64 and compares the
entire file, the graph digest and the final cell.

[The native consumer](tests/replay.c) records a root with Clock, Random,
a read-only Dir, IPv4 Net Listen and Tasks. It removes the input file
before replay. It checks the original clock value, 32 random bytes, file
contents, assigned port, helper output and 32-byte trace. Each helper
spawns and joins a kernel worker unit with a 25-step subgrant. The successful worker uses a provided clock cell
and a kernel channel. The failing worker raises Division at site 91 and
Capacity at site 92. These diagnostics
appear once per run. Both helpers receive 8 KiB and 50 steps each, refund
47 steps each and return the full byte reservation.

The checked [reader](hirsel-core-rt/tests/reader/main.hirsel) re-encodes
the grant-free tape and verifies the multi-unit tape against an independent
manifest and grant policy. It drives the simulator, replays its token and
checks the native digest. The test also rejects changed arguments, build
metadata, grants, tasks, paths, spawn arguments and resealed invalid
answers. See [the supported profile](hirsel-core-rt/README.md) for the
remaining gaps in full Format 36 compatibility.

[workers.c](tests/workers.c) launches four concurrent kernel contexts with
an 8 KiB grant each. It records clock and random requests, timers, a shared
cell, a channel ring, a handover and a contended compare-and-swap loop.
Replay reverses the arrival delays and compares every observed sequence,
provider result, final word and trace digest. The test changes a send and
a receive predecessor. It checks refusal both with a repaired block checksum
and with the entire following chain recomputed. The checked reader also
reconstructs the final cell and digest from the HTB file.

[grants.c](tests/grants.c) exercises the live launch ABI. To run the static
checks and tape reader without the cgroup, TLS and profiler suite, use
the following command. Use `static` in place of `parity` for static checks alone.
The optional second argument is the native fixture described below.

```sh
"$runner/host" "$runner/driver" parity "$out"
```

## Checked laws

Run `"$runner/host" "$runner/driver" workspace` from the repository root.
It copies the [runtime workspace](hirsel.hdata) and its locks into a fresh
temporary directory, runs all members with `--locked --all --laws --rerun`
and uses a private test cache. The default libraries come from the checkout's
`core` directory. Set `HIRSEL_LIBRARIES` to select another compatible tree.
The [driver workspace](tests/hirsel.hdata) has its own lock. Its four tests
exercise framing, prepared records, guest input and profiler symbol lookup.

The 190 laws cover core (60), kernel (15), contained (44), host (24),
reactor (12), simulation (26) and TLS (9). The compiler's separate `hirsel-runtime-build` package has 25 laws.
Exec, profiler and Darwin host are bare sources.
The profiler's `tests/laws.hirsel` is a static test entry exercised by
the [native test driver](hirsel-native-tests/README.md) in `profile` mode,
outside the checked law count.

## Native linker cutover

The archive exports `hirsel_core_os_run`, `hirsel_core_host_io`,
`hirsel_core_secret_wrap` and the aggregate-return capability entry
`hirsel_core_host_listen(ctx, handle, family, hi, lo, port, backlog, site)`.
The host primitives use `hirsel_core_host_sys_listen`,
`hirsel_core_host_sys_connect` and `hirsel_core_host_clock_gettime`.
The [header](include/hirsel_rt.h) supplies the result and callback layouts.

Pass the Linux x86-64 native fixture as the optional fourth argument of
[unified](tests/driver/unified.hirsel). The 16-import object expects a Secret
named `kek` from `file:demo.key` with the `wrap` policy. The driver runs it
with a private synthetic source and requires exit 0. It also checks exit
103 when the source is missing. This fixture ignores several operation
results. The grant test separately checks exact Env values and denials,
sealed key custody, last-holder erasure, a known HMAC-SHA256 vector, scoped
directory operations, installed publication identity and recipe digests.
The [wrap vectors](tests/wrap_vectors.c) exercise the archive's own
HKDF-SHA512 and ChaCha20-Poly1305 implementation.

```sh
cc -static -pthread -Wl,-z,noexecstack program.o \
    "$out/libhirsel_rt_linux_x86_64.a" -o program
```

Use `linux_arm64` for `aarch64-unknown-linux-gnu` and `darwin_arm64` for
`aarch64-apple-darwin`. The installed archive path
`runtime/<triple>/<digest>/libhirsel_core_rt.a` binds the target and
digest. The [startup checks](../compiler/hirsel-cli-args/startup_version_core.hirsel)
validate the path with `runtime_identity` and inspect the archive index
with `runtime_flavour`. Only recording builds export
`hirsel_core_os_run_recording`.

The desktop build leaves the data-decode component unbound for packaging.
For a packaged archive, `runtime_component` reads the companion archive
digest from the unique `HDWseal1` record in `entry.c.pic.o`. The
[startup laws](../compiler/hirsel-cli-args/startup_version_laws.hirsel)
cover malformed and duplicate seals.
