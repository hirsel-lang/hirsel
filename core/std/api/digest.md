# Digests

[API overview](../API.md). [Operations and contracts](../digest.hirsel).

`std.digest.domain_hash(domain, payload)` returns an `Inline[u8, 32]`.
It streams the following four fields into SHA-256 without allocating.

1. Domain length in bytes as a little-endian u64
2. Domain bytes
3. Payload length in bytes as a little-endian u64
4. Payload bytes

Both lengths are present even for empty fields. The framing distinguishes
the pairs `("a", "bc")` and `("ab", "c")`. Domain separation supplies no
authentication. Use [HMAC](hmac.md) for a keyed tag.

`digest_eq(a, b)` compares all 32 bytes with `hmac.equal`.
`digest_lt(a, b)` orders public digests by unsigned bytes, stopping at
the first difference. `to_hex(value)` returns 64 lowercase digits.
`from_hex(text)` accepts exactly 64 mixed-case hex digits and returns
[hex.DecodeError](hex.md) on failure. Only formatting allocates.

```hirsel
fn content_id(payload: Bytes) -> String {
    std.digest.to_hex(std.digest.domain_hash(b"example.content.v1", payload))
}
```

`sha256_hex(input)`, `sha512_hex(input)`, `sha1_hex(input)`,
`hmac_sha256_hex(key, data)` and `crc32_hex(input)` return lowercase strings
of 64, 128, 40, 64 and 8 digits respectively. Each allocates the result
and can raise Capacity. SHA-1 is for legacy protocols. IEEE CRC-32 is a
checksum for accidental corruption.
