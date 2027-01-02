# Tensor kernels on Vulkan hardware

This is an opt-in workload. From the unpacked bundle root on a Linux host
with `vulkaninfo` and a hardware Vulkan driver, run

```sh
gpu="$PWD/runner/portable/workloads/tensor-gpu/hardware"
bash run --workload "$gpu" --rows tensor-gpu --prepare
bash run --workload "$gpu" --rows tensor-gpu --measure
```

The runner treats unmet prerequisites as failures, so discovery skips the
nested manifest unless it is explicitly selected. A software-only machine
reports an unmet hardware requirement when selected. The program also requires
the GPU flag when selecting the adapter and building the plan. Output
records vendor and driver IDs on the GPU path.

## What a step measures

Both engines use the same release binary and the same 128 by 128 FP32
graph. Each sample builds one plan, feeds inputs once and warms it up
for four steps. The clock then covers 16 graph steps, including
the requested results as host lists. On GPU this includes submission,
copies and completion waits. The runner reports `ns_per_step` as
`run_ns / iters`. Plan creation, initial feeds, warmup and verification
are outside this interval. Older results that excluded host conversion
measure a different interval.

| Row | Work per step | Observations in 16 steps |
|---|---|---:|
| `matmul` | Matrix product | 16 |
| `chain` | `(x + y) * y - x` | 16 |
| `sum-first` | Sum along axis 0 | 16 |
| `sum-last` | Sum along axis 1 | 16 |
| `carry-each` | Feed `x + y` back into `x` | 16 |
| `carry-final` | Same recurrence, request only the last result | 1 |
| `carry-batch` | Advance the same recurrence 16 times in one call, then read | 1 |

The first four graphs use 0.25 for x and 0.5 for y where needed. For the
carried state, element `j` begins at `j / 16384` and increases by
`(1 + j % 7) / 16384` on every step, including warmup. These values are
exact in FP32. Every element of every observed result must equal its
independent closed-form value. All three carry cases have the same final state.

GPU samples report vendor, driver, submission count and bytes downloaded
during the timed steps. Each call checks generation, submission, absence
of uploads, and the requested download size and chunk presence. The
first two carry rows download 1,048,576 and 65,536 bytes respectively.
Both make 16 synchronous calls. An empty output list still runs a step
and waits for completion. Compare `carry-final` with `carry-batch` to
hold the 65,536-byte download fixed and measure the cost of waiting.
The batch uses `gpu.run_steps`. Its submission count depends on the work
budget. The CPU runs the same 16 updates and reads only the final state.
The three rows isolate transfer and synchronization costs. They
exclude first-use latency and do not estimate how fast a GPU kernel
runs in isolation.
