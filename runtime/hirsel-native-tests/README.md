# Native runtime tests

Run from the repository root on Linux x86-64. Use a writable directory
relative to the checkout for the tools, archives and per-run files.
The checked [driver](main.hirsel) sends argument vectors and file actions
to a bare Hirsel [launcher](launcher.hirsel). The launcher uses glibc
`posix_spawnp` and inherited descriptors. Only pass it a trusted driver.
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
runtime/build.sh "$out/rt-build" "$out" linux-x86_64
```

Build both parts of the test runner with the self-hosted toolchain.

```sh
"$d/rt-build" --runtime-build --emit=obj runtime/hirsel-native-tests/launcher.hirsel > "$d/launcher.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$d/launcher.o" -o "$d/launch"
"$H" build runtime/hirsel-native-tests --frozen -o "$d/driver"
```

For `native-archive`, omit the final `linux-x86_64` argument from the archive
build to produce all three desktop archives. The driver accepts the macOS
arm64 libSystem stub and an optional linker path after the CLI path.

Only `programs` needs `kernel-direct`. Only `profile` needs `prof-image`.

```sh
(cd compiler && "$H" build hirsel-compiler -o kernel-direct && mv kernel-direct "$out/")
cp -R core/hosts/prof_image "$d/prof_image"
(cd "$d/prof_image" && "$H" lock . --offline && "$H" build . --frozen -o prof-image && mv prof-image "$out/")
```

## Run

Choose a mode from the table. Use the installed development CLI for
`programs` to exercise both LLVM and Cranelift.

```sh
"$d/launch" "$d/driver" "$d" archives "$H"
"$d/launch" "$d/driver" "$d" programs "$CLI"
```

| Mode | Checks and requirements |
| --- | --- |
| [symbols](inventory.hirsel) | Check the [kernel ABI](../hirsel-rt-kernel/symbols.tsv) against live declarations and Linux x86-64 exports. Read the [import registry](../../compiler/hirsel-packed-place/rows.hirsel) and check compiler task adapters against the [Direct slots](../hirsel-direct-shells/shell-abi.txt). Write `$d/symbols.tsv` and reject duplicates and missing required symbols. |
| [archives](inventory.hirsel) | Link static hooks, check slots, observers and worker timing, run `symbols` and compare the entire [inventory](../hirsel-rt-kernel/symbols.tsv). |
| [programs](programs.hirsel) | Link bare and Direct probes, then build 25 programs each on LLVM and Cranelift with the ordinary runtime. Check exit status, diagnostics, output and linked symbols. |
| [host](../hirsel-rt-host/ABI.md) | Linux file, network, process and cgroup operations. Only ENOSYS and EPERM skip the io_uring probe. |
| [reactor](../hirsel-rt-reactor/README.md) | Static epoll and io_uring consumers. Both backends must work. |
| [contained](../hirsel-rt-contained/README.md) | Build and run the checked guest client and static supervisor with a delegated user systemd unit. |
| [profile](../hirsel-prof-native/README.md) | Darwin snapshot, CFI, ring laws and live child sampling with perf. |
| [frames](archive.hirsel) | Build and run the packed module fixture and write its binary output to `$d/frames`. |
| [native-archive](../README.md) | Run both Linux slab and pool clients, then cross-link the Darwin clients. Pass `"$LIBSYSTEM_TBD"` and optionally a linker (default `ld64.lld-21`). |
| [crash-build](crash.hirsel) | Build the foreign package and provider, keeping the staged directory printed on stderr. |
| [crash](../hirsel-crash-model/README.md) | Link both C callers, check snapshot recovery and run all 15 laws with a CLI supporting Foreign test grants and Cranelift. |
| [faults](../private-faults/README.md) | Use the Linux x86-64 private archives under `$d/private-faults` to check W2 and disk receipts, holds, cuts and launch refusals. |
| [fault-pipes](../private-faults/README.md) | Pass the absolute build store path and optionally QEMU AArch64 after the CLI. Exercises Exec launches of native W2 and native or ARM64 disk fixtures. |
| [exec-inspect](exec.hirsel) | Pass a desktop target and helper image to check its executable format, imports, symbols and linkage. |
| [exec](../hirsel-exec-helper/README.md) | Run the Linux helper protocol and injected wait failure. Optionally pass a helper image and an emulator path. |
