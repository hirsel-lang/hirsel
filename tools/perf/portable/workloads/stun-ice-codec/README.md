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
- Compiler veins extracted from this workload: `x64-sha1-block-state-pack` (stack-packing `Inline[u32, 5]` and shuffle constants into `movdqu` reloads per `sha1.block` call) and `conditional-list-header-hoist` (hoisting empty-list materialization out of a conditional `list.push` inside a loop).

## Measured performance

Interleaved 11-sample runs per packet (`x86-64-v3`, pinned single core, median cycles and minimum in parentheses; equal-work peer is `str0m-crc` for decode/verify/refuse and `str0m-crc-const` for write):

| Row | `617335a` ins | `2ccf8aa` ins | Peer ins | Intel cyc: `617335a` / `2ccf8aa` / peer (ratio) | AMD cyc: `617335a` / `2ccf8aa` / peer (ratio) |
|---|---:|---:|---:|---|---|
| `decode-request` | 1154.4 | 970.4 | 1411.3 | 299.6 (297.9) / 238.2 (236.4) / 948.4 (946.6) (0.25x) | 531.8 (531.2) / 436.6 (435.2) / 1159.8 (1157.1) (0.38x) |
| `decode-success-v4` | 922.1 | 749.1 | 835.0 | 154.2 (153.8) / 124.0 (123.7) / 468.6 (467.5) (0.26x) | 334.4 (333.0) / 238.0 (234.9) / 633.9 (633.2) (0.38x) |
| `decode-success-v6` | 1048.1 | 789.1 | 935.0 | 185.6 (185.4) / 130.8 (130.4) / 583.2 (582.7) (0.22x) | 586.7 (385.9) / 422.0 (225.5) / 861.3 (726.8) (0.49x) |
| `decode-error` | 1078.4 | 901.4 | 992.2 | 223.3 (221.8) / 182.9 (181.6) / 560.0 (559.7) (0.33x) | 434.0 (432.5) / 360.3 (359.9) / 739.8 (737.3) (0.49x) |
| `decode-unknown` | 1576.8 | 1393.8 | 2307.2 | 388.3 (379.8) / 338.2 (337.0) / 1870.9 (1869.5) (0.18x) | 682.3 (682.2) / 616.0 (612.0) / 2099.7 (2099.1) (0.29x) |
| `verify-request` | 2630.2 | 2468.2 | 2834.0 | 1252.1 (1250.5) / 1221.8 (1220.1) / 1844.7 (1844.5) (0.66x) | 1566.4 (1559.0) / 1483.1 (1470.4) / 2129.7 (2119.9) (0.70x) |
| `verify-success` | 2104.3 | 1953.3 | 2065.1 | 923.7 (923.2) / 888.5 (887.9) / 1290.9 (1290.5) (0.69x) | 1178.2 (1172.7) / 1126.3 (1121.3) / 1398.4 (1395.7) (0.81x) |
| `verify-long-sha1` | 36047.6 | 35839.6 | - | 7084.5 (7026.4) / 7025.5 (6959.0) / - | 13291.9 (13285.4) / 13160.1 (13124.8) / - |
| `verify-sha256` | 3060.4 | 2906.4 | - | 1294.0 (1293.0) / 1251.3 (1248.8) / - | 1671.2 (1658.1) / 1582.9 (1579.2) / - |
| `write-request` | 2181.4 | 2140.4 | 2248.8 | 1185.7 (1184.2) / 1100.7 (1100.1) / 1639.3 (1639.0) (0.67x) | 1334.3 (1325.5) / 1323.2 (1288.6) / 1798.4 (1763.0) (0.74x) |
| `write-success` | 1672.3 | 1643.3 | 1811.1 | 907.6 (906.6) / 881.8 (881.2) / 1243.0 (1242.9) (0.71x) | 1013.1 (1010.9) / 988.9 (985.9) / 1263.4 (1261.7) (0.78x) |
| `refusals` | 728.6 | 618.8 | 856.5 | 240.5 (239.9) / 206.9 (206.5) / 580.3 (580.0) (0.36x) | 367.1 (359.3) / 308.6 (307.5) / 712.2 (710.4) (0.43x) |
| `ice-check` | 3546.8 | 3206.8 | - | 1564.1 (1561.0) / 1470.5 (1466.7) / - | 2016.3 (1980.2) / 1821.4 (1813.4) / - |
