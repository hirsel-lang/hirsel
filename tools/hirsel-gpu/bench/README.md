# Compiler process benchmark

For application builds, use [hirsel build --gpu](../../../docs/spec/gpu.md) and
compare saved `--metrics` files with `hirsel prof builds`. The process benchmark
below deliberately measures the isolated backend, including startup, without
the launcher's cache lookup. Run `make -sf tools/hirsel-gpu/Makefile build` at
the repository root to obtain `target/hirsel-gpu/hirsel-gpu` for this benchmark.

Build from this standalone directory with a release kit. The runner needs `HostExec` to invoke the two compilers. Use trusted executable paths and source trees.

```sh
"$HIRSEL" build . --frozen --release --grant Exec=host -o "$RUN/gpu-bench"
cd "$RUN"
taskset -c "$CPU" ./gpu-bench emit 31 ./hirsel-gpu spirv map triple 8 triple.hirsel
taskset -c "$CPU" ./gpu-bench emit 31 ./hirsel-gpu assets graphics "$VS" "$FS" "$SCENE"
taskset -c "$CPU" ./gpu-bench emit 31 ./hirsel-gpu bindings compute "$CS" 64 1 1 "$HELPERS" "$BODY"
```

Set `RUN` to an existing absolute directory and `CPU` to an available logical CPU. Put the compiler and input files there. The map example uses the ordinary function in [the GPU documentation](../../../docs/spec/gpu.md). Arguments following the executable go directly to the compiler, with the original file order.

Each invocation uses a fresh process. One warmup establishes the expected binary stdout. The sampler uses an odd number of repetitions from 3 through 10001, drains stdout through EOF, waits for exit, then checks every byte against the reference. Empty output, mismatches, child failures, more than 64 MiB of stdout or a two-minute timeout fail the run. The monotonic clock covers process creation, startup, input reads, compilation, output transfer and exit. It excludes argument preparation, output comparison and hashing. Validate semantic correctness separately with the consumers.

For ordinary CPU builds, use sibling directories `before` and `after` containing two snapshots and the same relative package. Pass an absolute path for `HIRSEL`. A shared package store in `$RUN/vendor` can serve both.

```sh
taskset -c "$CPU" ./gpu-bench cpu 31 "$HIRSEL" before after compiler/hirsel-size-class \
    --release --frozen --package-store ../vendor
```

The runner supplies `build` and the same temporary output path on both sides. It reads and removes the executable after each timed process exits. Both warmups and every measured build must emit the same bytes. Each round measures both snapshots and reverses the order on alternate rounds. Normal caches remain enabled, so a warm build may reuse compiler work.

Each command emits one JSON receipt with the exact arguments, artifact length and SHA-256. Each series includes the warmup time separately, chronological nanosecond samples, median, nearest-rank p90 and maximum child RSS in bytes over measured invocations. A zero RSS means the host did not report it. Record the input digests, compiler revision, kit, CPU and host load alongside the receipts.
