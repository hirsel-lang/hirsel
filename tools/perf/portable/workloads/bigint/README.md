# Big integer arithmetic

This workload compares the public `hirsel.ai/bigint` package at commit `7d0e36d7c11076c30e03f74c4b4e95e40677bb01` with libtommath v1.3.0 at commit `95d80fd8229d05dd6cb4ec88bc8d4f5377ff00ef`. The package archive is pinned by SHA-256 in `hirsel/hirsel.hdata` and is built from that commit. The native peer uses `gcc -O3 -DNDEBUG -march=x86-64-v3`. The Hirsel program targets `x86-64-v3`, matching the native peer. Both run on one thread.

## Correctness

Setup runs both engines over the same 1,024 operand triples and compares the output byte for byte, outside any measurement. It also checks the output's SHA-256, which was computed from Python's integers.

- The triples come from SplitMix64 with seed `0x9e3779b9`. Operands have 0, 1, 2, 4, 8, 16, 32 or 64 limbs of 32 bits, and either sign.
- Their limbs are random, all ones or alternating bits, or the operand is one or a lone top limb.
- The modulus is one, two, a power of two or an odd prime.
- Each line holds the three inputs, the signed sum, difference, product, truncated quotient and remainder, the square, and the modular power of the magnitudes. A division by zero reads `refused`.
- Every number appears as its sign, its big-endian bytes and its little-endian limbs.

`mp_exptmod` answers 1 for a zero exponent modulo 1. The peer reduces that power once more, so that both engines give 0.

## Rows

A row is named by its operation and the bits of each operand. `div` divides twice as many bits by that many. `modexp` has a base, an exponent and an odd modulus of that size. `print` and `parse` convert to and from decimal.

Each engine first builds 16 operand sets, then runs the operation over them in turn and keeps the last result of each. After the loop it digests every byte of all 16 results, and both engines must report the same digest. The repetitions are high enough that starting up, building operands and digesting stay near 1 % of a row or below.

Both engines run the same schedule and store their results in the same way for `add`, `sub`, `mul` and `square`: into numbers they already hold. They differ in the other rows:

- libtommath writes `parse` and `print` into storage it already holds. Its `mp_div` and `mp_exptmod` allocate their own temporaries.
- The Hirsel package returns a new number or string from `div`, `modexp`, `parse` and `print`, so those rows include allocating and releasing each result.

The package documents value-dependent timing. This workload does not use secrets.
