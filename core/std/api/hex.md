# Hex

[API overview](../API.md). [Operations and contracts](../hex.hirsel).

A `:x` field emits two lowercase RFC 4648 base16 digits for each byte of a
`Bytes` or `Inline[u8, N]` value. `hex.decode(mut out, b)` accepts either case
and appends the decoded bytes to `out`. It returns `false` for odd lengths or any
non-hex byte, including whitespace. A refusal leaves the existing output intact.

```hirsel
fn digest_hex(digest: Inline[u8, 32]) -> String {
    "\(digest:x)"
}
```

`hex.encode_byte` returns the two ASCII digits of one byte without allocation.
Pass `true` for wire formats that require upper-case digits.
`hex.digit` returns the value 0 through 15 for one ASCII digit in either case
or 255 for any other byte.

`hex.append_from(mut out, n, read)` appends the encoding of `n` bytes read in
index order by a scoped callback. It reserves all output space before calling
`read`, so a caller that encodes a fixed-size digest into `out` with enough spare
capacity admits nothing. Use a `:016x` field to write a `u64` with sixteen
lowercase digits, including leading zeros.

`hex.append(mut out, input)` appends the lowercase digits of every byte in
`input`. It reserves the complete two-byte-per-input length before its first
write, so a `Capacity` refusal leaves `out` unchanged. The operation handles
empty input and a nonempty output prefix.

`hex.encode_into(mut out, input)` has the same lowercase output and
declares `noalloc`. It returns `true` for empty input. If fewer than
two bytes per input byte are available, it returns `false` and preserves
the entire destination, including its capacity.

`hex.encode_fixed(value)` returns the sixteen lowercase ASCII digits of
a `u64` in an `Inline[u8, 16]`, most significant first. It includes
leading zeros and allocates nothing.

```hirsel
fn append_id(mut out: Bytes, id: u64) -> bool noalloc {
    let digits = std.hex.encode_fixed(id)
    bytebuf.append_inline(mut out, digits, 0, 16)
}
```

## Owned values and strings

`encode(input)` and `encode_upper(input)` return lowercase and uppercase
strings respectively. `encode_slice(input, lo, hi)` encodes the checked
half-open byte range in lowercase. `encode_to(mut out, input)` and
`encode_upper_to(mut out, input)` reserve two bytes per input byte before
appending. Capacity leaves the prefix intact.

`decode_string(text)` returns owned bytes. `decode_fixed32(text)` returns
an inline 32-byte value without allocation. Both accept mixed case, check
length first and reject whitespace. `DecodeError` distinguishes
`InvalidLength` (odd byte count or a fixed input other than 64 bytes)
from `InvalidDigit`.

`encode_u64_padded(value, width)` prints at least one lowercase digit and
pads to a minimum width with leading zeros. It never truncates.
`parse_u64(text)` accepts unsigned digits without a prefix or separators
and reports `Empty`, `Invalid(byte_offset)` or `OutOfRange` as
`int.parse_uint(text, 16)` does.

```hirsel
fn normalize(text: String) -> Result[String, std.hex.DecodeError] {
    let raw = std.hex.decode_string(text)?
    Ok(std.hex.encode_upper(raw))
}
```
