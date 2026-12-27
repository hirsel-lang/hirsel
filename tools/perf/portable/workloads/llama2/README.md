# Llama 2 inference

Measures greedy text generation with a small Llama 2 decoder in Hirsel, in FP32 and in Q8, against
`run.c` and `runq.c` from [llama2.c at
350e04f](https://github.com/karpathy/llama2.c/tree/350e04fe35433e6d2941dce5a1f53308f87058eb). Both are
under `upstream/` as published, with their license. `peer.c` calls their checkpoint reader, tokenizer,
forward pass and sampler.

Run `bash hirsel-perf/run --rows llama2` in a Linux x86-64 bundle with GCC and GNU Make. Everything
runs on one thread. A unit is one token, and a sample generates 64 tokens 60 times.

## Input

`hirsel generate` writes the tokenizer, and checkpoints with weights from a seeded generator, so
nothing is downloaded. The model has two layers of width 128, four heads and 384 tokens. The rows use
the checkpoints with two key and value heads.

## Oracle

Setup runs both programs over 128 tokens, in FP32 and Q8, with two and with four key and value heads.
Their traces of all tokens and logits must be equal byte for byte. Each sample also compares a digest
of the tokens and logits.

## Reading the numbers

Equal logits need equal arithmetic. The C is built with `-O3 -march=x86-64-v3 -ffp-contract=off`, so
GCC may not fuse a product and a sum, and without `-ffast-math` it may not reorder a sum either.
`peer.c` also computes `expf`, `powf`, `sinf` and `cosf` in double precision and rounds, as the Hirsel
program does. A C build free of these rules could be faster and would not match.
