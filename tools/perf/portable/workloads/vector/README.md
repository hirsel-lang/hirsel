# Packed loops

## Reductions and scale

Hirsel and safe Rust run 200 passes over a ramp of 1,000,003 unsigned 32-bit integers. Each row visits 200,000,600 elements. The final three elements exercise the scalar tail even with eight packed lanes.

| Row | Work per pass | Expected answer |
|---|---|---:|
| `sum` | Replace element zero with the pass number, then sum the whole array with wrapping addition | 776467732 |
| `count` | Count elements below the pass number and accumulate the counts | 19900 |
| `scale` | Multiply every element by three with wrapping arithmetic and report the final value at index one | 2868424865 |

The runner checks each answer and element count on every launch. During setup, `scale check` also verifies each element against its index times 3²⁰⁰ modulo 2³². This checks the tail and keeps every store observable.

The two programs use `x86-64-v3`. Select one idle performance core with the caller's affinity mask. The portable runner records the Rust version, warms both programs once and alternates the order over five measured samples. The `kernel_ns` timer excludes ramp creation. The user instruction and cycle counters cover the whole process. Divide those counters by 200,000,600 for cost per element.

## Independent loop exits

The four `escape` rows use the same [ordinary Hirsel loop](escape/main.hirsel).
Each pixel advances until it leaves the circle of radius two or completes 256
iterations. Pixels finish at different times. SIMD code must keep completed
counts fixed while the remaining lanes run. A width of 1,021 leaves a tail in
every row.

| Rows | Column order | FNV-1a over little-endian u32 counts |
|---|---|---|
| `escape-adjacent`, `escape-tasks-adjacent` | left to right | `6121573987586075260` |
| `escape-shuffled`, `escape-tasks-shuffled` | `(i * 257) % 1021` | `6456166925796658484` |

Both orders visit every pixel exactly once. The harness requires 784,128 results
and 54,425,348 iterations in each sample. The checksum also checks order. A
separate scalar binary32 calculation with contraction disabled supplies these
values. Adjacent columns tend to finish together. Shuffling changes how long a
group has to wait for its slowest lane.

The serial entry runs on one core with `Args`, `Clock` and `Stdout`. The
`parallel` entry adds `Tasks` and uses `std.task.map_ranges` over 16 balanced
row bands with up to four live child tasks. Each child shares read-only columns,
owns its output and reserves space for the band plus 64 KiB. The runner selects
four distinct cores and checks that the program admitted a width of four.
An ordered join preserves row order even when bands finish out of order.

Both builds target `x86-64-v3`. The `hirsel` arm uses the compiler defaults.
The `without-loop-tests` control compiles the identical source with
`--disable-pass loop_tests`. This disables other loop simplifications too.
Use the paired result to measure that pass as a whole. Compare serial and
task rows separately. `kernel_ns` includes output allocation, rendering and
any task launch and join costs. It excludes column setup and hashing.
Only the serial rows collect whole-process hardware counters.

The coordinates, recurrence and adjacent workload follow
[Goose's Mandelbrot example](https://github.com/aardappel/goose/blob/f737fe90f4efafa7ca2d0da1f48246ef9df80613/bench/spmd/kernels/mandelbrot.goose)
under [Apache 2.0](LICENSE-Goose). Hirsel computes columns in advance, adds
the permutation and task variants, and records each sample separately.
Both timed arms run Hirsel.
