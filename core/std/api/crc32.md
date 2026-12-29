# CRC-32

[API overview](../API.md). [Core declaration](../../core/crc32.hirsel). [Operations and contracts](../crc32.hirsel). [Flate](flate.md).

```
pub fn crc32.update_bytes(crc: u32, input: Bytes) -> u32 noalloc
pub fn crc32.update(crc: u32, input: Bytes, lo: u64, hi: u64) -> u32 noalloc
pub fn crc32.hash(input: Bytes) -> u32 noalloc
pub fn crc32.combine(first: u32, second: u32, second_len: u64) -> u32 noalloc
```

`std.crc32` extends `core.crc32` for the IEEE 802.3 CRC-32 (reflected polynomial `0xEDB88320`)
that gzip, zip and PNG use. `hash(b)` is `update(0, b, 0, len(b))`, and `update` continues a
running value, as Go's `crc32.Update` and `crc32.ChecksumIEEE` do. The check value of
`"123456789"` is `0xCBF43926`. Ranges have `list.slice`'s checked semantics.

`combine(hash(a), hash(b), len(b))` is the CRC-32 of `a` followed by `b`, as zlib's
`crc32_combine`, so parts summed apart need no second pass. It takes O(log second_len) work
and reads no input.

The other operations over bytes admit no memory, take linear work, and pass no replay point. `update_bytes`
charges the call step and one step per started 4 KiB before processing the input; values and
step charges match across Eval, Cranelift, LLVM, Wasm32, and every CPU. Native programs select
the implementation on the first nonempty call and reuse it for the process: x86-64 folds with
VPCLMULQDQ/AVX2 or PCLMULQDQ, AArch64 folds with PMULL/AES (or uses CRC instructions when
present), and other CPUs use a slicing-by-8 portable table. Set `HIRSEL_CRC=portable` before
starting a native program to force the portable update implementation.

`hex(bytes)` returns IEEE CRC-32 as 8 lowercase hexadecimal digits.
`hex_of(value)` formats an existing `u32` without hashing it again.
Both allocate the result string and can raise Capacity.
