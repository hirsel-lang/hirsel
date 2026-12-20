# Linux integration suite

Run from the repository root on unprivileged x86-64 Linux with GNU binutils,
GCC and static glibc for both Linux targets, LLD 21, jq and the OpenSSL
3.0.13 development files for the external peer. Use the pinned static
QEMU with openat2 and execveat support.

Build the [runtime test driver](../../README.md#runtime-test-driver) first.
Use the same checkout for the sources, build and Linux stages.
Set `build` to the directory containing `rt-build`, target archives and export lists
from `tools/self-hosting/bootstrap_zero_rust.sh`. Set `kits` to the parent
of `linux-x86_64` and `linux-arm64` in the layout of
`tools/self-hosting/build_3target_kits.sh`. Each stage supplies `hirsel`,
`toolchain/launcher-shell`, `lib/libhirsel_core_rt.a`, the target PQ archive,
`runtime/*/*/hirsel-exec-helper` and `libexec/hirsel/hirsel-precompile`.
The x86-64 stage also needs the locked `toolchain/compiler` workspace
and the Tasks shell bound at staging time (see below).

```bash
out=$(mktemp -d)
tools/host/run-consumer-bounded/run-consumer-bounded \
  --stats -- env LC_ALL=C "$runner/host" "$runner/driver" fullstack \
    "$kits" "$out/run" "$build" "$qemu"
```

The runner compares both pairs of staged archives with the build outputs.
It builds the test programs in the new output directory. Each stage has its
own log and an entry in `results`. Any failure makes the suite exit nonzero.
A failed source check stops the run before any fixture executes. For diagnosis,
`stage "$kits" "$out/run" "$build" "$qemu" NAME` runs one stage against
existing inputs and outputs. The stage names are `sources`, `supervision`,
`consumer`, `admission`, `direct`, `cross`, `recovery`, `audit` and `installed`.
Only `fullstack` runs the entire gate. The installed receiver
must execute all five laws. A driver that refuses this invocation leaves
the gate red even if standalone guest execution succeeds.

* A native controller sends a real helper frame and directory descriptor.
  On ARM the controller starts the ARM helper under QEMU. The helper pins
  the static emulator and launches the designated ARM child in a private
  directory. The ARM image itself is outside the helper's executable pin.
* The precompiler protocol returns a verdict. Only a single zero byte
  permits the original request body to reach the admission package's Wasm
  interpreter. The target plan selects validation. The host selects the
  interpreter architecture.
* The x86 Direct fixture builds the checkout's TLS record and handshake routines.
  The forked peers share a fresh test wrapping key and transfer the
  certificate pin over a private pipe. TCP carries hybrid TLS and HTTP.
  UDP carries a protected RFC 9001 client Initial. The cross-ISA pair
  separately exercises HTTP, version negotiation and hybrid key shares.
  The external OpenSSL peer uses Hirsel's hybrid provider.
* KILL follows a positive file-sync signal while the worker is blocked.
  Recovery validates the two Format 25 frames, exercises the model on
  either side of the file barrier, then replays the Format 36 directory
  read on the other architecture with the live file removed. The first
  32 output bytes contain both lengths and frame checksums. The last 32
  are the runtime trace digest. This tests WAL durability and replay,
  without opening a complete Store or recording a private operation.
* The audit compares the 599 unique runtime exports and 10 disjoint PQ
  exports across architectures. It checks all 35 addresses in each
  `HIRSEL_LSH_ABI02` table against the order in `prepared_link.hirsel`,
  both in the shells and in the bound CLIs. The stripped x86-64 CLI
  uses its shell's symbols. The audit checks ELF dependencies, symbols
  when present and embedded strings for Rust, SQLite, libcurl and OpenSSL.
  Only the external peer may link libssl and libcrypto.

## Native law runner

Stage the x86-64 CLI in a private directory with its adjacent `toolchain/tasks-shell`.
For the receiver, build that shell from the prepared Sim178 inputs using
`"$runner/host" "$runner/driver" link-tasks "$sim" target/cooperative`.
Append `aarch64` for an ARM64 shell.
It exposes the existing scheduler yield function and pins the resulting
179-entry ABI. Use a native reader built from this revision to stage with
`--tasks-shell target/cooperative/tasks-shell`. An older reader can bootstrap
the new reader with its own supported shell. The receiver uses Linux x86-64
Exec policy and process adapters.

Run the focused package, workspace, cache, failure, grant and registration
checks with the staged CLI and its adjacent `record.json`. The standalone
audit takes a fresh output directory for the ELF and launcher reports.

```sh
"$runner/host" "$runner/driver" test-cli "$kits/linux-x86_64/hirsel"
"$runner/host" "$runner/driver" audit-cli "$kits/linux-x86_64/hirsel" "$out/cli-audit"
```

Use `hirsel test --all --workspace` for the workspace, or select a directory
with `--member DIR`. Repeat `--exact DEFINITION` to select specific laws.
Live capabilities must be declared in the manifest and approved with
`--grant KIND`. A local Dir uses `--grant Fs`. A pinned read-only fixture
uses `--fixture NAME=DIR`. Only the selected signatures need approval.
`--grant Exec` approves the manifest policy and profile list, while
`--grant "Exec=FILE NAME[,NAME]"` also requires the exact declaration.
The working directory is the policy root. The CLI verifies the policy
and image again in the test process. `--test-cache DIR` enables the
pass cache for pure laws. `--no-cache` bypasses reads and writes.
