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
- TLS 1.3 resumption (`pre_shared_key`, RFC 8446 §4.2.11 / §4.6.1):
  `decode_new_session_ticket`, `encode_new_session_ticket`,
  `resumption_ticket`, `capture_session_ticket`, `ticket_identity`,
  `ticket_nonce`, `ticket_suite`, `ticket_lifetime`, `ticket_age_add`,
  `ticket_alpn`, `ticket_valid_at`, `ticket_obfuscated_age`,
  `encode_client_hello_psk`, `decode_client_hello_psk`,
  `verify_client_hello_binder`, `decode_server_hello_psk`,
  `encode_server_hello_psk`, and `client_handshake_keys` (offers
  `psk_key_exchange_modes` with `psk_dhe_ke` and a trailing `pre_shared_key`
  binder over the truncated ClientHello transcript, validates
  `selected_identity` and cipher-suite hash compatibility, and falls back
  cleanly to a full ECDHE handshake when the server omits `pre_shared_key`).
- Negotiated-parameter evidence (`NegotiatedEvidence`): `negotiated_tls13`,
  `negotiated_tls12` report `version`, `suite`, `group`, `alpn`, `resumed`,
  `early_data`, and `client_certificate`.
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
- `client_step`, `client_step_resumed`, and `server_step` advance `ClientStage`
  and `ServerStage` strictly along RFC 8446 §2 (with `client_step_resumed`
  skipping server certificate messages on PSK resumption).

For TLS 1.2, `decode_server_hello12` reports the presence of the initial
empty renegotiation indication in `ServerHello12.renegotiation_info`.
`verify_server_key_exchange` accepts only supported ECDHE suites and requires
RSA moduli of at least 2,048 bits.
