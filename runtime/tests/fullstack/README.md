# Linux integration suite

Run from the repository root on an unprivileged x86-64 Linux host with local Git objects for the
revisions in `prepare.sh`, the corresponding staged inputs, GNU binutils,
GCC and static glibc for both Linux targets, xxd and OpenSSL 3.0.13.
The staged static QEMU must support openat2 and execveat. Set `base` to the
directory containing the pinned components listed in `prepare.sh` and
`cli` to the staged Linux x86-64 executable.

```bash
out=$(mktemp -d "$base/stack.XXXXXX")
tools/host/run-consumer-bounded/run-consumer-bounded \
  --stats -- runtime/tests/fullstack/run.sh "$base" "$out/run" "$cli"
```

The runner extracts the exact source subsets and checks the prepared inputs.
It builds the test programs in the new output directory. Each stage has its
own log. Any failure makes the suite exit nonzero. The installed receiver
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
* The x86 Direct fixture uses the pinned TLS record and handshake routines.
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
* The audit checks the Linux products and archives with full symbols.
  The candidate CLI supplies the build and test commands. It uses Hirsel TLS.
  The stripped compiler launcher and emulator are host tools with limited
  inspection. The independent interop oracle is the only test peer that
  links libssl and libcrypto.

## Native law runner

Stage the CLI in a private directory with its adjacent `toolchain/tasks-shell`.
For the receiver, build that shell from the prepared Sim178 inputs using
`runtime/tests/fullstack/link-tasks.sh "$base/direct-177-1d6d/run2/main" target/cooperative`.
It exposes the existing scheduler yield function and pins the resulting
179-entry ABI. Use a native reader built from this revision to stage with
`--tasks-shell target/cooperative/tasks-shell`. An older reader can bootstrap
the new reader with its own supported shell. The receiver uses Linux x86-64
Exec policy and process adapters.

Run `runtime/tests/fullstack/test-cli.sh "$cli"` for the
focused package, workspace, cache, failure, grant and registration checks.
It requires jq, xxd, GNU coreutils and the staged record.json. Both test
scripts use private temporary directories.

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
