# Test

[API overview](../API.md). [Operations and contracts](../test.hirsel).

`std.test` holds the checks a test makes and the failure messages they print. Every check
returns `Result[(), String]`, or `Result[T, String]` when it hands back a payload. It is `Ok`
when the check holds. Otherwise it is `Error` with a message that says what was expected, what
arrived, and where the two first differ. A test that returns `Result[(), String]`
([PROG-4](../../../docs/spec/programs.md#prog-4-tests)) propagates the message with `?`:

```hirsel
@test
fn renders_config() -> Result[(), String] {
    let mut text = string.new()
    string.push(mut text, "port = 8080\n")
    std.test.eq_str(text, "port = 8080\n")?
    std.test.label(std.test.eq_u64(string.byte_len(text), 12), "length")?
    Ok(())
}
```

A test with any other result type, and a helper that returns a value, uses `require`. It
returns the payload or fails the run with the message (`Fail`):

```hirsel
@test
fn parses_port() {
    let port = std.test.require(std.test.expect_ok(int.parse_uint("8080", 10)))
    std.test.require(std.test.eq_u64(port, 8080))
}
```

The module is pure and grant-free. A check allocates only on failure, and every message is
bounded whatever the size of its inputs.

## Operations

| Operation | Ok when | Error message |
|---|---|---|
| `eq_str(got, want)` | equal | first difference: line, column, byte; both lengths; that line of each |
| `ne_str(got, want)` | different | the value |
| `eq_u64`, `eq_i64`, `eq_bool` | equal | `got 3, want 4` |
| `ne_u64(got, want)` | different | `got 7, want any other value` |
| `eq_bytes(got, want)` | equal | first differing offset; both lengths; hex around it |
| `approx_f64(got, want, abs_tol, rel_tol)` | close (below) | both values, the difference and the tolerance |
| `str_contains`, `str_starts_with`, `str_ends_with` | the relation holds | both strings |
| `bytes_contains(b, part)` | `part` occurs in `b` | both, in hex |
| `expect_ok(r)`, `expect_err(r)` | the variant matches; gives its payload | `got Error, want Ok` and the reverse |
| `expect_some(o)`, `expect_none(o)` | the variant matches; `expect_some` gives the payload | `got None, want Some` and the reverse |
| `label(r, what)` | `r` is Ok; passes its payload through | `what: ` and `r`'s message |
| `require(r)` | gives `r`'s payload | fails the run with the message |
| `diff_text(mut out, got, want)` | — | appends `eq_str`'s report; false when equal |
| `diff_bytes(mut out, got, want)` | — | appends `eq_bytes`'s report; false when equal |

## Messages

Text reports the first differing **scalar**, not byte: when two strings differ inside a
multi-byte scalar the report points at the scalar's first byte. The line is 1-based, counting
`\n`. The column is 1-based and counts scalars. Each side shows its line, quoted and escaped
(`\n`, `\r`, `\t`, `\"`, `\\`, `\u{…}` for other controls), cut to 40 bytes on each side of
the difference with `...` where cut, or `end of text` where that side has ended:

```
text differs at line 2, column 5 (byte 10); got 12 bytes, want 12 bytes
   got: "b = 2"
  want: "b = 3"
```

Bytes report the offset, both lengths and up to 8 bytes either side in hex, with the
differing byte bracketed, `[end]` where one input has ended, and ` ...` where it goes on:

```
bytes differ at offset 2; got 2 bytes, want 3 bytes
   got @0: 01 02 [end]
  want @0: 01 02 [03]
```

A string shown whole (`ne_str`, the relation checks) is cut after 120 bytes, followed by its
length.

**Floats.** `approx_f64` requires finite, non-negative `abs_tol` and `rel_tol`.
It checks them first and names both in the error if either is invalid. With valid
tolerances, equal values pass, including equal infinities and the two signed zeros.
An infinity is close only to itself. NaN is close to nothing.

For finite values the rule is
`|got − want| ≤ max(rel_tol × max(|got|, |want|), abs_tol)` (PEP 485).
A relative tolerance of 2 or more covers every finite pair. For smaller tolerances,
when either magnitude exceeds half the largest finite value, the comparison halves
both sides to avoid overflow. If the difference itself exceeds the finite range,
the message reports half the difference and half the tolerance. Values print as
`float.push_f64` writes them.

## Decisions

- **Results, then `require`.** Go's `testing.T` records a failure and goes on, and Rust's
  `assert_eq!` panics. A Hirsel test already passes on `Ok(())` and fails on `Error(e)` or a
  raised failure (PROG-4), so a check that returns its message serves both: `?` in a test
  returning `Result[(), String]`, and `require` in any other. This means there is one function
  per check rather than an `assert_` twin for each (NOT TAKEN).
- **Typed checks, not `[T: key]`.** A generic `eq` could compare any `key` type but has no way
  to print it: a derived `show` bound is CUT (G-140), and [`show.text`](show.md) needs
  `readable` and is cold and allocating. The typed checks print their values exactly, and
  `diff_text` takes any rendered pair, such as two `show.text` outputs.
- **First difference, not a full diff.** `pretty_assertions` prints a line diff of the whole
  value. A minimal diff is O(n·m) or needs Myers' algorithm, and its output grows with the
  input. Reporting the first difference and its line, as Go's `cmp`-free tests usually do by
  hand, is bounded and points at the cause. A full diff belongs in a testing package (NOT
  TAKEN).
- **No labels on every check.** `label` adds context once where a test needs it. The
  alternative is a message parameter on every check, as `testify` has (NOT TAKEN).
- **No temporary directories.** A `Dir` test already receives a fresh, empty, confined
  directory (PROG-4), and [`dir.create_temp`](dir.md) makes more inside it. `std.test` takes
  no capability.

## Verification laws

[Contract tests](../tests/test.hirsel).

- **Positions.** Hand-counted line, column and byte for one-line and multi-line texts.
  Bug caught: an off-by-one offset, a 0-based column, or a line count that includes the
  differing line.
- **Scalars.** `é` against `è` (equal first byte) reports byte 0, and a column after a
  two-byte scalar counts it once. Bug caught: a report or slice inside a scalar.
- **End of text and windows.** A shorter text shows `end of text`. A 151-byte line shows 40
  bytes on each side with `...` markers.
- **Escapes.** Tab, quote, backslash, NUL and CR print escaped.
- **Bytes.** Hand-built hex for a mid-input difference, a prefix (`[end]`) and a late
  difference with a moved window and ` ...`.
- **Floats.** PEP 485's cases: zero against a tiny value, infinities, NaN, `-0.0`, a relative
  tolerance scaled by the larger magnitude, and refused tolerances.
- **Payloads.** `expect_*` return their payloads, `label` prefixes, and `require` raises
  `Fail` on `Error`.
