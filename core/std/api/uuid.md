# UUIDs

[API overview](../API.md). [Types and operations](../uuid.hirsel).

`Uuid` stores 16 network-order octets. RFC 9562 version 4 uses 122 random
bits. Version 7 stores a 48-bit Unix millisecond count and 74 random bits.
Each constructor draws two words from the caller's PCG stream. Version 7
retains the low 12 bits of the first word and low 62 bits of the second.
The timestamp orders distinct milliseconds. Within one millisecond order
is random. PCG is predictable. Never use these identifiers as secrets.

Parsing accepts 32 hexadecimal digits, the 8-4-4-4-12 form or a hyphenated
UUID prefixed with `urn:uuid:`, case-insensitively. Formatting uses lowercase.
Parsing preserves every bit, including nil, max and reserved variants.
`version` reads the raw nibble. `timestamp_v7_ms` checks both version
and variant. All operations have constant bounds.

```hirsel
fn event_id(ms: u64, mut rng: std.rand.Pcg) -> Result[String, std.uuid.Error] {
    Ok(std.uuid.format_urn(std.uuid.new_v7(ms, mut rng)?))
}
```
