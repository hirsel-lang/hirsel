# TLS AEAD reference kernels (synthetic controls)

[Standard library](../API.md). [Operations](../tls_aead.hirsel).

`std.tls_aead` provides checked, pure-Hirsel, table-free AES-128/256-GCM
(NIST SP 800-38D) and ChaCha20-Poly1305 (RFC 8439) for protocol testing and
synthetic controls. These implementations are **not** qualified for production
selection until per-target emitted-code evidence preserves private barriers
(`core.ct.opaque_word`) and CPU feature gates (`core.simd.aes_round`,
`core.simd.clmul`).

- AES-GCM: `aes_gcm_seal_to`, `aes_gcm_open_to`.
- ChaCha20-Poly1305: `chacha20_block`, `poly1305_mac`,
  `chacha20_poly1305_seal_to`, `chacha20_poly1305_open_to`.

Seal and open append their result to the caller's list. A refusal leaves that
list as it was. `aes_gcm_seal`, `aes_gcm_open`, `chacha20_poly1305_seal` and
`chacha20_poly1305_open` return a new list.
