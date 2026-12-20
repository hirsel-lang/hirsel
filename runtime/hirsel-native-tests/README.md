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
| [symbols](inventory.hirsel) | Scan declarations, registry, compiler references and Linux x86-64 exports with rg and nm. Write `$d/symbols.tsv` and reject duplicates and missing required symbols. |
| [archives](inventory.hirsel) | Link static hooks, check slots, observers and worker timing, run `symbols` and compare the entire [inventory](../hirsel-rt-kernel/symbols.tsv). |
| [programs](programs.hirsel) | Link bare and Direct probes, then build 25 programs each on LLVM and Cranelift with the ordinary runtime. Check exit status, diagnostics, output and linked symbols. |
| [host](../hirsel-rt-host/ABI.md) | Linux file, network, process and cgroup operations. Only ENOSYS and EPERM skip the io_uring probe. |
| [reactor](../hirsel-rt-reactor/README.md) | Static epoll and io_uring consumers. Both backends must work. |
| [contained](../hirsel-rt-contained/README.md) | Build and run the checked guest client and static supervisor with a delegated user systemd unit. |
| [profile](../hirsel-prof-native/README.md) | Darwin snapshot, CFI, ring laws and live child sampling with perf. |
