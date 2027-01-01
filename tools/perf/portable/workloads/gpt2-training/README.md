# GPT-2 training

Run `bash hirsel-perf/run --rows gpt2-training` in the unpacked bundle. The rows time
GPT-2 FP32 steps with `hirsel.ai/gpt2` (in the math repository) against `train_gpt2.c` from
[llm.c at f1e2ace](https://github.com/karpathy/llm.c/tree/f1e2ace), vendored in
`third_party/llm.c` (MIT).

| Row | Measured work |
|---|---|
| `forward` | Forward pass with cross-entropy loss, 3 steps after 1 untimed step |
| `train` | Forward, `zero_grad`, backward and AdamW update, 2 steps after 1 untimed step |
| `forward-4`, `train-4` | The same steps with Hirsel on 4 workers |

Each process loads the checkpoint and tokens, runs the untimed step, then times each step
with the monotonic clock. Loading, the untimed step, checks and output are outside the timer.
`ns_per_step` is the timed total over the timed steps. The counters
cover the whole process, checkpoint load included, on every thread.

| Engine | Build |
|---|---|
| `hirsel` | `hirsel build`; `gpt2.prepare` gets 1 worker, or 4 in the `-4` rows |
| `llmc-strict` | `gcc -O3 -fno-fast-math -ffp-contract=off -march=x86-64 -fno-tree-vectorize -static` |
| `llmc-omp-1`, `llmc-omp-4` | `gcc -O3 -fno-fast-math -ffp-contract=off -march=x86-64-v3 -DOMP -fopenmp -static`, with 1 and 4 OpenMP threads |

Both C builds link glibc statically, so `expf` and `logf` come from the glibc that built
them. glibc picks its `expf` by CPU, and the workload requires AVX2 and FMA.

## Fixtures

`peer gen B T L H C V Vp` writes an llm.c version 3 checkpoint with `max_seq_len = T` and a
token file. A u32 state starts at 42 and each draw sets `s = 1664525*s + 1013904223`
modulo 2^32. Parameters are drawn once per element in `fill_in_parameter_sizes` order.
Layer-norm gains are 1 and biases 0, and every other parameter is
`((int32)(s >> 24) - 128) / 4096`. The token stream continues the same state: B*T+1
tokens, each `(s >> 8) % V`, stored as little-endian u32. Targets are the inputs shifted
by one.

| Case | B | T | L | H | C | V | Vp |
|---|---:|---:|---:|---:|---:|---:|---:|
| `small` | 2 | 8 | 2 | 4 | 32 | 257 | 384 |
| `tail` | 1 | 7 | 2 | 4 | 32 | 257 | 384 |
| `large` | 4 | 64 | 8 | 8 | 512 | 4093 | 4096 |

`fixtures.sha256` holds the digests of all six files. The rows use `large`. The optimizer
uses a learning rate of 1e-4, betas 0.9 and 0.999, eps 1e-8, weight decay 0.01, and step
numbers from 1.

## Checks

Setup builds both peers and generates the fixtures, then checks their digests. For `small`
and `tail`, `check` mode writes 10 training steps as little-endian f32: all logits including
padding, the token losses, the mean loss, all gradients before the update, then parameters,
first moments and second moments after it. The strict peer, the OpenMP peer with 1 and with
4 threads, and Hirsel with 1 and with 4 workers must write identical bytes.

Each timed run prints the mean loss bits and a fold (`sum = sum*31 + bits`, u32) of the
final parameters after `train` or of the logits after `forward`. Every engine must print
the same values.
