# BLAKE3 streaming

Run `bash hirsel-perf/run --rows blake3-streaming` in a Linux x86-64 bundle with GCC, GNU Make and
AVX2. Each row runs on one thread.

| Row | Timed |
| --- | --- |
| `whole-16m`, `whole-64k` | Hashing one input in one update |
| `chunks-4096`, `chunks-65` | Hashing one input in updates of that many bytes |
| `short-64` | Hashing 64 bytes |
| `xof-64k` | Writing 64 KiB of output from one finished hash |

A unit is one byte: hashed, or written in `xof-64k`. Making the input and startup are outside the
clock and the counters.

`hirsel/blake3.hirsel` is a copy of `core/programs/store/store_blake3.hirsel`, because a bundle
carries only `tools/perf` and the vendored packages. Copy it again when that file changes.

## Peer

The peer is the C implementation of
[BLAKE3](https://github.com/BLAKE3-team/BLAKE3/tree/df610ddc3b93841ffc59a87e3da659a15910eb46/c)
1.8.2, unmodified, under [CC0](third_party/blake3/LICENSE_CC0) or
[Apache 2.0](third_party/blake3/LICENSE_A2). It is built with GCC `-O3 -DNDEBUG -march=x86-64-v3`
and without AVX-512, so both engines use AVX2 at most.

## Oracle

Setup runs both engines in the mode `oracle` and compares every line. Ten input sizes from 0 to
16 MiB are each hashed whole, in seven fixed chunk sizes and in alternating chunks of 1 and 4,096
bytes. Each hash is read at the start and at six output offsets, then extended and read again.
