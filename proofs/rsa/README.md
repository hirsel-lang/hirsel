# RSA signing arithmetic

Run the `lean` job's check from the repository root.

```sh
lake +"$(cat tools/lean/lean-toolchain)" -d proofs/rsa build --no-cache --wfail
```

[The root module](Rsa.lean) imports the proofs and runs the
[CheckedIR axiom audit](../checked-ir/CheckedIR/AxiomAudit.lean). It allows
only `propext`, `Quot.sound` and `Classical.choice`. The project uses Lean's
standard library and the existing audit. It has no Mathlib dependency.

## Result

[`Rsa.signer`](Rsa/Signer.lean) models
[rsa_private](../../runtime/hirsel-direct-shells/bare/rsa_sign.hirsel)
on a message representative `a < p*q`. For either kernel schedule it returns
`some (a^d mod (p*q))` unless one of the following holds, when it returns
`none`.

- The draw for p is zero modulo p and the input is nonzero modulo p.
- The draw for q is zero modulo q and the input is nonzero modulo q.

This covers both draws being zero. If the input is zero in a half, zero
is the correct result there. The code checks the full public operation
before copying bytes to the caller. The model represents refusal as `none`.

## Arithmetic and assumptions

1. [Words](Rsa/Words.lean) uses little-endian arrays represented by their
   natural value and limb count. `plusWord` and `minusWord` prove the literal
   high-bit formulas for all 64-bit inputs with incoming bit 0 or 1.
   Complement is XOR with all ones. `plusChain` and `minusChain` give exact
   equalities with the final bit. The second operand is the masked value.
   [`mask`](Rsa/Kernel.lean) proves the zero and all-ones choices.
   `chainBound`, `addReduced`, `subReduced` and `finishReduced` include wrap,
   borrow and the conditional restoration of the modulus. Addition and
   subtraction take two reduced inputs.

2. [Field](Rsa/Field.lean), [Kernel](Rsa/Kernel.lean) and
   [Montgomery](Rsa/Montgomery.lean) follow opcode 5 in
   [field_emit.hirsel](../../compiler/hirsel-source/field_emit.hirsel).
   Write B = 2^64 and R = B^n for n limbs. The modulus m is odd and
   1 < m < R. `negativeNewton` and `inverseWord` check the five wrapping
   updates. `kernels` relates the word rows to the common recurrence.
   `x86_field_mul` builds the product in scratch and cancels one word at
   a time. `arm_field_mul` adds one product row before each cancellation.
   `column`, `rowEnd`, `topCarry`, `armStep`, `x86Step` and `scratch`
   bound the double word, row carry and retained high bit. The optimized
   x86 square is modeled by its mathematical product.

   `rawExact` gives R*u = a*b + m*k with 0 ≤ k < R. One mathematical
   subtraction suffices exactly when a*b + m*k < 2*m*R (`oneSubtraction`).
   The simpler sufficient bound a*b < m*R gives `reduced`. In particular
   `mulSpec` permits **any a < R when b < m**. The result z is below m
   and R*z ≡ a*b modulo m. `radixUnit` proves that this determines z.
   `oneExact` returns the ordinary one. `constantExact` starts with
   2^below < m, doubles to R*2^odd, then squares k times for
   odd*2^k = 64*n. `reduceWide` and `wideExact` encode both halves of
   any input below R².

   [Calls](Rsa/Calls.lean) and [Program](Rsa/Program.lean) discharge the
   multiplication bounds for the signing path and successful key checks.

   | Source calls | Operand justification |
   | --- | --- |
   | rsa_product | Zero-extended half-width operands. `productInverse`, `productBounds` and `fullProduct` justify inverse 1 and exact multiplication modulo R²−1. |
   | rsa_exponent | `exponentCalls` handles both full-width rows times one. The second row excludes the separate spill. The accepted shift is at most 63 and the odd part exceeds one. |
   | rsa_load | `checkInverse` uses q < R and qInv < p. It compares with the product of two ones. |
   | rsa_reduce, rsa_constant, rsa_one | `convert` takes any limb array times reduced R². Subsequent operands are reduced by `encSmall`, `encoded` and `squared`. |
   | rsa_power, rsa_half | `table`, `executeExact`, `powerExact` and `halfExact` preserve Montgomery encoding through table construction, products and repeated squares. |
   | rsa_private | `decode`, `encodedSub`, `recombineExact`, `candidateExact` and `publicExact` cover conversion of the q result modulo p, multiplication by qInv, the final product and the public check. |

3. [Private](Rsa/Private.lean) proves `crt` and `unique` for Garner's
   recombination. It reduces the q residue modulo p before subtraction,
   so neither prime order is assumed. The coefficient i satisfies
   q*i ≡ 1 modulo p and i < p. `recombineExact` also proves zero final carry.

4. `blinded` proves (a*b^e)^(x−1)*a*b^(e−1) ≡ a^x for nonzero b modulo
   the prime, including a = 0. Here x is dP or dQ and e*x ≡ 1 modulo
   prime−1. `zeroDraw`, `zeroBaseIff`, `refuseZero` and `sign` handle
   the remaining cases. `textbook` proves the separate identity using a
   supplied inverse. The signer uses the first formula.

5. `verified` needs only a value below p*q, equality of its public power
   modulo p*q with the input, e > 1, prime factors, the inverse relation,
   and e*d ≡ 1 modulo both p−1 and q−1. [Residues](Rsa/Residues.lean)
   expresses primality by p > 2 and invertibility of every nonzero
   residue. It proves `fermat` by permuting those residues. Primality
   is a key assumption. The loader does not establish it.

## Draw count and sizes

[Draws](Rsa/Draws.lean) counts multiples of p **including zero** in
[0,S), where S = 2^(16*halfBytes). `countZeros` proves the count is
1 + floor((S−1)/p). `componentLimit` translates the component byte cap
and excess-bit check. For a modulus of L bits, each factor is below
2^ceil(L/2), while their product is at least 2^(L−1). Hence each factor
exceeds 2^(floor(L/2)−1). `rates` and `supported` cover every accepted L
from 2048 to 4096. `parameters` checks both constant seeds and all three
fields for each layout.

| L | Limbs per half / full | Half bytes | Per-draw upper bound | Either draw, union bound |
| --- | --- | --- | --- | --- |
| 2048 | 16 / 32 | 128 | 2^−1023 | 2^−1022 |
| 3072 | 24 / 48 | 192 | 2^−1535 | 2^−1534 |
| 4096 | 32 / 64 | 256 | 2^−2047 | 2^−2046 |

`layout2048`, `layout3072`, `layout4096` and the matching `rates` theorems
instantiate the widths and integer bounds. Turning a count into a
probability assumes each successful draw is uniform over its full buffer.
The union bound adds the two probabilities without assuming independence.
An entropy failure stops before the modeled arithmetic.

## Executable boundary

This is a hand-written arithmetic model. It assumes correct buffer sizes,
little-endian loads and stores, aliasing as specified by the source, exact
word semantics, and correct construction and decoding of field commands.
A program is a sequence of table indices and square counts. We assume
the decoded public and private programs represent e−1, dP−1 and dQ−1.
`oddExponent` and `trim` justify clearing the low bit. The model takes
the numerical key checks and public bit length as hypotheses. It does
not verify DER parsing, the implementation of the exponent consistency
test, rejected keys, byte encoding, compiler lowering, machine code,
the physical comparison or wiping. It makes no claim about timing,
entropy quality, fault resistance or production security. The external
cryptographic audit remains open.

[Replay](Rsa/Replay.lean) checks agreement of the two models and the
[expected words](../../runtime/hirsel-direct-shells/tests/rsa_words.inc).
The [native probe](../../runtime/hirsel-direct-shells/tests/rsa_words.hirsel)
is appended to a test-only compilation of the capabilities unit. It checks
carry and borrow chains, all-ones limbs, both sides of the modulus boundary,
constant generation, an unreduced operand and double-width reduction.
The native dispatch harness runs it separately from the Lean job.

After building the [native launcher and driver](../../runtime/hirsel-native-tests/README.md)
and putting rt-build in the same directory, run the focused replay from
the repository root.

```sh
d=target/runtime-laws
"$d/launch" "$d/driver" "$d" components "$d" "$PWD/$d/rt-build" x86_64
"$d/launch" "$d/driver" "$d" rsa-words x86_64
```

Use a separate directory and replace x86_64 with aarch64 for the cross
compiler and QEMU.
