# Transport

[API overview](../API.md). [Operations and contracts](../transport.hirsel).

`std.transport` provides a pollable, sans-I/O core session and stream transport
contract shared across native and freestanding `wasm32-unknown-unknown` targets,
with thin adapters for WebTransport, WebSocket (reusing [`std.websocket`](websocket.md)),
and length-prefixed TCP/native streams (reusing [`std.wire`](wire.md) and
[`std.cursor`](cursor.md)).

All pure state-machine operations in `transport.hirsel` require no `waits` and
no host capabilities, and all public data types derive `codec` so a freestanding
Wasm32 Compute Machine can expose transport state and steps directly to a browser
or Node host bridge. Thin native `waits` socket helpers (`flush_tcp`, `recv_tcp`,
`flush_ws`, `recv_ws`) in `transport_native.hirsel` drive the same `Session` over
`ReadHalf` and `WriteHalf`.

## Contract invariants

- **Typed monotonic identifiers.** `SessionAllocator` issues strictly increasing
  `SessionId` values (`1, 2, ...`, never `0`). `StreamId` follows QUIC / WebTransport
  low-2-bit parity across every adapter: `0b00` client bidi, `0b01` server bidi,
  `0b10` client uni, `0b11` server uni. `OpId` is strictly monotonic per session
  for pending `ConnectOp`, `OpenStreamOp`, `ReadOp`, and `WriteOp` handles.
  Wrong-session, wrong-initiator, duplicate stream ID, and wrong-direction operations
  are refused deterministically.
- **Explicit cancellation.** `cancel_op` cancels pending connect, stream-open, read,
  and write operations without leaking reservations or buffered bytes. Cancelling a
  pending `ConnectOp` latches `Cancelled` and aborts the session; cancelling a
  pending `WriteOp` discards uncommitted queued bytes without corrupting wire
  framing; cancelling a pending `ReadOp` preserves buffered unread bytes.
  `reset_stream`, `stop_stream`, `close`, and `abort` release all pending ops and
  buffers for their scope.
- **Latched terminal errors.** Once a session latches a `TerminalError` (`Closed`,
  `Aborted`, `Cancelled`, `Reset`, `Stopped`, `Protocol`, `Refused`, `FlowControl`,
  `TransportIo`), every subsequent operation deterministically observes that exact
  first latched `TerminalError` and never stalls, resurrects, or downgrades it.
  Per-stream send and receive halves latch their own `Reset` / `Stopped` terminal
  errors independently, preserved across stream reclamation.
- **Adapter fallback parity.** `WebTransport` (`wt_poll_action` / `wt_feed`),
  `WebSocket` (`ws_poll_wire` / `ws_feed_wire` and browser binary-message
  `ws_poll_message` / `ws_feed_message`), and `TcpFramed` (`tcp_poll_wire` /
  `tcp_feed_wire`) all drive one `Session` state machine and preserve identical
  stream IDs, frame/message boundaries, backpressure/window updates, stream limits,
  close codes and UTF-8 reasons, reset/stop codes, cancellation, and terminal
  error latching.
- **Zero dev-vs-release drift.** Behavior is deterministic across debug, release,
  native, and freestanding `wasm32-unknown-unknown` builds.
