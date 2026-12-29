# BLAKE2b

Run `bash hirsel-perf/run --rows blake2b-hash` from a portable bundle. Five rows
time BLAKE2b (RFC 7693) of `hirsel.ai/public_crypto` against the Rust crate
[blake2b_simd 1.0.5](https://github.com/oconnor663/blake2_simd/tree/47714dc3c424e82213d7f2eb4a833e3843017be5).

| Row | One unit | Hirsel | Peer |
|---|---|---|---|
| `short-256` | message of 64 bytes | `blake2b.hash256` | `Params::hash`, 32 bytes |
| `short-512` | message of 64 bytes | `blake2b.hash512` | `Params::hash`, 64 bytes |
| `keyed-256` | message of 64 bytes, key of 32 | `start_keyed`, `update`, `finish` | `Params::key`, `to_state`, `update`, `finalize` |
| `sliced-512` | byte of a 4 KiB stream | one `update` for each slice of 37 to 251 bytes | one `State::update` for each slice |
| `long-512` | byte of a 1 MiB buffer | `blake2b.hash512` | `Params::hash`, 64 bytes |

Each row reads the same 16 MiB. All inputs are in memory before the window opens,
and the answers are hashed after it closes. A short message is one block of 128
bytes and a keyed one is two, because the key fills a block of its own. The work
is the same for every input of one length: neither side has a table lookup or a
branch that depends on the message or the key.

## Sources

[The package](package/public_crypto.hpkg) is `hirsel.ai/public_crypto` 0.1.0 from
[hirsel-lang/public_crypto at 59f6d23](https://github.com/hirsel-lang/public_crypto/tree/59f6d23ccfc553b6bd12bf75d9cdfcee2889726b),
with its dependency `hirsel.ai/encodings` 1.0.0. Its
[licence](package/LICENSE) and the [sources of its vectors](package/NOTICES.md)
are beside it.

[peer/crates](peer/crates) is a local Cargo registry with the published archives of
blake2b_simd 1.0.5, arrayvec 0.7.9 and constant_time_eq 0.4.2, each with its
licence. Nothing is downloaded. The driver uses SHA-256 from libcrypto to hash the
corpus and the answers, outside the window.

| Engine | Compression |
|---|---|
| `blake2b-simd-avx2` | the crate's AVX2 code. This is the peer to compare with. |
| `blake2b-simd-portable` | the crate's 64-bit scalar code, chosen with its public but undocumented `benchmarks::force_portable` |

Both run from one binary, built with `opt-level=3`, fat LTO, one codegen unit and
`-C target-cpu=x86-64-v3`. `perf` confirms which code runs: in `sliced-512` with
AVX2, 88% of the samples in the compression are on instructions with a 256-bit
register. In `long-512` with the portable code none are on a vector instruction.

There is no SSE4.1 row. For a single message the crate has only the AVX2 and the
portable code: its SSE4.1 file serves the functions that hash many messages at
once. Those functions, and BLAKE2bp, are not used here.

From the Hirsel checkout, on an x86-64-v3 Linux host, with `HIRSEL` set to the
compiler and `out` to an empty directory:

```bash
w=$PWD/tools/perf/portable/workloads/blake2b-hash
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --package-store core/vendor --grant Args --grant Clock --grant Stdout \
    --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
make -C "$out" -f "$w/Makefile" CPU=6 measure
```

`measure` needs a CPU with performance and efficiency cores, and `CPU` has to be a
performance core.

## Corpus and equality

SplitMix64 from `0x424c3242` makes about 128 MiB in memory: 262,144 messages of 0
to 128 bytes, 32,768 streams of 512 bytes to 8 KiB cut into slices of 37 to 251
bytes, buffers of 64 KiB, 256 KiB, 1 MiB and 16 MiB, and 65,536 messages of 0 to
128 bytes with keys of 16, 32 and 64 bytes. Both sides make it on their own, and
`check` compares all lengths and the SHA-256 of the data.

The peer first has to reproduce [published.txt](published.txt): the digest of `abc`
(RFC 7693, appendix A), the self-test over many widths and keys (appendix E), and
answers for messages of 0, 1, 127, 128, 129 and 255 bytes, with and without a key,
from `blake2-kat.json` of the BLAKE2 authors (BLAKE2/BLAKE2 `ed1974ea8343`).
The laws in [laws.hirsel](hirsel/laws.hirsel) hold Hirsel to the same answers, for
whole and sliced messages.

`make check` then compares, byte for byte, every digest of both sides.
[answers.sha256](answers.sha256) pins them.

Both sides accept digests of 1 to 64 bytes and keys of 0 to 64, and `check`
compares the verdict for every width and key length from 0 to 66. They differ in
how they refuse: Hirsel returns `Width` or `KeyLength`, and the crate panics. The
driver turns the panic into the same verdict.

## Readings

The [raw counts](measurements.tsv) come from a P-core of an i9-13900 on 2026-12-29.
The machine had a load of 8 to 15 on 32 threads, and the other thread of the core
stayed idle. The engines alternated over six passes, in reverse order on every
second one. The table has the medians, in user mode, per unit. All events ran for
the whole window on `cpu_core`, with `cpu_atom` not counted. The compiler was
`1af6fe6e6c1e`, the peer's rustc 1.99.0.

| Row | Instructions: Hirsel | AVX2 | portable | Cycles: Hirsel | AVX2 | portable | Hirsel to AVX2, cycles |
|---|---:|---:|---:|---:|---:|---:|---:|
| `short-256` | 1,610 | 886 | 1,984 | 502 | 443 | 507 | 1.13 |
| `short-512` | 1,622 | 886 | 1,984 | 512 | 449 | 515 | 1.14 |
| `keyed-256` | 3,416 | 1,752 | 3,958 | 1,056 | 807 | 970 | 1.31 |
| `sliced-512` | 12.81 | 6.88 | 15.54 | 4.16 | 3.44 | 4.14 | 1.21 |
| `long-512` | 9.57 | 5.41 | 12.91 | 3.38 | 3.17 | 3.49 | 1.07 |

Hirsel's cycles differ by at most 4% between passes.

## Causes

* **Fixed in the package:** the rounds were written out one after another and ran on
  two 128-bit registers for each row. They are now one loop of twelve turns, which
  the compiler puts on 256-bit registers. A turn takes 82 instructions. Before,
  `long-512` was at 1.28 times the crate's cycles and `sliced-512` at 1.54.
* **How the message words are picked:** the block is laid out twice, as `(w, 0)` and
  as `(0, w)`, and a pair of words is the sum of two loads. The compiler joins two
  halves only if both do the same operation, and a pick from two loaded vectors
  often differs between the halves. The vein `x64-avx2-picks-differ-by-half` holds
  that case. Laying the block out costs instructions the crate does not spend.
* **The places are read before the loads.** With each place read beside its load the
  compiler reuses one address register, and the loads no longer join. The vein
  `x64-avx2-place-register-reused` holds this.
* **Fixed in the package:** `copy_to_buf` ended with a loop over the last one to three
  bytes. It now copies every tail with overlapping words. `sliced-512`
  has 0.012 branch misses a byte, the crate 0.011.
* **Most of what is left:** one block of `long-512` takes 1,225 instructions against
  693 in the crate. The twelve turns are 984 of them, and the rest is mostly the
  layout of the block. `keyed-256` compresses two short blocks and also builds the
  state and copies the key and the message into the buffer.
