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
| `sub(mut c, width)` | Read a 1- to 8-byte big-endian length and return a cursor over that many bytes. The parent advances past the entire payload. |
| `uleb(mut c)`, `sleb(mut c)` | Read shortest-form LEB128 as `u64` or `i64`. |
| `quic_varint(mut c)` | Read an RFC 9000 variable-length integer. All four encoded widths are accepted. |
| `ebml_vint(mut c)` | Read RFC 8794 VINT data with the width marker removed. The caller interprets reserved payloads according to the element. |
| `end(c)` | Require the cursor to be exhausted. |

`Short` means the span ended before the complete read. `Width` means a
requested integer or prefix width is outside 1 to 8. `Overflow` means a LEB128
integer cannot fit in 64 bits, and `NonCanonical` means its representation was
longer than necessary. An EBML VINT with a zero first byte returns `Invalid`.
`end` returns `Trailing` when unread bytes remain.

A slice or child cursor borrows the parent. Finish using that result before
advancing the parent again.

```hirsel
fn read_sequence(input: Bytes) -> Result[u64, std.cursor.Error] noalloc {
    let mut packet = std.cursor.new(input)
    let value = {
        let mut frame = std.cursor.sub(mut packet, 2)?
        let value = std.cursor.uleb(mut frame)?
        std.cursor.end(frame)?
        value
    }
    std.cursor.end(packet)?
    Ok(value)
}
```

Use `bytebuf.put_uleb`, `bytebuf.put_sleb`, `bytebuf.put_quic_varint` and
`bytebuf.put_ebml_vint` to write the corresponding shortest forms in a
`bytebuf.Tail`. See the [core byte buffer contract](../../../docs/spec/core.md)
for short-buffer and range-error behavior.
