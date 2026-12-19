# Int

[API overview](../API.md). [Operations and contracts](../int.hirsel).

This module extends core's integer operations. Radix parsers operate at u64
and i64, with bases 2 through 36; callers use `int.try_narrow` for narrower values.
Parsing rejects signs where disallowed, prefixes, separators and out-of-range
digits. The std parsers report the first invalid or overflowing digit. Core
`int.parse` checks the whole grammar before reporting OutOfRange.
The parsers take O(input length) time and skip per-digit overflow checks when
the decimal digit count guarantees that the value fits. They and the ASCII
helpers declare `noalloc`.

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
- **Cost.** O(run length). The run is found eight bytes at a time and parsed with
  `parse_decimal_span`'s word-at-a-time digits. Neither scan allocates.

Writing needs no `int` helper: core's interpolation formats an integer straight into
`Bytes` with the same word-at-a-time digits. `bytebuf.write(mut out, "\(v),")` appends to a
growing buffer, and `bytebuf.put(tail, "\(v)")` writes into a fixed buffer and returns
`false` when the token does not fit.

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
returns `None` for a base below 2. The computation takes at most 63
integer divisions, or 19 in base ten.

`isqrt(x: u64)` returns the largest integer whose square is at most x.
It uses at most 32 binary digit steps. `gcd` returns the greatest common
divisor of two u64 magnitudes, including `gcd(0, n) = n`. `lcm` and
`checked_lcm` return zero if either magnitude is zero. For nonzero
arguments they divide by the gcd before multiplying. LCM overflow gives
`Overflow` or `None`, respectively. The operations allocate nothing.
Signed callers can pass magnitudes from `int.unsigned_abs`, including
the magnitude of signed MIN.

[Core integer policies](../../../docs/spec/core.md#contracts-the-signatures-do-not-state)
describe the generic directed division, bit operations and exponentiation.
