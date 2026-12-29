# Binary writer and frames

`std.wire.Writer` owns a byte buffer that never grows past the maximum given
to `new`. It writes the encodings that [`std.cursor`](cursor.md) reads. A
refused write leaves the writer unchanged, including a frame whose prefix
would fit but whose payload would not.

| Operation | Contract |
|---|---|
| `new(max)` | Start an empty writer that holds at most `max` bytes. Allocates nothing. |
| `len(w)`, `finish(take w)` | Number of bytes written; transfer the bytes to the caller. |
| `as_bytes(w)` | Borrow all written bytes. The view freezes the writer through its last use. |
| `clear(mut w)` | Reset the length to zero, retaining the allocation and the original maximum. |
| `put_raw(mut w, data)` | Append `data` unchanged. Use it for magic numbers. |
| `put_le(mut w, x)`, `put_be(mut w, x)` | Append an integer of type `T` in the named byte order. Signed types use two's complement. |
| `put_bool(mut w, b)` | Append 1 for `true`, 0 for `false`. |
| `put_fixed32(mut w, data)` | Append 32 fixed bytes, such as a SHA-256 digest. |
| `put_uleb(mut w, v)`, `put_sleb(mut w, v)` | Append shortest-form LEB128. |
| `put_len(mut w, p, n, max)` | Append `n` as a length in `std.cursor.Prefix` encoding `p`. |
| `put_frame(mut w, p, data, max)` | Append `data` behind its length in encoding `p`. `std.cursor.take_frame` reads it back. |
| `put_text(mut w, p, text, max)` | Append the UTF-8 bytes of `text` as a frame. `std.cursor.take_text` reads it back. |
| `frame_need(input, p, max)` | Return how many buffered bytes complete the first frame of `input`, prefix included. Allocates nothing. |

`Full` means the write would take the writer past its maximum. `Limit` means
a length is above the caller's `max` or too wide for the prefix, such as
70000 under `U16Le`.

For repeated messages, pass `as_bytes(w)` directly to a synchronous sink or
to `std.cursor.new`. After the last use of the borrowed bytes, call
`clear(mut w)` before writing the next message. Both operations take constant
time and allocate nothing. A frame reserves room for its prefix and payload
together. Use `finish(take w)` when the receiver needs to own the bytes.

`frame_need` drives a stream reader. A result no greater than the bytes
already buffered means the first frame is complete. A larger result is the
least number of bytes to buffer before asking again: the whole frame once its
prefix is complete, otherwise one more byte of a LEB128 prefix or the whole
fixed-width prefix. A length above `max` returns `std.cursor.Error.Limit` as
soon as the prefix is complete, before any payload arrives. A malformed
LEB128 prefix returns `Overflow` or `NonCanonical`.

```hirsel
fn encode_entry(name: String, digest: Inline[u8, 32]) -> Result[Bytes, std.wire.Error] {
    let mut w = std.wire.new(4096)
    std.wire.put_raw(mut w, b"HENT")?
    std.wire.put_le::[u32](mut w, 1)?
    std.wire.put_text(mut w, Uleb, name, 255)?
    std.wire.put_fixed32(mut w, digest)?
    Ok(std.wire.finish(take w))
}
```

A length-prefixed stream reads one frame at a time:

```hirsel
fn first_frame(buffered: Bytes) -> Result[Option[u64], std.cursor.Error] noalloc {
    let need = std.wire.frame_need(buffered, U32Le, 16777216)?
    if need > list.len(buffered) {
        return Ok(None)
    }
    let mut c = std.cursor.new(buffered)
    let frame = std.cursor.take_frame(mut c, U32Le, 16777216)?
    Ok(Some(list.len(frame)))
}
```
