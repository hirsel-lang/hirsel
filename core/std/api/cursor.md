# Byte cursors

`std.cursor.Cursor` borrows a contiguous byte span and keeps a position in it.
All operations are `noalloc`. A refusal leaves the cursor's position unchanged.

| Operation | Contract |
|---|---|
| `new(input)`, `over(input, lo, hi)` | Start at the beginning of the whole input or the half-open span. `over` returns `Bounds` for a reversed span or an endpoint past the input. |
| `remaining(c)` | Number of unread bytes. |
| `take_le(mut c)`, `take_be(mut c)` | Read a fixed-width integer of type `T` in the named byte order. Signed types use two's complement. |
| `take_be_n(mut c, width)` | Read an unsigned integer with the given byte width, from 1 to 8. |
| `take_bytes(mut c, n)` | Return a view of the next `n` bytes. Zero returns an empty view. |
| `take_bool(mut c)` | Read one byte as `bool`. Only 0 and 1 are accepted; any other byte is `Invalid`. |
| `take_fixed32(mut c)` | Copy the next 32 bytes, such as a SHA-256 digest, into an `Inline[u8, 32]`. |
| `expect_magic(mut c, magic)` | Require the next bytes to equal `magic` and step past them. A differing byte is `Invalid`; a matching prefix cut off by the end is `Short`. |
| `take_len(mut c, p, max)` | Read a length in `Prefix` encoding `p`. A length above `max` is `Limit`. |
| `take_frame(mut c, p, max)` | Read a length in encoding `p`, then return a view of that many bytes. `Limit` is decided from the prefix alone, before the payload is checked for `Short`. |
| `take_text(mut c, p, max)` | Read a frame as in `take_frame` and return it as text. Bytes that are not valid UTF-8 are `Invalid`. |
| `take_cstring(mut c, max)` | Return the bytes before the next NUL and step past the NUL. No NUL within `max` bytes is `Limit`; input ending sooner is `Short`. |
| `sub(mut c, width)` | Read a 1- to 8-byte big-endian length and return a cursor over that many bytes. The parent advances past the entire payload. |
| `uleb(mut c)`, `sleb(mut c)` | Read shortest-form LEB128 as `u64` or `i64`. |
| `quic_varint(mut c)` | Read an RFC 9000 variable-length integer. All four encoded widths are accepted. |
| `ebml_vint(mut c)` | Read RFC 8794 VINT data with the width marker removed. The caller interprets reserved payloads according to the element. |
| `end(c)` | Require the cursor to be exhausted. |

`Short` means the span ended before the complete read. `Width` means a
requested integer or prefix width is outside 1 to 8. `Overflow` means a LEB128
integer cannot fit in 64 bits, and `NonCanonical` means its representation was
longer than necessary. An EBML VINT with a zero first byte returns `Invalid`.
`end` returns `Trailing` when unread bytes remain. `Limit` means a length
exceeded the caller's `max`.

`Prefix` names a length encoding: `Uleb` (shortest-form unsigned LEB128),
`U16Le`, `U16Be`, `U32Le`, `U32Be`, `U64Le` or `U64Be`. `std.wire` writes the
same encodings, so `std.wire.put_frame` and `take_frame` round-trip under one
`Prefix` and `max`.

The results of `take_bytes`, `take_frame`, `take_text`, `take_cstring` and `sub`
borrow the input through `in source(c)`. You can advance or replace the cursor
while earlier fields are live. The input stays frozen through their last use.
A helper returning one of these views can name the same source.

```hirsel
fn read_sequence(input: Bytes) -> Result[u64, std.cursor.Error] noalloc {
    let mut packet = std.cursor.new(input)
    let mut frame = std.cursor.sub(mut packet, 2)?
    std.cursor.end(packet)?
    let value = std.cursor.uleb(mut frame)?
    std.cursor.end(frame)?
    Ok(value)
}
```

```hirsel
fn read_entry(input: Bytes) -> Result[(u32, u64), std.cursor.Error] {
    let mut c = std.cursor.new(input)
    std.cursor.expect_magic(mut c, b"HENT")?
    let version = std.cursor.take_le::[u32](mut c)?
    let name = std.cursor.take_text(mut c, Uleb, 255)?
    let size = string.byte_len(name)
    std.cursor.end(c)?
    Ok((version, size))
}
```

Use [`std.wire`](wire.md) to build a bounded message with the same encodings.
Use `bytebuf.put_uleb`, `bytebuf.put_sleb`, `bytebuf.put_quic_varint` and
`bytebuf.put_ebml_vint` to write the corresponding shortest forms in a
`bytebuf.Tail`. See the [core byte buffer contract](../../../docs/spec/core.md)
for short-buffer and range-error behavior.
