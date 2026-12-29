# RFC 6455 WebSocket frame codec (`ws-frame-codec`)

Measures pure-Hirsel `core/std/websocket.hirsel` (`decoder`, `next`, `control`, `server_encoder`, `encode_server`, `client_encoder`, `encode_client`) against `tungstenite-rs` 0.30.0 at commit `7f4aeaf0944992c5664c8fb8e0d54577c7e18020` (MIT or Apache-2.0).

Run `bash hirsel-perf/run --rows ws-frame-codec` from an unpacked bundle.

## Peer and build

- **Peer:** `tungstenite 0.30.0` (`7f4aeaf0944992c5664c8fb8e0d54577c7e18020`, `default-features = false`), pinned via `Cargo.lock` and verified by `crates.sha256` plus `.cargo_vcs_info.json`.
- **Flags:** Both sides build for `x86-64-v3`: Rust with `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `RUSTFLAGS="-C target-cpu=x86-64-v3"`; Hirsel with `--release --frozen --target-cpu x86-64-v3`.
- **Public API:** The peer drives `protocol::WebSocket::from_raw_socket(stream, Role::Server | Role::Client, Some(cfg))` with `read()` and `write()`/`flush()` (matching the same `MAX_FRAME = 2 MiB` frame and message limits and `128 KiB` write flush threshold).

## Equal-work contract

- **Receive path:** Both sides read fixed-size chunks from an in-memory stream via a single `memcpy` per arrival into a receive buffer (no sockets, no locks, no byte-by-byte reads).
- **Send path:** Both sides encode messages into an outbound buffer, flush into a preallocated `256 KiB` ring sink once buffered bytes exceed `128 KiB`, and drain on flush. Client writes (`encode-cli-large`) draw a fresh 4-byte ChaCha12 random mask per frame on both sides.
- **Timed window:** Only message/frame counts, lengths, opcodes, and first/last payload bytes are folded inside the timed window. Full byte-for-byte SHA-256 verification and cross-decoding of client-masked output run outside the timed window in `make check`.

## Rows

12 deterministic rows generated from SplitMix64 seed `0x57533634` (`corpus.sha256`):

- `decode-srv-small-text`, `decode-cli-small-text`: 20–125 B ASCII text frames (16 KiB arrivals), masked (server) and unmasked (client).
- `decode-srv-json-1k`: ~1 KiB ASCII JSON telemetry text frames (16 KiB arrivals).
- `decode-srv-utf8-multi`: ~1 KiB 2–4 byte UTF-8 text frames (16 KiB arrivals).
- `decode-srv-bin-64k`, `decode-srv-bin-1m`, `decode-cli-bin-64k`: 64 KiB and 1 MiB binary frames (64 KiB arrivals), server and client roles.
- `decode-srv-frag-1m-pings`: 1 MiB messages split into 1 KiB fragments with interleaved masked ping frames (including automatic pong encode/write).
- `decode-srv-mtu-1460`: mixed small text, JSON, UTF-8, and binary frames delivered in 1,460-byte TCP-MSS chunks cutting frames at arbitrary offsets.
- `encode-srv-small`, `encode-srv-large`, `encode-cli-large`: server small mixed frames, server 64 KiB frames, and client 64 KiB masked frames.

## RFC 6455 refusal oracle

`make check` runs 105 malformed and edge-case vectors (`negative.pack`). Both engines reject core RFC 6455 violations (non-zero RSV bits, invalid opcodes, unmasked client frames, masked server frames, fragmented or >125 B control frames, unexpected continuations, bad UTF-8, oversized frames). Where the two engines diverge, Hirsel follows RFC 6455:

1. Non-minimal 16-bit and 64-bit length encodings (RFC 6455 §5.2): Hirsel rejects (`1002`), tungstenite 0.30.0 accepts.
2. Control frame encoded with 16-bit extended length ≤125 (RFC 6455 §5.2/§5.5): Hirsel rejects (`1002`), tungstenite accepts.
3. Reserved bit 63 set on 64-bit length (RFC 6455 §5.2): Hirsel rejects protocol error (`1002`), tungstenite relies on `max_frame_size`.
4. Disallowed close codes (`0, 999, 1004, 1005, 1006, 1015, 1016, 2999, 5000, 65535`; RFC 6455 §7.4.1): Hirsel rejects (`1002`), tungstenite rewrites to `Ok(Message::Close(1002))`.
5. IANA-registered close code `1014` (Bad Gateway): Hirsel accepts (`Closed`), tungstenite treats as invalid and rewrites to `1002`.
