# Keccak and SHA-3

Run `bash hirsel-perf/run --rows keccak-sha3` from a portable bundle. Seven rows
time the Keccak permutation and sponge of `hirsel.ai/public_crypto` against the
C code of [XKCP](https://github.com/XKCP/XKCP/tree/79847d2922fff4470ca640dfa9de4fd9ea8be43a),
which the designers of Keccak maintain.

| Row | One unit | Hirsel | Peer |
|---|---|---|---|
| `permute` | call | `keccak.permute` | `KeccakP1600_Permute_24rounds` |
| `short-sha3-256` | message | `keccak.start`, `update`, `finish` | `Keccak_HashInitialize_SHA3_256`, `Keccak_HashUpdate`, `Keccak_HashFinal` |
| `short-keccak-256` | message | `keccak.keccak256` | the same three calls with suffix `0x01` |
| `short-sha3-256-core` | message | `sha3.hash256` of core | `SHA3_256` |
| `sliced-sha3-256` | byte | one `update` for each slice | one `Keccak_HashUpdate` for each slice |
| `long-sha3-256`, `long-sha3-512` | byte | one `update` | one `Keccak_HashUpdate` |

The library has no one-shot SHA-3. `short-sha3-256-core` runs `core/core/sha3.hirsel`,
not the library, and is the only row that does.

`permute` chains 262,144 calls on one state that starts as zero. The other rows
start from a new sponge for each message. All inputs are in memory before the
window opens, and the answers are hashed after it closes. The work is the same
for every input of one length: neither side has a table lookup or a branch that
depends on the data.

## Sources

[The package](package/public_crypto.hpkg) is `hirsel.ai/public_crypto` 0.1.0 from
[hirsel-lang/public_crypto at bfbaab264020](https://github.com/hirsel-lang/public_crypto/tree/bfbaab264020e10c38774e51e8e5569288ff1ce5),
with its dependency `hirsel.ai/encodings` 1.0.0. Its
[licence](package/LICENSE) and the [sources of its vectors](package/NOTICES.md)
are beside it.

[peer/xkcp](peer/xkcp) has the files of XKCP that the two builds need, unchanged
and each with its own notice. Only the two `config.h` files are written here.
[LICENSE](peer/xkcp/LICENSE) has the terms: CC0 for most files, and the licences
of `brg_endian.h` and of the AVX2 assembly.

| Engine | Permutation |
|---|---|
| `xkcp-plain64` | `KeccakP-1600-opt64.c`: 64-bit C, all 24 rounds unrolled, no lane complementing, no `shld`. These are the settings of XKCP's own `K1600-plain-64bits-ua`. |
| `xkcp-avx2` | `KeccakP-1600-AVX2.s`: the CRYPTOGAMS assembly of XKCP's `K1600-AVX2`. |

`xkcp-plain64` does the same kind of arithmetic as Hirsel and is the peer to
compare with. `xkcp-avx2` shows what 256-bit registers gain. Both are built with
`clang -std=c11 -O3 -march=x86-64-v3 -flto`. The driver uses SHA-256 from
libcrypto to hash the corpus and the answers, outside the window. Nothing is
downloaded.

From the Hirsel checkout, on an x86-64-v3 Linux host, with `HIRSEL` set to the
compiler and `out` to an empty directory:

```bash
w=$PWD/tools/perf/portable/workloads/keccak-sha3
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --package-store core/vendor --grant Args --grant Clock --grant Stdout \
    --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
make -C "$out" -f "$w/Makefile" CPU=6 measure
```

## Corpus and equality

SplitMix64 from `0x4b45434b` writes 65,536 messages of 0 to 256 bytes, 256
streams of 4 to 64 KiB cut into slices of 29 to 1,021 bytes, 1,024 states and a
buffer of 64 MiB. The first state is all zeros and the second all ones. Hirsel
makes the 64 MiB buffer in memory from the same seed, and `check` compares it
with the peer's file. [corpus.sha256](corpus.sha256) pins the four files.

The peer first has to reproduce [published.txt](published.txt): both SHA-3 and
both Keccak digests of messages of 0, 1, 71, 72, 135 and 136 bytes, which lie on
either side of the two block sizes. The Keccak answers, with suffix `0x01`, are from
`ShortMsgKAT_256.txt` and `ShortMsgKAT_512.txt` in the designers' `KeccakKAT-3.zip`
(<https://keccak.team/obsolete/KeccakKAT-3.zip>). The SHA-3 answers, with suffix
`0x06`, are from `ShortMsgKAT_SHA3-256.txt` and `ShortMsgKAT_SHA3-512.txt` in
XKCP's `tests/TestVectors`.

`make check` then compares, byte for byte, what Hirsel and both peer builds
write: all 200 bytes of each permuted state, the four digests of each short
message, the one-shot digests, the digests of each stream and those of the long
buffer. [answers.sha256](answers.sha256) pins them.

The laws in [laws.hirsel](hirsel/laws.hirsel) hold the published permutation of
the zero state and of its result (`KeccakF-1600-IntermediateValues.txt` of
XKCP), and the digests of `published.txt` for whole and sliced messages.

## Readings

These are **smoke** readings and support no claim about time. The
[raw counts](measurements.tsv) come from an i9-13900 P-core on 2026-12-29 while
the machine had a load of 38 to 67 on 32 threads and the core was shared. The
cycles of one engine in one row differ by a factor of up to 1.9 between passes. The engines alternated
over six passes, in reverse order on every second one. The table has the
medians, in user mode, per unit. All events ran for the whole window on
`cpu_core`, with `cpu_atom` not counted. The compiler was main at
`30c42f5e447`, which contains `c987ede2e92`, `34ce586d276`, `5c24fc10537` and
`6a86ed3132b`. The peers were built with clang 21.1.8.

| Row | Instructions: Hirsel | plain64 | AVX2 | Cycles: Hirsel | plain64 | AVX2 |
|---|---:|---:|---:|---:|---:|---:|
| `permute` | 4,938 | 4,568 | 2,621 | 1,522 | 1,611 | 1,313 |
| `short-sha3-256` | 7,948 | 7,074 | 4,239 | 2,655 | 2,861 | 2,151 |
| `short-keccak-256` | 8,215 | 7,074 | 4,239 | 2,729 | 2,836 | 2,171 |
| `short-sha3-256-core` | 8,056 | 6,951 | 4,124 | 2,601 | 2,821 | 2,098 |
| `sliced-sha3-256` | 38.39 | 34.67 | 19.99 | 12.61 | 13.07 | 10.05 |
| `long-sha3-256` | 37.40 | 33.42 | 19.32 | 11.98 | 12.14 | 9.69 |
| `long-sha3-512` | 69.86 | 62.94 | 37.54 | 22.00 | 21.94 | 18.57 |

## Causes

* **Fixed in the package:** the permutation computed all 25 rotated words before
  it combined the first, so most of them went to the stack, and each round ended
  by moving 25 results back to their places. It now rotates and combines five
  words at a time, and the second round of a turn writes straight into the words
  that the next turn reads. With one compiler, a call went from 6,159 to 4,938
  instructions and `long-sha3-256` from 46.4 to 37.4 instructions a byte. On an
  otherwise busy Ryzen 9 5950X the cycles of `long-sha3-256` fell by 24%.
* **Fixed in the compiler:** `6a86ed3132b` made `~x & y` one `andn`. All 50
  complements of the two rounds now use it.
* **What is left of `permute`:** 370 instructions a call. XKCP unrolls all 24
  rounds and so has no loop. A Hirsel build with 24 unrolled rounds needs 4,877
  instructions for 1,500 more lines of source, and one with four rounds a turn
  needs 6,586, because more words go to the stack.
* **Around the permutation:** XKCP keeps the state in registers and locals from
  one block to the next. Hirsel writes the 25 words back after each block and
  reads them again, about 170 instructions a block in `long-sha3-256`.
  `finish` works on a copy of the sponge, and `keccak256` copies its 32 bytes
  one at a time.
* **AVX2** nearly halves the instructions but saves only about a fifth of the cycles.
