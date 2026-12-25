# Argon2id password hashing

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

Bound input size, steps and bytes separately. The kernel takes one step per rounded working
block per pass, plus the call step. It refunds its working memory before
returning. See the [Argon2id specification](../../../docs/spec/core.md#argon2id).
