# Argon2 password hashing

`argon2.hash(mut out, password, salt, cost)` appends a PHC string with a 32-byte tag.
An error leaves `out` unchanged.
Supply a fresh random salt, typically 16 bytes from `host.random`. Use
`argon2.recommended()` for the RFC 9106 profile of 64 MiB, three passes and
four lanes.

`argon2.verify(password, phc)` returns `Ok(true)` for a matching password and
`Ok(false)` for a different tag. It requires canonical Argon2id version 19 PHC
with ordered decimal costs and unpadded standard base64. Other encodings return
`Malformed`. Kernel refusals return `Argon2(error)`.

For untrusted PHC strings use
`argon2.verify_with_limits(password, phc, maximum, max_tag_bytes)`.
Each field of `maximum: Argon2Cost` is an inclusive ceiling on memory in KiB,
passes or lanes. The last argument bounds the decoded tag in bytes (`u32`).
Exceeding any ceiling returns `Error(LimitExceeded)` before decoding the salt
or tag or running Argon2id. For hashes from `hash` using the recommended
profile, pass `argon2.recommended()` and `32`.

## Explicit PHC options

`argon2.hash_with_options(mut out, password, salt, cost, tag_bytes, options)`
appends a PHC string with a `u32` tag length of at least four. It writes the fields
in canonical order. An error leaves `out` unchanged.
`argon2.verify_with_options(password, phc, options)` checks the same profile and
compares the tag with `hmac.equal`.

| Field of `std.argon2.PhcOptions` | Meaning |
|---|---|
| `variant: argon2.Variant` | Require one of `Argon2id`, `Argon2i` or `Argon2d`. All use version 19. |
| `maximum: Argon2Cost` | Inclusive memory, pass and lane ceilings. |
| `max_tag_bytes: u32` | Inclusive decoded tag ceiling. |
| `min_salt_bytes: u32`, `max_salt_bytes: u32` | Inclusive decoded salt bounds. Below the minimum gives `Argon2(Params)`. |
| `allow_reordered: bool` | Accept any ordering of the required parameters. Duplicate and unknown names always fail. |
| `keyid: Bytes` | Empty requires no identifier. Otherwise require this exact 1–8 byte identifier, encoded in unpadded standard base64 as `keyid=` after `p` on write. |
| `key: Bytes` | RFC 9106 secret input K, empty for an unkeyed hash. Only the identifier appears in the string. |

Select the variant, key and identifier from trusted configuration. A different variant,
missing or unexpected identifier, malformed base64 or unsupported parameter gives
`Malformed`. A different key or password gives `Ok(false)` when the tag differs.
The cost and size ceilings apply before decoding the identifier, salt or tag and
before hashing. Exceeding one gives `LimitExceeded`.

Bound input size, steps and bytes separately. The ordinary Argon2id kernel takes
one step per rounded working block per pass, plus the call step. Other variants and
short salts use the synchronous `argon2.derive` path. For raw tags with associated
data, use `argon2.derive` directly. See the
[Argon2 specification](../../../docs/spec/core-crypto.md#argon2id).
