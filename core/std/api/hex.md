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

`hex.encode(mut out, b)` appends the same lowercase digits to a String and
leaves it unchanged on a Capacity refusal. Pinned packages that predate
templates can use this entry point.

```hirsel
fn append_hex(mut out: String, data: Bytes) {
    std.hex.encode(mut out, data)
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
lowercase digits, including leading zeros. Existing pinned packages can still
call `hex.push_u64(mut out, n)` for that same spelling.
