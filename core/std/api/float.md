# Float

[API overview](../API.md). [Operations and contracts](../float.hirsel).

This module extends core's float conversions with decimal parsing, formatting
and numeric helpers. Parsing at each width rounds directly to that width.
The decimal parser uses an exact fast path, Eisel-Lemire multiplication and a
bounded stack decimal fallback, with no allocation. The source gives the grammar,
range errors and formatting rules for each operation. Parsers, predicates,
shortest digit extraction and numeric functions declare `noalloc`.

float's push_fixed64 builds its digits as Bytes
and passes them through `string.from_utf8`, revalidating about 20 ASCII bytes per number that
it wrote itself. That revalidation stays in std (no core entry point) until it shows in a
profile.

`push_json_f64` uses the same shortest round-trip digits as `push_f64`.
It spells them as serde_json does, with a fractional zero for finite
integers in decimal form, signed exponents in scientific form, and `null`
for nonfinite values. `std.json.write_f64` uses this formatter.

`shortest32` returns the coefficient and exponent of the shortest round-trip
decimal. The binary32 width bounds the cost of its integer products and
digit removal. It allocates nothing.

## Circular functions, roots and angles

`sin`, `cos` and `tan` take radians. `sin_cos` returns sine first and
both words match the separate calls. `asin`, `acos`, `atan` and
`atan2(y,x)` return principal angles in radians. Each finite result,
including each component of the pair, is within one ulp of the mathematical
value. The same bound applies to `cbrt`, `hypot`, `to_radians` and
`to_degrees`. Here one ulp is the spacing at the exact magnitude, floored
at the minimum subnormal. The unsuffixed operations use binary64. Their
`_f32` counterparts take binary32 operands and return binary32 results.

- Odd unary operations preserve signed zero. Cosine returns one there.
  Infinite direct trig arguments give canonical NaN. Arcsine and arccosine
  accept the closed interval [−1,1] and return canonical NaN outside it.
  Arcsine returns signed π/2 at the endpoints. Arccosine returns +0 at +1,
  π at −1 and π/2 at either zero. Arctangent returns signed π/2 at infinity.
- The sign of `atan2(y,x)` follows y. At either zero y its magnitude is
  zero for positive-sign x and π for negative-sign x, including −0.
  A nonzero y on the vertical axis gives π/2 in magnitude. Infinite x with
  finite y gives zero or π in magnitude according to the sign of x. Infinite
  y with finite x gives π/2 in magnitude. Two infinite operands give π/4
  or 3π/4 in magnitude according to the sign of x. Either NaN gives NaN.
  These special angles use the nearest value at the result width.
- Cube root preserves signed infinities and returns representable cube
  roots of perfect cubes exactly. Hypotenuse returns +∞ if either operand
  is infinite, including when the other is NaN. Otherwise a NaN gives
  canonical NaN. A zero leg gives the magnitude of the other leg.
- Angle conversion uses the mathematical factors π/180 and 180/π. Both
  conversions preserve signed zero and infinities. Overflow and rounding
  to zero follow the destination format.

### Full-range reduction

The binary64 functions reduce in steps. Small inputs go straight to the kernel.
Near the first four quadrants the reducer subtracts split multiples of π/2.
The libm medium reducer takes a second or third split when cancellation
costs more than 16 or 49 exponent bits. Its three splits supply about 85,
118 and 151 bits, respectively. High-word shortcuts at quadrant midpoints
can select either adjacent quadrant, whose identity is valid on both sides.
The resulting kernel argument has magnitude below 0.7854.

For larger binary64 arguments write |x| = m·2^(e−52), with m a 53-bit
integer. An exact 21-limb product of m and floor(2^1280·2/π) gives the
quadrant and 159 fraction bits at binary point 1332−e. For e from 20 to
1023 this point lies between 309 and 1312. The low 159 bits requested and
the two quadrant bits therefore lie inside the product. The omitted table
tail changes 2|x|/π by less than 2^−256. Complementing the retained
fraction above one half gives the negative remainder with truncation
error at most 2^−159. Multiplication by the split π/2 retains the
product-rounding residual with fused multiply-add.

The offline reduction check encloses the table constant with directed
MPFR. For each binary exponent from −1 through 1023 it uses the last
continued-fraction convergent with denominator at most 2^53−1. Best
approximation of the second kind bounds the distance of 4|x|/π to an
integer for **every** significand in that binade. After subtracting the
table uncertainty the smallest lower bound exceeds 2^−62. Thus truncation
cannot change the large-argument quadrant or the side of a tangent pole.
The absolute truncation error is below 2^−95 relative to even the smallest
nonzero reduced fraction. [Reduction check](../tests/vectors/float/reduction_bound.py)

### Kernel accuracy

Binary32 `sin`, `cos` and `tan` widen x exactly. Below 2²⁸ they subtract the
nearest multiple k of π/2 in two fused steps. The second step uses the low word
of π/2. Short polynomials give both the sine and the cosine of the remainder,
and the low bits of k select between them without a branch. Larger inputs use
the binary64 functions. Binary32 `cbrt` starts from a linear
function of the exponent and leading fraction bits, and refines it twice.

Sine and cosine retain the binary64 libm polynomials and evaluation order.
On the full reduced interval |x| ≤ 0.7854 the polynomial errors are
below 1.09·2^−58 for sine divided by its argument and 0.29·2^−58 for
cosine. Sine evaluates the correction to its linear term, cosine restores
the low part of 1−x²/2, and both include the reduction tail before
their final rounding. Tangent evaluates sine through degree 15 and cosine
through degree 14 with polynomials fitted to π/4. They are within 2^−68 of
sin(x)/x and 2^−64 of cos(x) there. It retains the square and cubic rounding
residuals and divides the two-part values in the order selected by the
quadrant. One reciprocal gives the quotient, and the fused remainder corrects
it. This also avoids an intermediate rounded tangent at a pole.

Arcsine uses its positive Taylor series through degree 57 on |s| ≤ 1/2.
Successive omitted terms have ratio below 1/4, so the tail is at most
4/3 times its first term. The half-angle identity maps the endpoint region
to that interval. Fused subtraction recovers the square-root residual,
and the π/2 reconstruction carries its low part. Arccosine uses twice the
half-angle directly near +1. Arctangent uses its alternating series on
|q| ≤ 1/2 with truncation at most |q|^67/67. For ratios above one half it
subtracts the diagonal first. A fused quotient residual and split quadrant
constants carry the small angle through reconstruction. At exponent gaps
above 60 the cubic correction to the small ratio is below 2^−118 of it.

The offline error calculation subtracts exact Taylor coefficients from the
stored sine and cosine polynomials, translates the difference to the
center of each interval, and bounds the omitted Taylor terms. It propagates
binary64 rounding through the actual products, sums, fused operations
and reconstruction using magnitude bounds. This gives pre-rounding errors
below 0.311 ulp for sine, 0.429 for cosine, 0.285 for
the arcsine/arccosine kernels and 0.401 for the arctangent kernels. Each
has room for the final half-ulp rounding. Tangent was compared with a
binary128 reference instead, and its largest error was 0.63 ulp. For a tiny unreduced argument,
the odd function's first nonlinear term is already below half an ulp.

Cube root scales the argument to [1/2,4). Its first Newton estimate is
(2+z)/3, with relative error below 0.26. Each exact step reduces
that error to at most its square. After six steps a fused cubic residual supplies the last
correction at working precision, including for perfect cubes. On this
scaled interval its two fused products retain both rounding residuals of
r³. The error in the correction is of order 2^−106 relative to r. For binary32 hypotenuse both squares are exact in binary64, even at
the extremes. Only the sum, square root and final conversion need rounding.
Binary64 hypotenuse corrects the square root with the residual of the sum
of squares. When the larger magnitude is in [2^−400,2^400) and the exponent
gap is at most 28, the products and their nonzero residuals stay normal.
Outside that range it scales the larger magnitude into [1/2,1) before
forming squares. The
subtraction of the rounded major square from the rounded root square
is exact by Sterbenz when their ratio is at most two. Just above two
the subtraction error is at most half an ulp of their difference. Dividing
it by twice the root contributes at most about a quarter unit roundoff
relative to the result. When
the exponents differ by more than 28, the smaller leg changes the length
by less than 2^−57 of the larger. At the overflow boundary an integer
comparison of the exact squares distinguishes maximum finite from infinity.
The angle factors each have a high and a low word. A single fused operation
rounds the principal product plus the low-word correction.

[Oracle, outputs and corpus coverage](../tests/vectors/float/README.md#circular-functions-roots-and-angles)

## Natural logarithms and powers

`ln(x: f64) -> f64` returns the natural logarithm of a positive finite
input, including a subnormal, within 0.501 ulp. It returns +0 for 1,
−∞ for either signed zero, +∞ for +∞, and canonical NaN for a negative
input or NaN.

`pow(x: f64, y: f64) -> f64` returns x raised to y. For finite results
its error is at most 0.55 ulp. Overflow yields infinity. Both bounds
use the binary64 spacing at
the exact result's magnitude, with spacing 2⁻¹⁰⁷⁴ in the subnormal range.

The special cases follow IEEE 754 `pow` and C Annex F, in this order.

| Condition | Result |
|---|---|
| y is either zero, or x is +1 | +1, including when the other operand is NaN |
| Either operand is NaN | Canonical NaN |
| y is infinite and \|x\| = 1 | +1 |
| y is +∞ | +0 for \|x\| < 1, +∞ for \|x\| > 1 |
| y is −∞ | +∞ for \|x\| < 1, +0 for \|x\| > 1 |
| x is either zero | Zero for positive y, infinity for negative y |
| x is either infinity | Infinity for positive y, zero for negative y |
| x is negative and y is nonintegral | Canonical NaN |

For finite nonzero y, a negative base gives a negative numeric result
exactly when y is an odd integer. This sign rule includes signed zero and
infinity, including results from underflow and overflow. Subnormal operands
and results follow the same rules as other binary64 values.

## Exponentials, logarithms and hyperbolic functions

The unsuffixed functions return binary64. Their `_f32` counterparts return
binary32. Error is measured in ulps at the magnitude of the exact result,
with a minimum spacing of one destination subnormal. The evaluator,
Cranelift and LLVM return the same bits.

| Operations | Binary32 maximum error | Binary64 maximum error |
|---|---|---|
| `exp` | 1 ulp | 0.511 ulp |
| `ln` | 1 ulp | 0.501 ulp |
| `pow`, `powi` | 1 ulp | 0.55 ulp |
| `exp2`, `expm1`, `log2`, `log10`, `log1p` | 1 ulp | 1 ulp |
| `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh` | 1 ulp | 1 ulp |

`exp2(n)` gives the exact power of two whenever it is representable.
`exp` and `exp2` return one at either zero and positive zero at negative
infinity. Both return positive infinity at positive infinity. `expm1(x)`
computes exp(x) − 1, preserves signed zero, and returns −1 or +∞ at the
respective infinities.

`log2` and `log10` follow the domain and special values of `ln`.
`log2` of a positive power of two is its exact exponent, including for
subnormals. `log1p(x)` computes ln(1+x), retains signed zero, returns −∞
at −1, and returns canonical NaN below −1. `log(x, base)` divides the two
width-specific natural logarithms using SEM-2 division. A nonfinite base,
a nonpositive base or a base of one gives canonical NaN. The contract for
`log` specifies the bits of that composition.

`pow_f32` follows the special-case precedence above. `powi(x, n: i32)`
and `powi_f32` use the exact signed integer exponent, including its parity
above 2²⁴ and at i32 MIN.

The odd hyperbolic functions preserve signed zero. `sinh` and `asinh`
preserve signed infinities. `tanh` maps the infinities to signed one.
`cosh` gives one at either zero and +∞ at either infinity. `acosh(1)`
is +0, `acosh(+∞)` is +∞, and arguments below one give canonical NaN.
`atanh` returns signed infinity at ±1 and canonical NaN outside [−1,1].
NaN inputs produce canonical NaN under the power precedence above.

The binary32 functions widen their input exactly and evaluate one path of
binary64 arithmetic without tables. `exp`, `expm1`, `sinh`, `cosh` and `tanh`
subtract the nearest multiple k of ln 2, and `exp2` and `pow` the nearest
integer k. They evaluate a short polynomial of the rest, at most ln(2)/2 or
1/2 in magnitude, and scale it by 2^k. The hyperbolic functions
form 2^(k−1) ± 2^(−k−1) exactly and combine them with the sinh and cosh of the
rest, so nothing cancels near zero. The logarithms split x = 2^k·z with z in
[√½, √2) and evaluate 2·atanh((z − 1)/(z + 1)), which is exact for one and
keeps the relative error small beside it. `log1p` recovers z − 1 from x before
rounding 1 + x can lose it. `atanh` applies the same series to the quotient
of (1 + x)/(1 − x) and a power of two. Below magnitude 2⁻¹³, the cubic
correction to `asinh` is smaller than half a binary32 ulp.

Binary64 `log2` uses the 128 intervals of the power logarithm. Each supplies
a reciprocal and a two-part logarithm. The high part adds exactly to every
binary exponent, including those of subnormals. The product of the reduced
input and the reciprocal minus one is exact in a fused operation and below
0.006 in magnitude. A degree-seven polynomial gives its logarithm.

Binary64 `log1p`, `asinh` and `acosh` keep the leading terms of the logarithm
and their rounding remainders separately. Only the smaller terms need the
quotient in the atanh series. For magnitudes below one, `sinh` and `cosh`
use their Taylor series directly. Larger inputs use the reduction by ln 2.
Against a binary128 reference over at least two million inputs each, the
largest measured errors were below 0.51 ulp for `log2`, 0.53 for `sinh`,
0.58 for `cosh` and 0.56 for `log1p`, `asinh` and `acosh`. The table-free
`expm1` and `tanh` measured below 0.60 and 0.58 ulp respectively.
`exp`, `exp2`, `ln`, `log10`, `pow` and `atanh` use tables.

The unary binary32 functions above, and `sin`, `cos`, `tan` and `cbrt`, were
compared for every binary32 input with a reference of at least binary64
precision (the circular functions for |x| < 2²⁸, above which they use the
binary64 functions). Their largest error was 0.5002 ulp. `pow_f32` measured
0.50003 ulp over 2³⁰ pairs.

The corpus publishes row counts and worst measured inputs at each width.
[Float contract vectors](../tests/vectors/float/README.md#exponentials-logarithms-and-hyperbolic-functions)

## Exact scalar operations

The unsuffixed math names take f64 and return f64 where the result is a float.
The corresponding `_f32` names take and return f32. All use the rules for
NaN, signed zero and rounding in [SEM-2](../../../docs/spec/semantics.md#sem-2-floats).
Core's `sqrt`, `mul_add`, comparisons, rounding and bit conversions already
accept both widths. `mul_add` rounds the exact product plus the addend once.

- `classify` gives `Zero`, `Subnormal`, `Normal`, `Infinite` or `Nan` at
  the input width. `is_nan`, `is_infinite`, `is_finite`, `is_normal`
  and `is_subnormal` read that encoding. `is_sign_positive` and
  `is_sign_negative` also distinguish the zeros. Canonical NaN is sign-positive.
- `copysign(x, sign)` combines the magnitude of x with the sign bit of
  sign. A NaN magnitude stays canonical. `signum` returns signed 1,
  including for zero and infinity, and canonical NaN for NaN.
- `min` and `max` choose the numeric operand when exactly one operand is
  NaN. They choose −0 for `min` and +0 for `max` when the zeros differ.
  `clamp(x, lo, hi)` returns x on equality or when x is NaN. NaN or
  inverted bounds fail with `Fail` before choosing a result.
- `next_up` and `next_down` step one representable value in numeric order.
  Both zeros step directly to the signed minimum subnormal in the chosen
  direction. Inward steps from infinity reach the signed largest finite
  magnitude and outward steps stay at infinity. `nextafter(x, toward)`
  returns toward on equality, including its zero sign.
- `frexp` returns the signed mantissa in the magnitude range [0.5, 1)
  followed by the exponent as i32. For zero, infinity or NaN it returns
  (input, 0). `ilogb` gives `Some` of the floor of log₂(abs(x)) for finite
  nonzero x, including −149 and −1074 for the minimum subnormals.
  Otherwise it gives `None`. `ldexp(x, n: i32)` rounds x × 2ⁿ once,
  including at subnormal ties, and passes zero, infinity and NaN through.
- `fract(x)` is x − trunc(x), with +0 for finite integral x and NaN
  for infinity. `modf` returns (fractional part, integral part) with the
  input sign on both. It returns signed zero and signed infinity for
  infinite x and two canonical NaNs for NaN.
- `fmod(x, y)` uses the exact truncating quotient and returns the
  remainder with x's sign, including a zero remainder. A finite dividend
  with an infinite divisor gives x. A zero divisor, infinite dividend or
  NaN operand gives canonical NaN.
- `div_euclid(x, y)` takes the floor of the exact quotient for positive y
  and the ceiling for negative y, then rounds that integer once to the
  input width (nearest, ties to even). A zero quotient has the sign of
  x / y. With infinite y and finite x, the result is that signed zero
  unless x is negative and nonzero, in which case it is −signum(y).
- `rem_euclid` preserves the signed zero of `fmod` and adds abs(y) to a
  negative remainder. This sum can round to abs(y), including +∞.
  Both Euclidean operations give canonical NaN in the invalid cases of
  `fmod`. Rounding the quotient or remainder can prevent exact
  reconstruction of x.
- `midpoint` rounds the exact mean, including subnormal ties. Same-sign
  infinities or one infinite endpoint yield that infinity. Opposite
  infinities yield NaN. Two −0 inputs produce −0. `recip(x)` rounds 1/x
  once in the input width.

These operations allocate nothing. Only the integer reduction shared by
`fmod` and `rem_euclid` loops. It reduces at most the exponent span in
chunks of 40 bits for f32 or 11 bits for f64. All other algorithms use a
fixed number of scalar operations. Scaling rounds the discarded
significand bits once and can carry into the minimum normal. Midpoint
adds before halving when both magnitudes are at most half of MAX. For
larger inputs it halves the operands before adding, except that a tiny
operand stays unscaled to avoid intermediate underflow. It is too small
to move the correctly rounded result in that branch.

## Vector reductions

`sum(xs: List[f64]) -> f64`, `sum_f32(xs: List[f32]) -> f32`,
`dot(a: List[f64], b: List[f64]) -> f64` and `dot_f32(a: List[f32], b: List[f32]) -> f32`
accumulate contiguous float slices with a fixed, architecture-independent
multi-accumulator reduction order so they run at vector speed while returning
identical IEEE-754 bits on x86-64 (with or without AVX2), ARM64 and Wasm32.
All four declare `noalloc`. The implementation deliberately uses separate
`simd.mul` then `simd.add` operations. Hirsel's lowering keeps those as separate
rounded instructions on every target. Only an explicit `simd.mul_add` is fused,
so FMA availability cannot change these results.

- **Running totals.** `sum` and `dot` use `K = 16` independent binary64 totals
  `acc[0 .. 16]` (four groups of `L = 4` lanes). `sum_f32` and `dot_f32` use
  `K = 32` independent binary32 totals `acc[0 .. 32]` (four groups of `L = 8`
  lanes). Every running total starts at `+0.0`. The count `K` is fixed and never
  depends on the host CPU's vector width.
- **Full blocks.** Let `end = n - (n % K)`. For each block starting at
  `b = 0, K, 2*K, ...` while `b < end`, each total `k` in `0 .. K` updates in
  index order:
  - `sum` / `sum_f32`: `acc[k] = acc[k] + xs[b + k]`.
  - `dot` / `dot_f32`: `acc[k] = acc[k] + (a[b + k] * b[b + k])`. Each product
    rounds once to the element width before adding to `acc[k]` (separate
    IEEE-754 multiply then add, matching [SEM-11](../../../docs/spec/semantics.md#sem-11-vectors)
    `simd.dot`, rather than fused multiply-add, so non-FMA targets stay at full
    vector speed with identical bits).
- **Combining the running totals.** The four groups of `L` totals combine
  lane-wise as `g[j] = (acc[j] + acc[j + L]) + (acc[j + 2*L] + acc[j + 3*L])`
  for `j` in `0 .. L`. The `L` lanes of `g` then reduce by the SEM-11
  adjacent-pair tree:
  - `f64` (`L = 4`): `(g[0] + g[1]) + (g[2] + g[3])`.
  - `f32` (`L = 8`): `((g[0] + g[1]) + (g[2] + g[3])) + ((g[4] + g[5]) + (g[6] + g[7]))`.
- **Tail.** Any remaining elements `i` in `end .. n` fold into that scalar
  `total` in rising index order: `total = total + xs[i]` for `sum`/`sum_f32`, or
  `total = total + (a[i] * b[i])` for `dot`/`dot_f32`.
- **Edge cases and rounding.**
  - Empty lists return `+0.0`. Because every total starts at `+0.0`, summing or
    dotting zeros (including all `-0.0`) yields `+0.0` under IEEE-754
    round-to-nearest-even.
  - NaN inputs and invalid operations (`+∞ + -∞`, `0.0 * ∞`) yield canonical NaN
    per [SEM-2](../../../docs/spec/semantics.md#sem-2-floats).
  - `dot` and `dot_f32` check `list.len(a) == list.len(b)` before reading any
    elements and fail with `Fail` on unequal lengths rather than silently
    truncating.
  - Because elements accumulate across `K` totals before tree combination,
    results can differ slightly from a plain left-to-right scalar loop. Scalar
    SEM-2 evaluation order is unchanged.

## Constants

The f64 names are `PI`, `TAU`, `E`, `FRAC_PI_2`, `FRAC_PI_4`, `SQRT_2`,
`LN_2`, `LN_10`, `LOG2_E`, `LOG10_E`, `MAX`, `MIN`, `MIN_POSITIVE`,
`MIN_SUBNORMAL`, `EPSILON`, `INFINITY`, `NEG_INFINITY` and `NAN`.
Add `_F32` for the f32 value. Each has the nearest representation at its
declared width. `MIN` is the most negative finite value, `MIN_POSITIVE`
is the smallest positive normal and `EPSILON` is the gap above 1.

`is_finite[F: float](x)` accepts either float width and returns false for
infinities and NaNs. `clamp[F: float](x, lo, hi)` takes three values of the
same width. It raises Fail for NaN bounds or when lo exceeds hi. Values
within the interval, including signed zeros on a bound, retain their bits.
A NaN input passes through with valid bounds. Both functions declare `noalloc`.
