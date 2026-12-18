# TLS 1.3 stream record layer and policy

[Standard library](../API.md). [Operations](../tls_record.hirsel).

`std.tls_record` provides pure, grant-free TLS 1.3 stream record framing,
handshake message reassembly, post-handshake control parsing, sequence-number
accounting, profile completion checks, ALPN selection, and RFC 5929
`tls-server-end-point` channel binding.

- `next_record(buf, at, encrypted, allow_tls10)` locates the next complete
  5-byte-framed TLS record, enforcing `MAX_PLAINTEXT` (16,384 B) and
  `MAX_CIPHERTEXT` (16,640 B), record version, and content type.
- `encode_outer_header` and `encode_plaintext_record` serialize TLS record headers.
- `unpad_inner` strips trailing zero padding from decrypted `TLSInnerPlaintext`
  and rejects all-zero or oversize inner plaintexts.
- `parse_alert`, `encode_alert`, `encode_key_update`, `parse_post_handshake`,
  and `valid_ccs` enforce TLS 1.3 control and middlebox-CCS rules. Owned profiles
  ignore `NewSessionTicket` rather than storing or resuming it.
- `HandshakeBuffer` (`handshake_buffer`, `handshake_pending`, `handshake_push`,
  `handshake_next`) reassembles 4-byte-framed handshake messages across record
  boundaries up to `MAX_HANDSHAKE_MSG` (65,535 B).
- `RecordState` (`record_state`, `take_send_seq`, `take_recv_seq`,
  `rotate_send_key`, `rotate_recv_key`, `note_control`, `note_data`) tracks
  per-direction sequence numbers against `confidentiality_limit` (2^23 for
  AES-GCM, `u64::MAX` for ChaCha20-Poly1305) and consecutive control records
  (`CONTROL_LIMIT = 32`).
- `check_completion` and `permits_resumption` enforce fresh PQ handshakes on
  owned profiles (`BridgeHybrid1`, `BridgeMlKem1024`), forbid TLS 1.2 resumption,
  and forbid early data on every profile.
- `valid_alpn_offers` and `select_alpn` validate and negotiate ALPN offers.
- `channel_binding(leaf_der)` computes the RFC 5929 `tls-server-end-point`
  digest from the leaf certificate's outer `signatureAlgorithm`.
