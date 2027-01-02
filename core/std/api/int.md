# Int

[API overview](../API.md). [Operations and contracts](../int.hirsel).

This module extends core's integer operations. `int.parse_u32`, `int.parse_u64`,
and `int.parse_i64` are monomorphic decimal wrappers over core `int.parse`,
checking the full decimal grammar before reporting `OutOfRange`. Radix parsers
`int.parse_uint` and `int.parse_int` operate at u64 and i64 with bases 2 through
36; callers use `int.try_narrow` for narrower values.
Parsing rejects signs where disallowed, prefixes, separators and out-of-range
digits. The radix parsers report the first invalid or overflowing digit. Core
`int.parse` checks the whole grammar before reporting OutOfRange.
The parsers take O(input length) time and skip per-digit overflow checks when
the digit count guarantees that all prefixes fit. They and the ASCII
helpers declare `noalloc`.

`int.hex_u32(value)` and `int.hex_u64(value)` format unsigned integers as
minimal lowercase hexadecimal ASCII without a `"0x"` prefix or leading zeros
(`0` formats as `"0"`). Use `std.hex.encode_u64_padded` or `:08x`/`:016x`
interpolation for zero-padded fixed widths.

The byte helpers follow Rust's `u8` ASCII methods. `int.is_ascii_digit`,
`int.is_ascii_alpha`, `int.is_ascii_alnum` and `int.is_ascii_hex` classify one
byte, `int.is_ascii_whitespace` accepts space, tab, line feed, form feed and
carriage return but not vertical tab, and `int.to_ascii_lower` and
`int.to_ascii_upper` change only ASCII letters. Bytes from 0x80 are never
letters, digits or whitespace. The `char` module has the same tests for scalars.

```hirsel
fn is_sha256_hex(text: String) -> bool {
    let b = string.as_bytes(text)
    list.len(b) == 64 && list.all(b, int.is_ascii_hex)
}
```

## Decimal tokens

`int.scan_decimal_u64(b, at, end)` and `int.scan_decimal_i64(b, at, end)` read the decimal
token that starts at `b[at]`: the longest run of ASCII digits in `b[at .. end]`, with an
optional leading `-` for i64. They return the value and the index just past the token, so
a reader of CSV, logs or a text wire format continues at the separator without first
finding the token's end. `parse_decimal_span` is the form for a span whose end is already
known.

- **Grammar.** Digits only for u64; one optional `-` for i64, never `+`, so `-0` reads as 0
  and `-9223372036854775808` as i64 MIN. Leading zeros are allowed.
- **Errors.** `Error(Empty)` when `at == end`; `Error(Invalid(at))` when `b[at]` is not a
  digit or `at > end`; for i64, a `-` with no digit after it is `Error(Invalid(at + 1))`, as
  in `parse_int`; `Error(OutOfRange)` when the run exceeds the type. A run that reaches
  the end of `b` before `end` fails with `Bounds`; a run that stops inside `b` never reads
  past its separator.
- **Cost.** O(run length). Scanning accumulates eight digits at a time and
  rechecks runs longer than 19 digits for overflow. Neither scan allocates.

`parse_decimal_span` accepts an empty span as zero. A reversed span gives
`Invalid(start)`. Invalid positions are absolute byte offsets. The first
invalid or overflowing digit wins, even if a later byte would be out of bounds.
For a complete span of 8 to 20 digits the parser can combine overlapping
eight-byte words when every proper prefix is guaranteed to fit the limit.

## Writing decimal integers

`int.format_u64(value, mut digits)` and `int.format_i64(value, mut digits)`
write ordinary decimal into the suffix of an `Inline[u8, 64]` and return
its start offset. The prefix stays intact. The suffix holds one to twenty
ASCII bytes, including a minus sign for negative values. Both reuse
`int.radix_digits` and its decimal pair table.

`int.push_u64(mut out, value)` and `int.push_i64(mut out, value)` append
to a preallocated `Bytes`. They return `false` if the complete number
doesn't fit and leave the length, contents and capacity unchanged. All four
functions declare `noalloc`. For a growing buffer, `bytebuf.write` can
combine a number and punctuation in one append.

```hirsel
fn sum_tokens(row: Bytes) -> Result[i64, ParseError] {
    let n = list.len(row)
    let mut at: u64 = 0
    let mut total: i64 = 0
    while at < n {
        let (v, next) = int.scan_decimal_i64(row, at, n)?
        total += v
        at = next + 1
    }
    Ok(total)
}

fn write_tokens(mut out: Bytes, values: List[i64]) {
    for v in values {
        bytebuf.write(mut out, "\(v) ")
    }
}

fn write_delta(mut out: Bytes, delta: i64) -> bool noalloc {
    int.push_i64(mut out, delta)
}
```

Core's `int.add_carry` and `int.sub_borrow` return a wrapping word and a
boolean carry or borrow. `int.div_wide` divides a high and low word by a
single word and returns the quotient and remainder if the quotient fits.
See the [core integer contracts](../../../docs/spec/core.md).

Core `int.ilog2(x)` is floor(log2(x)) for an unsigned `x`, as a `u32`; a signed
`T` is refused. It returns `Option[u32]`, `None` for 0. The unprefixed partial
operations (`int.narrow`, `int.abs`) fail with `Overflow`, but 0 overflows
nothing, so a fault would misname the cause; `None` leaves the zero case to the
caller. It allocates nothing.

## Number theory

`ilog10(x: u64)` and `ilog(x: u64, base: u64)` return the floor of the
logarithm as `Some(u32)`. Both return `None` for zero. `ilog` also
returns `None` for a base below 2. `ilog10` uses `leading_zeros` to select
a bias that produces a carry at the next power of ten. It takes constant
time and uses no division. For a power-of-two base,
`ilog` uses the bit length.
For other bases it squares the base until the next power would exceed the
argument, then combines the smaller powers in descending order.

`isqrt(x: u64)` returns the largest integer whose square is at most x.
It looks up the result for inputs below 256. For larger inputs it rounds a binary64
square root to the nearest integer and subtracts one if its square exceeds x.
Conversion and square root each contribute less than 2⁻¹⁹ absolute
error to the estimate, so the rounded root is either the floor or its successor.
This takes O(1) time without division. `gcd` returns the greatest common
divisor of two u64 magnitudes, including `gcd(0, n) = n`. `lcm` and
`checked_lcm` return zero if either magnitude is zero. For nonzero
arguments they divide by the gcd before multiplying. LCM overflow gives
`Overflow` or `None`, respectively. The operations allocate nothing.
Signed callers can pass magnitudes from `int.unsigned_abs`, including
the magnitude of signed MIN.

[Core integer policies](../../../docs/spec/core.md#contracts-the-signatures-do-not-state)
describe the generic directed division, bit operations and exponentiation.
