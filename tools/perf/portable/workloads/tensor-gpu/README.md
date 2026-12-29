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

The four 128 by 128 FP32 graphs compute a matrix product, the chain
`(x + y) * y - x`, and sums along axes 0 and 1. Inputs are 0.25 and 0.5.
Every output element must equal the exact result for its operation.
Both engines use the same release binary and graph. The first engine
runs the GPU plan and the second uses the CPU package.

Four warmup calls precede 16 timed synchronous runs per sample. The clock
includes dispatch, staging of the first output and the fence wait. Feeding
the inputs, plan construction and converting the final result back to a
host list are outside the clock. The reported metric is wall time per
run. No CPU implementation of Vulkan qualifies as GPU evidence.
