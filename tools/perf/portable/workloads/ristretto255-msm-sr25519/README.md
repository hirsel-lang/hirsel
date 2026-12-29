# Ristretto255 and sr25519

Run `bash hirsel-perf/run --rows ristretto255-msm-sr25519` from a portable bundle.
Nine rows time the Ristretto255 group of `hirsel.ai/public_crypto` against
[curve25519-dalek 4.2.0](https://github.com/dalek-cryptography/curve25519-dalek/tree/8016d6d9b9cdbaa681f24147e0b9377cc8cef934/curve25519-dalek),
and its sr25519 verification against
[schnorrkel 0.11.5](https://github.com/w3f/schnorrkel) on the same curve crate.
Dalek itself has no sr25519.

| Row | One unit | Hirsel | Peer | Peer's time |
|---|---|---|---|---|
| `decode-encode` | point | `ristretto255.decode`, `encode` | `decompress`, `compress` | constant |
| `mul-base` | product | `ristretto255.mul_base` | `vartime_double_scalar_mul_basepoint(0, identity, s)` | variable |
| `mul-base-ct` | product | `ristretto255.mul_base` | `RistrettoPoint::mul_base` | constant |
| `mul` | product | `ristretto255.mul` | `vartime_double_scalar_mul_basepoint(s, P, 0)` | variable |
| `mul-ct` | product | `ristretto255.mul` | `P * s` | constant |
| `msm-32`, `msm-128`, `msm-512` | point of a sum | `ristretto255.multiscalar_mul` | `vartime_multiscalar_mul` | variable |
| `verify` | signature | `sr25519.verify` | `PublicKey::from_bytes`, `Signature::from_bytes`, `verify_simple` | variable |

Every function of ours runs in variable time and takes public scalars and
points only. `mul-base`, `mul`, the sums and `verify` therefore meet a peer
function that makes the same promise. `mul-base-ct` and `mul-ct` set the same
Hirsel work against the peer functions that are safe for a secret scalar. Ours
are not a replacement for those. Dalek has no variable-time decoder or encoder,
so `decode-encode` compares our branching code with its constant-time code.

Dalek has no variable-time product of one point alone. The two rows that need
one pass a zero scalar for the other point. In `mul-base` Dalek still builds
the eight-entry table of the unused point, which Hirsel does not.

Points, scalars and signature bytes are loaded before the window. Results are
encoded and hashed after it, except in `decode-encode`. `verify` starts from
bytes on both sides.

## Sources

[The package](package/public_crypto.hpkg) is `hirsel.ai/public_crypto` 0.1.0 from
[hirsel-lang/public_crypto at e5f42d9db67](https://github.com/hirsel-lang/public_crypto/tree/e5f42d9db677179ffd45159a815d9d9acd6e10e6),
with its dependency `hirsel.ai/encodings` 1.0.0. Its
[licence](package/LICENSE) and the [sources of its vectors](package/NOTICES.md)
are beside it.

crates.io has withdrawn curve25519-dalek 4.2.0 because its Edwards
`hash_to_curve` was wrong
([changelog](https://github.com/dalek-cryptography/curve25519-dalek/blob/main/curve25519-dalek/CHANGELOG.md)).
Nothing here calls that function. Cargo still builds the version because
[Cargo.lock](peer/Cargo.lock) names it.

The lock names 35 crates besides the driver. Five of them (fiat-crypto, libc,
serde, serde_derive and syn 3) are not read by this build.
[peer/crates](peer/crates) is a Cargo registry with 28 of the other 30 as
unmodified archives, each with its licence. The Makefile downloads the last two
from `https://static.crates.io` and checks them against
[fetched.sha256](peer/fetched.sha256): schnorrkel, whose documentation prints an
example secret key, and getrandom_or_panic, whose archive has no licence file.
The first build therefore needs the network. Later builds use the checked copies
in `~/.cache/hirsel-bench-peers/ristretto255-msm-sr25519`, and Cargo always runs
with `--offline --locked`.

The Makefile builds the peer twice: `peer-simd` sets
`curve25519_dalek_backend="simd"` (AVX2) and `peer-serial` sets `"serial"`
(64-bit integer arithmetic). Hirsel's field arithmetic is of the second kind.

From the Hirsel checkout, on an x86-64-v3 Linux host, with `HIRSEL` set to the
compiler and `out` to an empty directory:

```bash
w=$PWD/tools/perf/portable/workloads/ristretto255-msm-sr25519
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
    --package-store core/vendor --grant Args --grant Clock --grant Stdout \
    --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
make -C "$out" -f "$w/Makefile" CPU=8 measure
```

## Corpus and equality

SplitMix64 from `0x52495354` seeds the peer's generator, which writes 4,096
blocks of 64 uniform bytes, 4,096 points, 2,048 scalars, 64 sums (16 each of 8,
32, 128 and 512 points), 1,024 signatures and 256 damaged inputs. The first
eight scalars, also used in one sum of each size, are 0, 1, 2, -1, 2^64 - 1 and
values around 2^128. Another sum of each size has a cancelling pair and the
identity. The signing keys are derived from the seed at run time and stay in
memory. schnorrkel signs, with the same SplitMix64 in place of the operating
system's generator so that every run writes the same bytes.
[corpus.sha256](corpus.sha256) pins the six files.

`make check` has both peer builds and Hirsel write the encoding of every mapped
block (`from_uniform_bytes`, which RFC 9496 defines and Dalek has under the same
name), every decoded point, both products of every scalar, every sum, and the
verdict on every signature and damaged input. It compares them byte for byte and
with [answers.sha256](answers.sha256). The peer also checks that its constant-
and variable-time functions agree. The sums of 8 points and the mapped blocks
are checked and not timed.

The 256 damaged inputs are all refused by both sides:

* **128 encodings.** All 19 from the modulus up, 13 with the unused top bit set,
  24 negated ones, 8 of a wrong length, and 64 that are canonical but encode no
  point.
* **128 signatures,** 16 of each kind: a changed bit in R, a changed bit in s,
  the schnorrkel marker cleared, s + l, a changed message bit, another context,
  another key, and a bad encoding in place of the key or R.

The [laws](hirsel/laws.hirsel) hold the vectors of RFC 9496, appendix A: the
multiples of the generator, the 29 bad encodings and the uniform-byte answers.

## Where the rules differ

Hirsel refuses the identity as a public key. schnorrkel's `from_bytes` accepts
it. No input here has it as a key. Hirsel decodes R and compares points, while
schnorrkel encodes its own result and compares bytes. Only canonical encodings
decode, so both accept the same signatures, at the cost of one decoding against
one encoding.

## Readings

These are **smoke** readings and support no claim about time. The
[raw counts](measurements.tsv) come from an i9-13900 P-core (CPU 8) on
2026-12-29, while the machine had a load of 4 to 5. Hirsel runs the same code in
`mul-base` and `mul-base-ct`, and its cycles in the first are 1.9 times those in
the second, so only the instructions can be compared from row to row. The
engines alternated over six passes. The table has the medians of passes 1 to 5,
in user mode, per unit: a point in the `msm` rows, an operation in the others.
All events ran for the whole window on `cpu_core`, with `cpu_atom` not counted.
The compiler was main at `ee5e65555f6`. The peers were built with rustc 1.99.0.

| Row | Instructions: Hirsel | AVX2 | Serial | Cycles: Hirsel | AVX2 | Serial |
|---|---:|---:|---:|---:|---:|---:|
| `decode-encode` | 91,037 | 70,679 | 70,676 | 28,284 | 27,495 | 27,521 |
| `mul-base` | 299,098 | 244,553 | 368,812 | 115,362 | 104,711 | 98,503 |
| `mul-base-ct` | 299,098 | 128,881 | 128,911 | 60,450 | 33,175 | 33,665 |
| `mul` | 546,388 | 260,033 | 400,653 | 110,038 | 94,478 | 123,653 |
| `mul-ct` | 546,388 | 285,782 | 462,198 | 137,500 | 98,499 | 185,536 |
| `msm-32` | 128,813 | 57,937 | 99,207 | 54,869 | 21,719 | 47,131 |
| `msm-128` | 119,342 | 53,172 | 92,255 | 27,911 | 20,046 | 26,999 |
| `msm-512` | 88,847 | 48,568 | 81,976 | 31,884 | 20,962 | 31,538 |
| `verify` | 580,020 | 380,485 | 536,369 | 236,319 | 171,162 | 218,970 |

## Causes

* **Field multiplication** is where most of the time goes. Dalek's AVX2 build
  works on four field elements at once. Its serial build does the same kind of
  arithmetic as Hirsel, so the rest is code shape:
  * `field25519/squares` loses the carry flag in the first row of its cross
    products. The compiler leaves the blocks of that row apart and moves each
    carry through `cmp` and `setb`. One squaring takes 145 instructions. With
    `38c3c7e070d` it took 122, and `decode-encode`, which squares about 500 times
    per point, took 82,953 instead of 91,037. The open vein
    [x64-carry-row-split-in-blocks](../../../mine/veins/x64-carry-row-split-in-blocks/)
    isolates it.
  * `field25519/mul` keeps its carries. It has 194 instructions, and had 263 with
    `38c3c7e070d`, so every row but `decode-encode` takes fewer than before. 117
    of the 194 are `mov`, because each `mulx` copies its operands
    ([x64-v3-mul-add-row](../../../mine/veins/x64-v3-mul-add-row/)).
* **`mul-base-ct`** compares different tables. Dalek adds from 32 tables of
  eight affine points and doubles four times. Hirsel has two tables of 32
  points and doubles 129 times. A table of Dalek's size is several hundred lines
  of constants, and was left alone.
* **Point operations** return their record as four 8-byte stores that the caller
  copies with 16-byte loads, which wait for the stores
  ([view-return-split-stores](../../../mine/veins/view-return-split-stores/)).
* **Fixed in the package:** a run of squarings copied its field element through
  memory on every turn. It now stays in locals. With one compiler
  (`06c062bbe28`), `decode-encode` went from 108,620 to 78,095 instructions and
  `verify` from 587,485 to 536,696.
