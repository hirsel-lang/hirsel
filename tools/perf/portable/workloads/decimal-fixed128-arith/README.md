# Fixed-point decimal arithmetic

The Hirsel driver uses the unmodified `decimal.hirsel`, LICENSE and NOTICE from
[hirsel-lang/decimal](https://github.com/hirsel-lang/decimal/tree/4492a86d4c8bfdc96650500d77ea0de815143b71).
The peer is [rust-decimal 1.43.0](https://github.com/paupino/rust-decimal/tree/8592462ca2d928ea46e6358e530a5c7d4b38f7d6).
Both target x86-64-v3. The Makefile builds the peer directly with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

## Frozen inputs and answers

* `dectest.tsv` contains all 2,435 `run` rows in the pinned package's
  `fixtures/dectest/cases.json` from General Decimal Arithmetic 2.62.
  The [original archive](https://speleotrove.com/decimal/dectest.zip) has SHA-256
  `b70a224cd52e82b7a8150aedac5efa2d0cb3941696fd829bdbe674f9f65c3926`.
  Each row keeps the upstream ID, operation, operands, target scale, rounding
  mode and expected answer. Exponents are expanded to fixed-point text and
  signed zeros lose their sign. Both libraries check 2,386 rows. The remaining
  49 exceed the peer's coefficient or scale range.
* `reject.tsv` adds 19 cases for invalid syntax, empty input, out-of-range
  parses, arithmetic overflow and division by zero. The peer checks 15 shared
  refusals. Hirsel also checks the four signed-128 or scale-38 boundary failures.
* `generator.rs` draws a single SplitMix64 stream seeded with `0x44454331`.
  It writes 65,536 signed pairs to `shared.tsv` (96 magnitude bits, scales 0–28)
  followed by 16,384 to `wide.tsv` (signed 128 bits, scales 0–38).
  The families exercise scale alignment, two-limb coefficients, wide products
  including overflow, large divisors, ties of either sign and both signed
  coefficient limits. The scale-28 family uses multiples of six divided by
  two or three to keep the peer's intermediate quotient exact at that limit.

Setup runs `make check` in the build directory. It verifies `corpus.sha256`
and `answers.txt` before comparing complete output files byte for byte.
A separate num-bigint program derives the signed coefficients, scales,
canonical texts, exact sums, differences, products and order, and uses
integer quotient and remainder for division and rescaling. Every pair
exercises all seven modes in order from zero through six — HalfEven, HalfUp,
HalfDown, Ceiling, Floor, Up and Down. Results outside the signed 128-bit
coefficient or scale range are recorded as overflow.

Hirsel must match both files. The peer must match the shared file using
`Decimal::from_str_exact`, Display, `checked_add`, `checked_sub`, `checked_mul`,
`checked_div`, `round_dp_with_strategy` and `cmp`. The peer pads trailing
zeros when the API returns a smaller scale. The integer oracle checks the
final digits independently of the peer's intermediate division precision.
Hirsel checks typed errors, while the peer checks parse failure or a missing
checked result and distinguishes zero divisors from overflow by the operand.

## Measurement

Run `bash hirsel-perf/run --measure --rows decimal-fixed128-arith` from
the extracted bundle on a single pinned P-core with `HIRSEL_RESIDENT_MAX=0`.
Both drivers load the shared text array and parsed pairs before enabling the
perf window. Each pass converts 131,072 texts in `parse-print` or performs
65,536 operations in one of `add`, `sub`, `mul`, `div`, `rescale` and `compare`.
Division and rescaling use the stored scale and cycle through the seven modes.
The runner checks a frozen ordered guard for every sample. It consumes length
and boundary bytes of printed strings, both limbs, sign and scale of arithmetic
results, overflow tags or comparison outcomes. Startup, input preparation,
oracle comparisons and SHA-256 work are outside the timed interval.

Neither library builds text for an arithmetic result. Both store the number alone,
and only `parse-print` includes formatting.

## Compiler finding

These two findings come from decimal 1.0.3 at revision
[406d839](https://github.com/hirsel-lang/decimal/tree/406d839e6b466fdf08cdd78648d6ddbf002dc902).
Version 2.0.0 no longer has either shape.

The division profile reached `rounded` at line 406 and its inlined `mul_add`
at line 238. Incrementing the quotient emitted two `mulx` instructions with
a constant factor of one. The [isolated loop](../../../mine/veins/x64-wide-multiply-by-one)
feeds both limbs into a live sum and carry chain. GCC 15.2 and Clang 21.1
retained the loop and removed the multiply. Across seven alternating runs at
three sizes on a Core i9-13900, the Hirsel slope was 4.17 cycles per iteration.
Replacing only the product with `(0u64, x)` gave 3.00 cycles, matching both C
builds. Swapping the final words changed all three output lines.

The multiplication profile spent about 5% of its samples on one load after a
call to `mul_add`, which returned a carry beside a two-word number. The callee
stored the words one at a time and the caller copied them with one 16-byte
load, which had to wait for both stores. The [isolated loop](../../../mine/veins/x64-call-result-pair-load)
takes 33.6 cycles per iteration in Hirsel and 9.6 with GCC, which reads the words
back one at a time.
