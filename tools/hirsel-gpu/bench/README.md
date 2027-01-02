# Compiler process benchmark

For application builds, use [hirsel build --gpu](../../../docs/spec/gpu.md) and
compare saved `--metrics` files with `hirsel prof builds`. The process benchmark
below deliberately measures the isolated backend, including startup, without
the launcher's cache lookup. Run `make -sf tools/hirsel-gpu/Makefile build` at
the repository root to obtain `target/hirsel-gpu/hirsel-gpu` for this benchmark.

Build from this standalone directory with a release kit. The runner needs `HostExec` to invoke the two compilers. Use trusted executable paths and source trees.

```sh
"$HIRSEL" build . --frozen --grant Exec=host -o "$RUN/gpu-bench"
cd "$RUN"
"$HIRSEL" build scene --gpu triple.gpu.json --emit job -o triple.job
taskset -c "$CPU" ./gpu-bench emit 31 ./hirsel-gpu triple.job
```

Set `RUN` to an existing absolute directory and `CPU` to an available logical CPU. Put the compiler and input files there. Capture any plan, including a linked pair, with the same compiler generation as the helper you time. The runner reads the job once before warmup, feeds its bytes on stdin for each process, and records the job digest.

Each invocation uses a fresh process. One warmup establishes the expected binary stdout. The sampler uses an odd number of repetitions from 3 through 10001, drains stdout through EOF, waits for exit, then checks every byte against the reference. Empty output, mismatches, child failures, more than 64 MiB of stdout or a two-minute timeout fail the run. The monotonic clock covers process creation, startup, input reads, compilation, output transfer and exit. It excludes argument preparation, output comparison and hashing. Validate semantic correctness separately with the consumers.

For ordinary CPU builds, use sibling directories `before` and `after` containing two snapshots and the same relative package. Pass an absolute path for `HIRSEL`. A shared package store in `$RUN/vendor` can serve both.

```sh
taskset -c "$CPU" ./gpu-bench cpu 31 "$HIRSEL" before after compiler/hirsel-size-class \
    --frozen --package-store ../vendor
```

The runner supplies `build` and the same temporary output path on both sides. It reads and removes the executable after each timed process exits. Both warmups and every measured build must emit the same bytes. Each round measures both snapshots and reverses the order on alternate rounds. Normal caches remain enabled, so a warm build may reuse compiler work.

Each command emits one JSON receipt with the exact arguments, artifact length and SHA-256. Each series includes the warmup time separately, chronological nanosecond samples, median, nearest-rank p90 and maximum child RSS in bytes over measured invocations. A zero RSS means the host did not report it. Record the input digests, compiler revision, kit, CPU and host load alongside the receipts.

## Editing a shader through the public driver

Use the absolute path of one resolved kit throughout. Run in a writable directory.
The second command requires a configured remote client and matching workers.

```sh
taskset -c "$CPU" ./gpu-bench edit 31 "$HIRSEL" spirv
taskset -c "$CPU" ./gpu-bench edit 31 "$HIRSEL" metal
taskset -c "$CPU" ./gpu-bench edit 31 "$HIRSEL" vulkan
taskset -c "$CPU" ./gpu-bench edit 11 "$HIRSEL" spirv --remote
```

Each round changes a multiplier in a named helper module called by a separate map entry.
A per-run comment gives the fixture a new source identity without clearing
any cache. The first round warms the filesystem and build inputs. Each distinct
edit must change the artifact. A local round measures the changed build and
a disk hit. A remote round measures three calls on the same source.

1. `changed` uses `changed_arguments`, which add `--no-cache-write` for
   remote builds. The signed cache must miss.
2. `signed` repeats with `arguments`. The client must report a signed hit
   and may populate the disk cache. Local runs omit this measurement.
3. `repeat` must report a disk hit. All products in a round must match byte for byte.

Each series times the public build from process launch through exit,
including capture, lookup, compilation when needed, output publication and
JSON delivery. Source writes, reading back and verifying the artifact against
the reported product, size and digest, and removing it are outside the clock.
The receipt identifies the product and compiler and records source editions
and output digests in order, starting with the warmup. A repeat with another
edition or compiler fails even when the bytes match. The temporary directory
is removed at the end. Use `spirv`, `msl`, `hlsl`, `wgsl`, `wgsl-immediate`,
`native`, `metal`, `vulkan`, `d3d12`, `web` or `web-immediate`. The two
Direct3D forms measure HLSL generation. Run DXC separately to measure DXIL compilation.

For linked products the runner also checks the map entry, workgroup and edition,
records a stable `interface_sha256` and verifies that every change produced
different kernel code. The `kernel_digests` cover the decoded SPIR-V bytes or
the exact UTF-8 source. A change to the input hash alone fails this check.
Raw products have a null interface and no separate kernel digests.
These are timings to a file on disk. Pipeline creation, submission and
presentation must be measured by the consumer.

## Saving into two running GPU watchers

Use the same runner, kit and logical CPU as for `edit`. The commands
below compare fresh builds and persistent sessions for a linked Vulkan map.

```sh
taskset -c "$CPU" ./gpu-bench edit 31 "$HIRSEL" vulkan > builds.json
taskset -c "$CPU" ./gpu-bench save 31 "$HIRSEL" vulkan > saves.json
taskset -c "$CPU" ./gpu-bench save 31 "$HIRSEL" vulkan --spaced > spaced.json
```

`save` runs one local `hirsel dev` and one `hirsel check --watch --report-phases`
in separate directories. Both inherit the same cache and use the same plan,
entry point and helper as `edit`. Each edit increments the multiplier. The
runner stages the helper, starts the clock immediately before atomic rename,
and stops at a complete v2 JSON line. It repeats that save with identical bytes
on the other side only after receiving the first answer. The first command must
compile locally and the second must hit the shared cache. They swap roles for
the next edit. The command that leads a pair alternates between rounds.

The default measures bursts. On small plans, the watcher looks for another
save more frequently just after a result. Use `--spaced` to measure isolated
edits after this window. Before each new edit, the runner waits 100 to 110 ms
after the previous pair has finished. The delay varies to sample different
parts of a polling interval. `pause_before_ns` records the actual pause per
edition in source order, including zero for startup. Both watchers have been
idle for at least that long. The delay is outside the save measurements.

The initial source starts both processes. The next pair warms up both paths.
Each of the requested rounds then gives each command one `changed` and one
`repeat` sample. For each of these four series, `save_to_response` covers the
whole interval. `compiler_work` uses the reported dev elapsed time or the sum
of check phases, each verified against the non-overlapping stage durations.
`outside_compiler` subtracts those durations per sample. It includes watcher
detection, filesystem and scheduling delays, and response delivery. It cannot
isolate polling time. `phases_ns` starts with the warmup. The per-sample RSS
fields stay zero because the child survives the sample.

`local_first`, `helper_sha256` and the editions, product digests and linked kernel
digests in `history` follow source order, including startup and warmup. Both
commands must agree on compiler, edition, artifact size and SHA-256. The runner
checks the captured plan and both input hashes, reads and removes the dev
product, and requires the check directory to contain just the three inputs.
It applies the same product and kernel checks as `edit`. Each reply is bounded
to 64 KiB and 15 seconds. Each owned watcher must stop on interrupt with exit
130 and no extra output within five seconds.
