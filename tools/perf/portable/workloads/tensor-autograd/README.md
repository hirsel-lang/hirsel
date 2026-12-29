# Tensor views, gradients and MNIST training

This CPU workload uses the public graph, differentiation, planning, training and
checkpoint APIs of `hirsel.ai/tensor` at
[`42f480dae8dddd77c56b5ab6b4c03c9639614d28`](https://github.com/hirsel-lang/math/tree/42f480dae8dddd77c56b5ab6b4c03c9639614d28/tensor).
Its local workspace locks the matching math root independently of GPT-2.

## Engines and rows

| Engine | Arithmetic and build | Scope |
|---|---|---|
| `hirsel` | Strict FP32, `--release --target-cpu x86-64-v3` | All rows |
| `hirsel-strict-baseline` | Strict FP32, plain `--release` | Separate `baseline-` rows |
| `torchnim-strict`, `torchnim-fast` | [TorchNim](https://github.com/kbelludoo/torchnim) ee9d40856117, Nim 2.4.4 ORC, GCC -O3 x86-64-v3, respectively -ffp-contract=off and -ffast-math -mfma | Views, products, training |
| `openblas-fast-1t`, `openblas-fast-4t` | [OpenBLAS](https://github.com/OpenMathLib/OpenBLAS) 993fad6aebbc, static Haswell kernels with FMA, pthreads, no dynamic dispatch | Products including both gradients |
| `c-strict` | Explicit C loops, GCC -O3 -march=x86-64-v3 -ffp-contract=off | Reductions |
| Optional PyTorch fast | CPU 2.16.0, runtime CPU dispatch, 1 and 4 threads | All non-baseline cases |

The portable runner interleaves five samples, rotating the first engine.
Single-thread arms use its selected core. OpenBLAS sets and verifies its
thread count. Four threads are a requested team size. A library may dispatch
smaller products serially. The baseline comparisons require identical ordered
FP32 digests. The same full-output checker runs on every sample.

| Row | Candidate | Large |
|---|---|---|
| `strided_view_bwd` | 7×33×130, width 40 | 16×128×256, width 80 |
| `broadcast_bwd` | 7×33×65 | 16×128×128 |
| `bmm_contig`, `bmm_strided`, `bmm_bcast` | B,M,K,N = 7,33,65,17 | 16,128,128,64 |
| `train_step` | First 32 images | First 128 images |
| `reduce_{last,first,all}_{contig,transposed,strided,broadcast}_{fwd,bwd}` | 7×33×130 | 16×128×256 |

The strided loss uses a step-two view twice in the same product, its transpose
and two overlapping slices of the same leaf. The broadcast loss squares an
affine expression. Batched products use a weighted sum. The sliced left operand
has twice the physical width and the broadcast case shares one right matrix.
The BLAS driver includes the input pack and gradient scatter in its window.

Reductions walk the logical view in row-major order. Transpose swaps axes 0 and
2, striding takes every other last-axis element, and expansion repeats a
single batch. Forward returns each group sum. Backward sums those outputs to
a scalar and returns the scalar, group sums and full base gradient. A repeated
leaf accumulates once per use. Strict C writes explicit gradient buffers.
A plan may represent a constant gradient as a view until output serialization.

Training uses a valid 3×3 convolution with eight filters, ReLU, 2×2 max
pooling with stride two, a 1352×10 linear layer, mean cross entropy and AdamW
on both weights and biases. The learning rate is 0.001, betas 0.9 and 0.999,
epsilon 1e-8 and weight decay 0.01. Every sample starts from identical
parameters, takes one warm step, then times the next step on the same batch.
The independent ten-step check starts at step zero with successive batches
of 32. It compares all 547,610 FP32 loss, logit, gradient, weight and moment
values to strict TorchNim and requires bit-identical resume after step five.

## Inputs and checks

The Makefile verifies both Git revisions, Nim's archive and the compressed
and uncompressed MNIST training files. It fetches the latter from the
[OSSci mirror](https://ossci-datasets.s3.amazonaws.com/mnist/) or the Google
CVDF mirror. MNIST is by Yann LeCun, Corinna Cortes and Christopher Burges,
[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/).
The generator divides pixels by 255 in FP32, keeps dataset order, and emits
one-hot targets. Neither the images nor their crops are distributed here.

`corpus.c` emits little-endian FP32. Its 32-bit LCG uses multiplier 1664525,
increment 1013904223 and the high 16 bits divided by 65536. The seed resets
to 20261229 per row and to 77777 for the four training arrays. The SHA-256
manifest covers every timed input. Small frozen vectors cover exact dyadics,
first-winner max ties, an all-negative-infinity group, a noncontiguous reshape,
expansion and a four-dimensional partially broadcast product. The smooth
cases use independent FP64 scalar definitions. Separate shape checks exercise
empty contraction, singleton aliasing and gradients, incompatible shapes,
out-of-bounds slices and empty means.

`check.c` rejects wrong lengths and nonfinite values. The intentional
infinity case uses a separate exact hash. Per-element limits are
`absolute + relative × |reference|`. The loss uses absolute 1e-4 plus the
relative column below. Entries give candidate / large where they differ.

| Case | Absolute | Relative | Loss relative |
|---|---|---|---|
| Strided | 2e-6 | 2e-6 | 2e-4 / 2e-3 |
| Broadcast | 1e-4 / 3e-3 | 2e-5 / 1.3e-4 | 2e-4 / 2e-3 |
| Contiguous and strided products | 2e-5 / 5e-5 | 2e-5 / 5e-5 | 2e-4 / 1e-3 |
| Shared right matrix | 5e-5 / 2e-4 | 2e-5 / 1.3e-4 | 2e-4 / 1e-3 |
| Training | 5e-4 / 1e-3 | 5e-4 / 1e-3 | 5e-4 / 1e-3 |

The budgets reflect FP32 unit roundoff 2^-24, a handful of overlapping
contributions, 65 or 128 terms per dot, and up to 2,048 contributions to
a shared bias. Losses include longer sums. The ten-step trace uses absolute
1e-4 for loss and logits and 1e-3 for derivatives and accumulated state.
Small view checks allow 1e-6 for arithmetic and require exact selected
elements. The four-dimensional product allows 2e-6 forward and 5e-6 backward.

Strict reductions must match C bit for bit. Each input is a multiple of
2^-16. Groups of at most 256 terms are exact, as are the integer gradients.
For PyTorch's reassociated full sums and scalar losses, the reference is an
independent FP64 sum rounded once to FP32. The absolute budget is one input
quantum per started block of 512 terms, the point where a worst-case partial
sum reaches 24 significant bits. This is a fixed test threshold for this
corpus, not a worst-case bound on arbitrary sums.

## Running

Select `--rows tensor-autograd` with the [portable runner](../../README.md).
The first setup builds the peers in
`$HOME/.cache/hirsel-bench-peers/tensor-autograd`. It needs Git, GNU Make,
GCC, curl, tar, xz, gzip and standard Linux tools. The portable setup leaves
PyTorch out of the regular download. To use the optional tool or record
allocation data, run these commands from the repository root on x86-64-v3.
Set `HIRSEL` to an absolute path to the compiler.

```bash
src=$PWD/tools/perf/portable/workloads/tensor-autograd
store=$PWD/core/vendor
work=$(mktemp -d)
cd "$work"
mkdir src
cp -R "$src"/hirsel* src/
flags=(--release --frozen --package-store "$store" --dir "$work" --grant Args --grant Clock --grant Stdout)
"$HIRSEL" build src/hirsel "${flags[@]}" --target-cpu x86-64-v3 -o hirsel
"$HIRSEL" build src/hirsel "${flags[@]}" -o baseline
make -s -f "$src/Makefile" setup
make -s -f "$src/Makefile" torch-check
make -s -f "$src/Makefile" memory HIRSEL="$HIRSEL"
```

`torch-check` downloads and verifies the official Linux CPU wheel, extracts
it with Python 3 and links the C++20 driver against its headers and libraries.
Each invocation prints the selected CPU capability and thread count to stderr.
For example, run `./torch reduce_first_broadcast_bwd large 2 . out 4` and
`./check reduce_first_broadcast_bwd large reduce_first_broadcast_bwd-large.ref out fast`.
Use the same arguments with one thread for the single-core comparison.

Each driver warms once before opening the counter window. Input decoding,
plan construction, snapshot materialization, serialization and comparison
are outside. Execution includes gradient clearing, eager graph work where
applicable, packing and optimizer updates. All drivers also accept
`--perf-fifo CONTROL ACK` after their ordinary arguments for perf stat with
counters initially disabled.

The side pass records `plan_ns` for graph construction, differentiation and
planning, `kernel_ns` for execution and `copies` for explicit graph Copy nodes.
This last count excludes internal panel packs, window buffers and output
serialization. Subtract the one-step allocation count from the two-step
count for an incremental step. Hirsel uses exact profiler records. Confirm
zero losses, unmatched frees and live blocks before using `mem_frees`.
Native probes use glibc usable sizes and a separate Nim `-d:useMalloc` build.
Peak live bytes cover the process including setup and outputs. The two
allocators have different accounting boundaries. No probe runs during scoring.
