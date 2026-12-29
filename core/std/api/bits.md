# Bit readers

`std.bits.Reader` borrows contiguous bytes and reads them in a fixed wire bit
order. `MsbFirst` reads each byte from bit 7 to bit 0 and puts the first bit
read at the high end of the result. `LsbFirst` reads each byte from bit 0 to
bit 7 and puts the first bit read at the low end of the result.

| Operation | Contract |
|---|---|
| `new(input, order) -> Reader in input noalloc` | Borrow the input and start at its first wire bit. |
| `take_bits(mut r, n) -> Result[u64, Error] noalloc` | Read 0 to 64 bits. Return `Width` for a wider request or `Short` if too few bits remain. Neither refusal advances the reader. |
| `bit(mut r) -> Result[bool, Error] noalloc` | Read one bit or return `Short` if none remain. |
| `align(mut r) noalloc` | Skip the remaining bits of the current byte, if any. |
| `end(r) -> Result[(), Error] noalloc` | Return `Ok(())` at the end or `Error(Trailing)` if any bits remain. |

```hirsel
fn read_flags(input: Bytes) -> Result[u64, std.bits.Error] noalloc {
    let mut reader = std.bits.new(input, MsbFirst)
    let flags = std.bits.take_bits(mut reader, 3)?
    std.bits.align(mut reader)
    std.bits.end(reader)?
    Ok(flags)
}
```
