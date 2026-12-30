# Native runtime tests

Run from the repository root on Linux x86-64. Use a writable directory
relative to the checkout for the tools, archives and per-run files.
The checked [driver](main.hirsel) sends argument vectors and file actions
to a bare Hirsel [launcher](launcher.hirsel). The launcher uses
`fork`, `execvp` and inherited descriptors. Only pass it a trusted driver.
Test diagnostics go to stderr. A failure leaves the work directory for inspection.

## Build

If you already have `rt-build` and the Linux x86-64 archive, put them in
`target/runtime-laws` and skip the compiler and archive builds.

```sh
set -eu
export LC_ALL=C
H=$HOME/.cache/hirsel/self-host/hirsel
CLI=$HOME/.hirsel/bin/hirsel
d=target/runtime-laws
mkdir -p "$d"
out=$PWD/$d
(cd compiler && "$H" build hirsel-runtime-build -o rt-build && mv rt-build "$out/")
make -sf runtime/tests/Makefile HIRSEL="$H" RT_BUILD="$out/rt-build"
target/runtime-tools/host target/runtime-tools/driver build runtime "$out/rt-build" "$out" linux-x86_64
target/runtime-tools/host target/runtime-tools/driver build runtime "$out/rt-build" "$out/ordinary" --slot observed-recording-runtime linux-x86_64
```

The first archive holds every runtime unit, including the embedding, which takes blocks from
the host's `calloc` and `free`. The one in `$d/ordinary` leaves the embedding out and maps
its blocks. Only `archives` needs it.

Build both parts of the test runner with the self-hosted toolchain.

```sh
cat runtime/hirsel-native-tests/launcher.hirsel runtime/tests/native/posix.hirsel runtime/tests/native/linux.hirsel > "$d/launcher.hirsel"
"$d/rt-build" --runtime-build --emit=obj < "$d/launcher.hirsel" > "$d/launcher.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$d/launcher.o" -o "$d/launch"
"$H" build runtime/hirsel-native-tests --frozen -o "$d/driver"
```

For `native-archive`, omit the final `linux-x86_64` argument from the archive
build to produce all three desktop archives. The driver accepts the macOS
arm64 libSystem stub after the CLI path.

Only `programs` needs `kernel-direct`. Only `profile` needs `prof-image`.

```sh
(cd compiler && "$H" build hirsel-compiler -o kernel-direct && mv kernel-direct "$out/")
cp -R core/hosts/prof_image "$d/prof_image"
(cd "$d/prof_image" && "$H" lock . --offline && "$H" build . --frozen -o prof-image && mv prof-image "$out/")
```

## Run

Choose a mode from the table. Use the installed development CLI for
`programs`, `recipes` and `assembled`.

```sh
"$d/launch" "$d/driver" "$d" archives x86_64
"$d/launch" "$d/driver" "$d" archives aarch64
"$d/launch" "$d/driver" "$d" programs "$CLI"
```

| Mode | Checks and requirements |
| --- | --- |
| [symbols](inventory.hirsel) | Check the [kernel ABI](../hirsel-rt-kernel/symbols.tsv) against live declarations and Linux x86-64 exports. Read the [import registry](../../compiler/hirsel-packed-place/rows.hirsel) and check compiler task adapters against the [Direct slots](../hirsel-direct-shells/shell-abi.txt). Write `$d/symbols.tsv` and reject duplicates and missing required symbols. |
| [direct-symbols](direct_symbols.hirsel) | Audit the [measured Linux Direct image](#measured-linux-direct-image) with GNU readelf. |
| [archives](inventory.hirsel) | Pass `x86_64` or `aarch64`, with that Linux archive in `$d` and `$d/ordinary`. Run the allocation laws on the second, and for `x86_64` on both. Link static hooks, check slots, observers and worker timing, check symbols as `symbols` does and compare the entire [inventory](../hirsel-rt-kernel/symbols.tsv). On another host, `aarch64` runs under `qemu-aarch64-static` or the emulator passed after it. QEMU does not enforce `RLIMIT_AS`, so the refused first mapping is then reported as `NOT CHECKED`. On a native host it must run. |
| [programs](programs.hirsel) | Link bare and native object probes, then build and run each program in development and release builds. Check exit status, diagnostics and output. [wasm](../hirsel-rt-kernel/tests/programs/wasm.hirsel) takes guest memory faults while Hirsel code overflows its stack, then runs under an address-space limit below one instance's reservation. [chain](../hirsel-rt-kernel/tests/programs/chain.hirsel) releases a long chain of resources without `Tasks`, and each failed finalizer must leave its cause. [ended](../hirsel-rt-kernel/tests/programs/ended.hirsel) lets a chain's failures end the program, after the whole chain is released. [points](../hirsel-rt-kernel/tests/programs/points.hirsel) writes memory points without `Tasks`, whose free blocks must match the blocks it freed. [native_points](../hirsel-direct-shells/tests/native_points.c) calls the same routine from a second thread, which must write nothing. |
| [direct-crypto](direct.hirsel) | Check P-256, Ed25519 and ML-DSA-65 signing, key agreement and HMAC against published vectors. Pass `x86_64`. |
| [direct-sanitizers](direct.hirsel) | Pass `x86_64` with the Linux Direct objects and archives in `$d`. Run C probes under AddressSanitizer with UBSan, then concurrency probes under ThreadSanitizer. Append `address` or `thread` to run just that group. |
| [direct-interleavings](direct.hirsel) | Pass the CLI path with the Linux x86-64 runtime archive in `$d`. Force a signal during reactor timer handling and a pin during code pool retirement. |
| [rsa-fuzz, rsa-fault](direct_rsa.hirsel) | [Compare the RSA signer with OpenSSL 3.5.5](../hirsel-direct-shells/README.md#rsa-signer-checks) and inject faults into it. |
| [failed-bounds](failed_bounds.hirsel) | Make each operation that can fail do so in the block of each nesting of `bound steps`, `bound bytes`, `runtime.measured_steps` and `isolate`, with owners and without, twice in a row, in development and release builds. Each must report its own cause and line, release its owners once and leave the enclosing bounds their steps and bytes. Every failing pair is listed. `programs` runs it too. Pass the CLI. |
| [recipes](recipes.hirsel) | Emit into isolated and shared code stores and check body sharing, edits, reverts, target and grant changes. [Generate programs](generated.hirsel) from fixed seeds and compare their output and exit status, as recipes and natively, with a model that doesn't use the compiler. A rebuild without changes, and an edit that is undone, must give the first recipe and store again. Each run prints the value kinds, routes and lengths it covered and the shapes it leaves out. Then build [programs](programs.hirsel) through `--emit recipe` and `build --recipe` and check their exit status. A program that fails doesn't stop the others: every failure is listed at the end. [moves](../hirsel-rt-kernel/tests/programs/moves.hirsel) reuses freed buffers, so a value freed twice fails it. [cleanup](../hirsel-rt-kernel/tests/programs/cleanup.hirsel) checks that a failed finalizer leaves no owner behind. [owners](../hirsel-rt-kernel/tests/programs/owners.hirsel) counts each value sent, handed to a task, updated, viewed, inserted, matched, read, mapped or built into another: it must be released once, also when a later part fails. It also checks that `prof.memory_point` and `prof.memory_cache` evaluate their arguments once, in order, and keep nothing. [causes](../hirsel-rt-kernel/tests/programs/causes.hirsel) fails in each way, inside `isolate` and inside a task, and must be told the right reason. [lanes](../hirsel-rt-kernel/tests/programs/lanes.hirsel) writes lanes of every width at several indexes and reads each element back, and compares each vector operation with its scalar definition over edge lanes, from source and from a recipe. [base64](../hirsel-rt-kernel/tests/programs/base64.hirsel) checks both encoders against RFC 4648. [task_set](../hirsel-rt-kernel/tests/programs/task_set.hirsel) moves tasks through bounded sets and timed joins. [http](../hirsel-rt-kernel/tests/programs/http.hirsel) serves HTTP. Its recipe is written but not built, because no recipe that serves HTTP assembles yet. |
| [assembled](assembled.hirsel) | Build programs to recipes, assemble them with the installed command and run them, also in an empty `bwrap` sandbox and after the source and code store are gone. Check their output, exit status and files. Assemble an edited program and its revert from one code store. With a complete store, try another grant, limit, target, profile or runtime, a changed shell in a copied installation and a changed `Exec` policy: each must be refused by name, and must write no executable. A program with an HTTP client's grants must start. So must one with the `Handover` grant, and without a launcher it claims no sockets. Needs `/usr/bin/dash`. |
| [host](../hirsel-rt-host/ABI.md) | Linux file, network, process and cgroup operations. Only ENOSYS and EPERM skip the io_uring probe. Then the [job launcher](../hirsel-job-launcher/README.md#isolated-qualification) and [job broker](../hirsel-job-broker/README.md#build) laws. The broker's run in another PID namespace is skipped, with a note, where the host refuses one. |
| [reactor](../hirsel-rt-reactor/README.md) | Static epoll and io_uring consumers. Both backends must work. |
| [contained](../hirsel-rt-contained/README.md) | Build and run the checked guest client and static supervisor with a delegated user systemd unit. |
| [profile](../hirsel-prof-native/README.md) | Darwin snapshot, CFI, ring laws and live child sampling with perf. |
| [packed-generated](drawn.hirsel) | Draw programs from fixed seeds and build each one natively and as a packed recipe. Both must print what a model that doesn't use the packed compiler expects, stop at any step limit and free everything. The programs copy wide records, repeat functions that differ in one place, use floats at their limits, edit string literals, carry vectors round loops and grow lists in them. Pass the CLI, then seeds, or none for seeds 1 and 2. The first program that fails is cut down and printed. `assembled` runs it too. |
| [packed-nightly](packed_execution.hirsel) | Do the same with fresh programs. Pass the CLI, the first seed, the seconds to run and the least programs to compare. It takes one seed after another, 48 programs each, until both are reached, and prints how many programs it compared. Run a seed that failed again with `packed-generated`. The nightly workflow takes its seeds from the run number. |
| [packed-recipes](packed_execution.hirsel) | Build the tests of `core/core` and `core/std` as packed recipes and run each one in its own process, at most 8 at once. Pass the CLI, then prefixes of test paths such as `local/coretests@1/list_laws`, or none for every test. A prefix such as `platform@1/`, `hirsel.ai/fleet@1/`, `store@1/` or `runner@1/` runs the tests of that program under `core/programs` instead. Needs `rt-build` and `sim.shell` in `$d`. Prints every unexpected result and a count of each reason, and writes every result to `$d/packed-recipes.txt`. A test may end otherwise only as `intended_refusal` states. A test whose grants the packed runner cannot give is `omitted` with their names, which fails the run. A test that fails while others run is named and run again by itself. `assembled` runs every test too. |
| [packed-mac](packed_mac.hirsel) | Run packed programs on a real arm64 Mac and compare them with native ones: the `packed-differential` corpus, mutual TLS and two seeds of `packed-generated`, side by side. Use it after a lowering change, because the other packed modes run on the machine that starts them. Builds the checkout's macOS shells, driver and image builder here, sends them over and removes them afterwards. Takes about two minutes. Pass `libSystem.tbd`, the absolute `rt-build` path, the CLI, a command that runs its argument on the Mac, such as an `ssh` wrapper, and optionally seeds. A program that macOS cannot run is printed with the reason. |
| [frames](archive.hirsel) | Build and run the packed module fixture and write its binary output to `$d/frames`. |
| [bounds](archive.hirsel) | Check guarded module reads, profiler history, capture lengths, refusal writes, recipe hashes, HPROF depths and decimal output with the Linux x86-64 archive. Pass the CLI path. |
| [native-archive](../README.md) | Run both Linux slab and pool clients, then cross-link the Darwin clients. Pass `"$LIBSYSTEM_TBD"`. |
| [crash-build](crash.hirsel) | Build the foreign package and provider, keeping the staged directory printed on stderr. |
| [crash](../hirsel-crash-model/README.md) | Check snapshot recovery through the C ABI and run all 14 laws with a CLI supporting Foreign test grants. |
| [faults](../private-faults/README.md) | Use the Linux x86-64 private archives under `$d/private-faults` to check W2 and disk receipts, holds, cuts and launch refusals. |
| [fault-pipes](../private-faults/README.md) | Pass the absolute build store path and optionally QEMU AArch64 after the CLI. Exercises Exec launches of native W2 and native or ARM64 disk fixtures. |
| [exec-inspect](exec.hirsel) | Pass a desktop target, helper image and the absolute `rt-build` path to check its executable format, imports, symbols and linkage. |
| [exec](../hirsel-exec-helper/README.md) | Run the Linux helper protocol and injected wait failure. Optionally pass a helper image and an emulator path. |
| [exec-loader](exec.hirsel) | Build and run the Linux exec-loader binding guard-page and failed-setup probe. |
| [confine](confined.hirsel) | Build the [isolating launcher](../hirsel-confine/README.md), or take the image passed after the CLI. Try each forbidden action alone and through `run`, then drive the helper through `std.exec`. Drop, cancel and kill the caller, also during setup. Needs Linux 6.2, GCC, a static C library and a user other than root. |
| [confine-verify](confined.hirsel) | Run the same checks for `verify` inside `/usr/bin/bwrap`. |
| [confine-folders](confined.hirsel) | Check `run --system` as root in a disposable Docker container whose system folders the check changes. Uses the local image `debian:13-slim`, or the one passed after the launcher image, and never pulls. Exits 69 and prints `refused` without Docker or the image. Needs what `confine` needs. |
| [service](service.hirsel) | Build a [service](service/main.hirsel) that runs its jobs through `Exec`, then stop it while idle, within its drain deadline, past the deadline and with a second signal. Check its exit status, log, saved work and that no helper is left. Needs `/usr/bin/dash` and a user other than root. |
| [service-container](service.hirsel) | Run the same cases with the service as PID 1 in an unprivileged Docker container, and check that it reaps orphans. Uses the local image `debian:13-slim`, or the one passed after the CLI, and never pulls. Exits 69 and prints `refused` without Docker or the image. |

## Measured Linux Direct image

Pass the executable's checkout-relative path and the `sha256:<hex>` digest
recorded when profiling. This mode needs only the launcher and driver.

```sh
"$d/launch" "$d/driver" "$d" direct-symbols "$H" "$image" "$recorded_digest"
```

The check runs GNU readelf on a digest-checked copy with external debug
links disabled. It leaves the executable and the release build unchanged.
For Linux x86-64 Direct images, use the following attribution rules.

* Map file offsets to virtual addresses through the corresponding `PT_LOAD`.
* In native `.text`, use named `.symtab` functions, including local helpers.
  Match `[st_value, st_value + st_size)` by address. Names can repeat.
  The check compares all positive-size ranges with `.eh_frame`, rejects
  overlaps and reports zero-size labels and each unresolved interval.
* In `.text.hirsel`, Direct DWARF subprograms use `low_pc` and a byte count
  in `high_pc`. The check verifies that these ranges lie in generated code.
  Leave samples outside known ranges unattributed.
