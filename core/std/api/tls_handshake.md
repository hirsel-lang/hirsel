# TLS 1.3 stream handshake

[Standard library](../API.md). [Operations](../tls_handshake.hirsel).

`std.tls_handshake` provides pure, grant-free TLS 1.3 stream handshake wire
codecs, dual SHA-256/SHA-384 transcript hashing (RFC 8446 §4.4.1),
`CertificateVerify` verification (RFC 8446 §4.4.3), and the client message-order
state machine (RFC 8446 §2). It excludes QUIC transport parameters, refuses
`early_data` on every profile, and leaves key schedules and private-key signing
to `core.schedule` and `core.secret`.

- `Transcript`: `transcript`, `transcript_record`, `transcript_hash`, `transcript_retry`.
- `ClientHello` / `ServerHello`: `encode_client_hello`, `decode_client_hello`,
  `decode_server_hello`, `encode_server_hello` (including HelloRetryRequest
  detection via the RFC 8446 §4.1.3 sentinel random, SNI and ALPN extraction,
  and duplicate/unknown-extension refusals).
- `EncryptedExtensions`, `Certificate`, `CertificateRequest`, `CertificateVerify`, `Finished`:
  `decode_encrypted_extensions`, `encode_encrypted_extensions`,
  `decode_certificate`, `encode_certificate`,
  `decode_certificate_request`, `encode_certificate_request`,
  `decode_certificate_verify`, `encode_certificate_verify`,
  `encode_finished`, `decode_finished`.
- `verify_content` and `verify_certificate_verify` verify `CertificateVerify`
  using `ecdsa_secp256r1_sha256`, `ecdsa_secp384r1_sha384`,
  `rsa_pss_rsae_sha{256,384,512}`, and `ed25519`. RSA PKCS#1 v1.5 schemes are
  refused.
- `client_step` and `server_step` advance `ClientStage` and `ServerStage`
  strictly along RFC 8446 §2.

For TLS 1.2, `decode_server_hello12` reports the presence of the initial
empty renegotiation indication in `ServerHello12.renegotiation_info`.
`verify_server_key_exchange` accepts only supported ECDHE suites and requires
RSA moduli of at least 2,048 bits.
