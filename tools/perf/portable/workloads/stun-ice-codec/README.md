# STUN / ICE packet codec

Measures RFC 5389 / RFC 8489 STUN packet decoding, HMAC-SHA1 / HMAC-SHA256 `MESSAGE-INTEGRITY` and CRC-32 `FINGERPRINT` authentication, zero-copy Binding request and success serialization, refusal of malformed/tampered packets, and ICE-Lite responder handling in `hirsel.ai/stun_ice` against `str0m`'s `is` crate (`0.10.0`, commit `9a67431332c8` / crate VCS `8e7104267b8c`).

## Corpus

Generated deterministically by `corpus.rs` from SplitMix64 seed `0x5354554e` and checked against `corpus.sha256`:

- 131,072 valid short-term authenticated packets (~13.9 MiB):
  - `req.bin`: 32,768 Binding requests (`USERNAME`, `PRIORITY`, `ICE-CONTROLLING`/`ICE-CONTROLLED`, `USE-CANDIDATE`, `MESSAGE-INTEGRITY`, `FINGERPRINT`)
  - `ok_v4.bin`: 32,768 Binding success responses with IPv4 `XOR-MAPPED-ADDRESS`
  - `ok_v6.bin`: 24,576 Binding success responses with IPv6 `XOR-MAPPED-ADDRESS`
  - `err.bin`: 16,384 Binding error responses (`ERROR-CODE` 400/401/487)
  - `unk.bin`: 24,576 Binding requests with 1..4 unknown comprehension-optional attributes (`0x8022`/`0x802b`/`0x80ff`) exercising 1..3-byte padding
- `long_sha1.bin`: 16,384 long-term `Secret`-keyed (`REALM`, `NONCE`, `MESSAGE-INTEGRITY`) packets (Hirsel-only)
- `sha256.bin`: 16,384 RFC 8489 `MESSAGE-INTEGRITY-SHA256` packets (Hirsel-only)
- `write_req.bin` / `write_ok.bin`: 32,768 Binding request and Binding success serialization inputs
- `refuse.bin`: 1,024 malformed and tampered packets across 8 classes both sides reject (truncated header, bad magic cookie, unaligned length, truncated TLV, missing integrity, bad CRC-32 fingerprint, tampered HMAC, invalid IPv4/IPv6 XOR-MAPPED-ADDRESS family)
- `refuse_rfc.bin`: 256 RFC 8489 / 8445 divergent packets across 8 classes verified during `check`
- `ice_req.bin`: 16,384 incoming ICE-Lite connectivity checks for the `ice-check` consumer row

## Equal-work engines and documented differences

- `str0m-crc` (equal-work bar for decode/verify/refuse): runs `is::stun::StunMessage::parse` (and `verify`) plus CRC-32 `FINGERPRINT` verification with a compile-time `const` table, matching `stun_ice.decode`/`verify` which always check `FINGERPRINT`.
- `str0m-raw`: unmodified `is::stun::StunMessage::parse` (and `verify`) without `FINGERPRINT` CRC-32 verification, reported alongside `str0m-crc`.
- `str0m-crc-const` (equal-work bar for write rows): `is 0.10.0` with a one-line `const STUN_CRC` fix in `StunMessage::to_bytes`, because unmodified `is 0.10.0` calls `Crc::<u32>::new(&CRC_32_ISO_HDLC)` and rebuilds the 256-entry CRC-32 table on the stack on every packet.
- `str0m`: unmodified `is 0.10.0` `StunMessage::to_bytes`, reported alongside `str0m-crc-const`.
- `binding_success` wire output is byte-for-byte identical across all engines (`write-success` checks `/digest` equality). `binding_request` writes `PRIORITY` before `ICE-CONTROLLING`/`ICE-CONTROLLED` in `stun_ice` while `str0m` writes role before `PRIORITY`; `check` proves byte-for-byte identity in peer attribute order and cross-verifies all 32,768 native Hirsel requests with `str0m`.
- Both sides build with `x86-64-v3` and dispatch SHA-NI at runtime when supported.
- Compiler vein extracted from this workload: `x64-sha1-block-state-pack` (stack-packing `Inline[u32, 5]` and shuffle constants into `movdqu` reloads per `sha1.block` call).
