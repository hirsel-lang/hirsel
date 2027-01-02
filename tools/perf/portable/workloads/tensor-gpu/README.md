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
| `adamw-final` | Run 16 AdamW updates separately, read the final weights | 1 |
| `adamw-batch` | Run the same 16 updates in one GPU call, read the final weights | 1 |

The first four graphs use 0.25 for x and 0.5 for y where needed. For the
carried state, element `j` begins at `j / 16384` and increases by
`(1 + j % 7) / 16384` on every step, including warmup. These values are
exact in FP32. Every element of every observed result must equal its
independent closed-form value. All three carry cases have the same final state.

GPU samples report vendor, driver, submissions and bytes transferred in each
direction during the timed steps. Each call checks the generation, submission,
upload size, requested download size and chunk count. Only the two AdamW
rows upload data after warmup. The
first two carry rows download 1,048,576 and 65,536 bytes respectively.
Both make 16 synchronous calls. An empty output list still runs a step
and waits for completion. Compare `carry-final` with `carry-batch` to
hold the 65,536-byte download fixed and measure the cost of waiting.
The batch uses `gpu.run_steps`. Its submission count depends on the work
budget. The CPU runs the same 16 updates and reads only the final state.
The three rows isolate transfer and synchronization costs. They
exclude first-use latency and do not estimate how fast a GPU kernel
runs in isolation.

## Training with changing coefficients

AdamW keeps the weights and both moment vectors on the device. Both rows
start at `j / 16384` with zero moments. Gradients are constant over time,
+1 on even indices and −1 on odd indices. Correcting both moments makes
the first equal to the gradient and the second equal to one. With a learning
rate of 1/16, epsilon 1 and decay 1/8, each ideal update is
`w = (127/128) * w - gradient/32`. The two moment decay factors are 1/2
and 3/4. The check applies this independent recurrence for all 20 steps,
including warmup, with absolute tolerance 0.000002 per FP32 weight.

The GPU plan writes the new weights and both moments in one dispatch per
update. A submission can contain multiple updates. The workload checks the
dispatch layout separately from the numerical and transfer checks.

Both GPU paths upload two correction words per timed update (128 bytes
in total) and return 65,536 bytes once. Compare the submission counts to
see how many waits the batch avoids on this device. Both CPU controls
advance the same optimizer 16 times and read the last weights once.
