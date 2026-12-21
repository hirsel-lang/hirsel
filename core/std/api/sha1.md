# SHA-1

[API overview](../API.md). [Operations and contracts](../sha1.hirsel).

`hash` returns RFC 3174's twenty network-order digest bytes as an
`Inline[u8, 20]`, the fixed-size result of the [output-buffer rule](../API.md#output-buffers).
It borrows the complete input blocks, copies the remaining bytes into at most
two inline padding blocks, and allocates nothing. SHA-1
exists for RFC 6455 accept keys and for protocols that require HMAC-SHA1.
Use [SHA-256](sha256.md) for new protocols.

`start` prepares a streaming state, and `start_block` one that has taken a full
block, given as eight little-endian `u64` words. `add` takes a checked
byte range, `add_byte` takes one byte, and `finish` returns twenty inline
digest bytes without changing the state. The streaming operations allocate
nothing.

The core compression uses SHA instructions on x86-64 and ARMv8 when available,
with a bit-identical portable implementation. The call takes one step in either
case. Set `HIRSEL_SHA1=portable` to exercise the portable implementation.

`hex(bytes)` returns SHA-1 as 40 lowercase hexadecimal digits.
`hex_of(value)` formats an existing `Inline[u8, 20]` without hashing it again.
Both allocate the result string and can raise Capacity.
