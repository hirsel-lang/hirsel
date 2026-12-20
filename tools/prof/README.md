# Hirsel profiler

The launcher in `native/` owns Linux file descriptors, perf rings and process
lifetimes. The checked `core/hosts/prof_image` package handles requests, producer
events, symbolization, HPROF and exports. The development launcher contains that checked
image followed by its little-endian 64-bit length. The launcher executes the
image from a sealed memfd. A staged CLI verifies the entire executable digest.

From the repository root, set `RT_BUILD` to an existing native
`hirsel-runtime-build` compiler and `SEED` to a compatible staged CLI. Both must
be absolute paths. The old seed needs one generation to learn the profiler pin.

```sh
export RT_BUILD
bash tools/prof/build.sh
"$SEED" self-host stage --out target/seed-prof
target/seed-prof/hirsel self-host stage --prof-shell target/prof-shell --out target/release-prof
target/release-prof/hirsel self-host prof
target/release-prof/hirsel self-host prof-image
cmp target/prof target/release-prof/toolchain/libexec/hirsel/prof
bash tools/prof/tests/live.sh
HIRSEL_TOOLCHAIN_BUNDLE="$PWD/target/release-prof" python3 -B tools/tests/prof_toolchain.py
```

The build script runs the bare ring checks. To run the checked laws outside
the parent hosts workspace, copy the package to an empty directory.

```sh
mkdir -p target/prof-laws
cp core/hosts/prof_image/*.{hirsel,lock,hcfg} target/prof-laws/
target/release-prof/hirsel check target/prof-laws --frozen
target/release-prof/hirsel test target/prof-laws --all --rerun -j 2 --test-timeout 300
```

Use `target/release-prof/hirsel prof run . --out run.hprof` for packages or
`target/prof exec ./app --out run.hprof -- arg` for a native executable.
Choose a new destination. Linux publication writes an anonymous temporary file,
syncs it, links it under a random temporary name, renames it with
`RENAME_NOREPLACE` and syncs the directory. Reading and capture need a writable current directory
for private staging and an output filesystem with O_TMPFILE support.

## Release kits

From the repository root, run `tools/self-hosting/build_3target_kits.sh` with
the prepared inputs from `bootstrap_zero_rust.sh`. The builder installs a
standalone `libexec/hirsel/prof` in each kit. The kit manifest covers the
profiler through the tarball SHA-256. To rebuild just those images, use

```sh
bash tools/prof/build_3target.sh "$EXTRACTED_X86_KIT" "$RT_BUILD" "$ARCHIVES" "$LIBSYSTEM_TBD" "$OUTPUT"
bash tools/prof/tests/workloads.sh "$DIRECT_COMPILER" "$SHELL_KITS" "$SEED" target/prof-workloads
bash tools/prof/tests/inflight.sh "$OUTPUT" target/prof-workloads
bash tools/prof/tests/targets.sh "$OUTPUT" target/prof-image spin.hprof memory.hprof
bash tools/prof/tests/snapshots.sh "$OUTPUT/linux-x86_64/libexec/hirsel/prof"
bash tools/prof/tests/sources.sh "$OUTPUT/linux-x86_64/libexec/hirsel/prof" target/release-prof/hirsel "$SPIN_PACKAGE"
```

Buck uses the native stage for Linux x86-64. For an ARM64 distribution
build, `tools/buck2/stage-helpers.sh` stages the cross-built profiler with
the other desktop helpers.

The cross build emits objects for the same checked reader and links them with
the target runtime. The Linux binaries use static libc. Darwin links libSystem.
The pinned release CLIs predate the `prof` subcommand. Invoke the installed
executable directly, with `--cli /absolute/path/to/hirsel` before `run` for
a package build. The staged x86 CLI above also supports `hirsel prof run`.

## Capture and reporting

On Linux, `run` uses the package directory for source snippets. Pass
`--source-root DIR` to select the workspace for `exec`. The reader uses
relative Hirsel paths from debug information and checks available digests.
It only embeds lines referenced by captured frames.

Use `--mem --set host.prof.mem_rate=1` for every Direct allocation. Build
the workload with this tree's Direct compiler and the target empty shell.
The observer records aligned payload allocations, releases, allocation sites and timestamps
on descriptor 198. The heap traffic class covers payloads over 256 KiB.
ARM64 records offsets relative to the program entry so PIE relocation does
not require guest perf data. Sampling affects traffic estimates. Live and peak bytes
come from replaying every address lifetime. These are payload bytes, excluding
RSS, allocator slack and budget charges. HIRSOBS5 jobs use the runtime importer.

For folded allocation stacks weighted by observed bytes use
`prof export run.hprof --format folded --mem --out stacks`. The spelling
`collapsed` is equivalent. For Linux user-mode emulation run the ARM64
profiler under QEMU with `exec APP --runner /usr/bin/qemu-aarch64-static
--no-cpu --mem --out run.hprof`. Set `QEMU_LD_PREFIX` to the guest sysroot.
The runner receives the open application image through /proc/self/fd.

For streaming runs, pass `--snapshot-ms 500` to Linux `exec` or `run` for
periodic snapshots, or send SIGUSR1 (manual) or SIGUSR2 (incident) to the Linux
supervisor after launch. A producer connected to `HIRSEL_PROFILE_EVENTS` can
also submit `snapshot` with a trigger, session, source, pid, window and fresh
sequence. A completed producer event crossing its positive `threshold_ns`
requests an incident cut. The supervisor pins the monotonic time and
publishes `OUT.1`, `OUT.2`, etc. during collection. On exit it writes
`OUT` with the next sequence. Read a cut with
`prof snapshot OUT.1 --out snapshot.json`. Perf drains continue while each cut is encoded. The
period is a minimum scheduling interval. Keep space for each numbered file.

Rolling jobs publish their retained CPU window and producer events every
second. In-flight windows have `rolling_window=1` and
`runtime_trace_complete=0`. The final rolling file includes the checked
HIRSOBS5 exit cut and requires complete runtime coverage.

Linux `self-check` measures live process clocks and max RSS without perf.
Darwin `exec APP --mem --out FILE` records Direct allocations only. Use
a relative executable path and the same memory rate setting as on Linux.
Darwin `self-check --out FILE` samples the calling thread. Darwin
`attach PID --duration SECONDS --out FILE` requires Mach task access and
samples the first enumerated thread. The walk follows up to 14 frame records
and stores raw addresses. Darwin offline input paths are relative to the
working directory. Use a fresh output name on every platform.
