# Private Direct fault shells

Use a native `hirsel-runtime-build` executable, LLVM tools on PATH and the
Direct shell's Linux linker prerequisites. Darwin also needs a native
`hirsel-compiler` executable for its branch veneer. The builds print the
paths to pass to the fixture drivers. Build the [native test driver](../hirsel-native-tests/README.md)
in the same relative output directory for the Linux x86-64 checks.

```sh
bash runtime/build.sh --private-faults "$rt_build" "$out" linux-x86_64
"$out/launch" "$out/driver" "$out" faults "$H"
bash runtime/build.sh --private-faults "$rt_build" "$out" linux-arm64
bash runtime/build.sh --private-faults "$rt_build" "$out" darwin-arm64 "$compiler"
```

All paths below are relative to `$out/private-faults`.

| Fixture input | Linux x86-64 | Linux ARM64 | Darwin ARM64 |
|---|---|---|---|
| `HIRSEL_STORE_CRASH_RUNTIME` | `linux-x86_64/w2.shell` | — | — |
| `HIRSEL_DISK_FAULT_RUNTIME` | `linux-x86_64/disk.shell` | `linux-arm64/disk.shell` | `darwin-arm64/sim.shell` |
| `HIRSEL_DISK_FAULT_ARCHIVE` | `linux-x86_64/disk.a` | `linux-arm64/disk.a` | `darwin-arm64/libhirsel_direct_sim_v1.a` |

Use the W2 shell with `tools/nightly-vopr.sh build` and the disk shell
with the [Store fixture builder](../../tools/store-chaos/README.md#disk-fixtures).
On Darwin, stage the matching archive with the shell in a **private** kit
using `runtime/hirsel-direct-shells/stage-darwin.sh` with
`$out/private-faults/darwin-arm64` as its second argument. The Sim veneer
has the standard import table. The archive supplies the fault implementation.
Keep these artifacts out of release kits.

Both profiles use the Sim ABI. The compiler must enter via `os_run` with
the argument views, single directory grant and parameter list in OsConfig.
Use `entry_grant`, `args_get`, `args_len`, `host_op`, `host_dir_entry`,
`host_at`, `host_stat`, `hostfile_drop`, `host_io` and `host_clock` for fixture
effects. Inline file and stream syscalls bypass the provider. The Linux
shell and Darwin archive expose `hirsel_core_fault_disk` or
`hirsel_core_fault_w2` for detection.

The W2 profile accepts a single inherited HFL1 fixture socket. It runs the
Store crash model across init, write and recovery, or only recovery for
`HIRSEL_W2_LOAD_DIR`. The disk profile supports ordinary setup and dump
runs and HFD1 runs against the granted root. It binds the plan to the
executable digest and directory identity before entry. Receipts cover
synchronous writes, manifest publication and durability barriers. Direct
uses synchronous I/O here and refuses ring-only plans. The Linux smoke
drives both controllers through the linked runtime entry points with a
small native fixture. Running the Store workloads also requires compiler
lowering that routes the fixture effects through those entry points.
