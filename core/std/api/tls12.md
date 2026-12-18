# TLS 1.2 client protocol and key schedule

[Standard library](../API.md). [Operations](../tls12.hirsel).

`std.tls12` implements the TLS 1.2 client protocol contract for `PublicWeb1`
(non-presenting clients only), including the RFC 5246 §5 PRF (`P_SHA256` and
`P_SHA384`) with separate TLS 1.2 stream labels (`"master secret"`,
`"extended master secret"`, `"key expansion"`, `"client finished"`,
`"server finished"`), RFC 5288 / RFC 7905 AEAD nonce and AAD construction,
wire codecs, RFC 8446 §4.1.3 downgrade detection, ECDHE `ServerKeyExchange`
signature verification, and the client handshake state machine. Owned PQ
profiles and presenting clients are refused. Resumption and renegotiation are
refused.

- Policy and suites: `permits_tls12`, `suite_spec`, `offered_suites`.
- PRF and key schedule: `prf_sha256`, `prf_sha384`, `prf`,
  `derive_master_secret`, `derive_key_block`, `finished_verify_data`,
  `verify_finished`.
- Record framing: `record_aad`, `gcm_nonce`, `chacha_nonce`,
  `split_encrypted_record`.
- Handshake wire codecs and verification: `encode_client_hello`,
  `decode_server_hello`, `decode_certificate`, `decode_server_key_exchange`,
  `verify_server_key_exchange`, `decode_server_hello_done`,
  `encode_client_key_exchange`, `encode_finished`, `decode_finished`.
- State machine: `client_step`, `client_ccs`.
