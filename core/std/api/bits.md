# Bit readers

`std.bits.Reader` borrows contiguous bytes and reads them in a fixed wire bit
order. `MsbFirst` reads each byte from bit 7 to bit 0 and puts the first bit
read at the high end of the result. `LsbFirst` reads each byte from bit 0 to
bit 7 and puts the first bit read at the low end of the result.

| Operation | Contract |
|---|---|
| `new(input, order)` | Start at the first wire bit of the borrowed input. |
| `take_bits(mut r, n)` | Read 0 to 64 bits as a `u64`. Return `Width` for a wider request or `Short` if too few bits remain. Neither refusal advances the reader. |
| `bit(mut r)` | Read one bit as a `bool`. |
| `align(mut r)` | Skip the remaining bits of the current byte, if any. |
| `end(r)` | Return `Trailing` if any bits remain. |

All operations are `noalloc`.

```hirsel
fn read_flags(input: Bytes) -> Result[u64, std.bits.Error] noalloc {
    let mut reader = std.bits.new(input, MsbFirst)
    let flags = std.bits.take_bits(mut reader, 3)?
    std.bits.align(mut reader)
    std.bits.end(reader)?
    Ok(flags)
}
```
