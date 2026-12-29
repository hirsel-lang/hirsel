# WebSocket

[API overview](../API.md). [Operations and contracts](../websocket.hirsel).

The module is RFC 6455 ([RFC 6455](https://www.rfc-editor.org/rfc/rfc6455)).
The server handshake and the frame machines are pure over bytes.
They perform no I/O, choose no deadline, and generate no entropy.
Their owner supplies a fresh four-byte mask for each encoded client frame.
The [client opening](#client-opening) is pure too.
The [client](#client) drives it and the frame machines over a stream.
It is the one WebSocket client in `std`.

`accept_head` checks a parsed opening head and returns the key span. A route
can pass a required subprotocol. `server` parses a bounded upgrade and returns
the response and consumed byte offset. It selects `hirsel.17` wherever it appears in the offer.
An offer that names the revision-neutral `hirsel` without `hirsel.17` is `Revision(end,
response)`: the response selects `hirsel`, and its owner follows it with Close 4405
`WireRevision` and no other frame. A missing header or an offer with neither gives HTTP 400.
`upgrade_credential` reads an
upgrade's credential: its `Authorization` value as sent, or `Bearer ` and the decoded
token of its one `hirsel.bearer.<unpadded base64url>` subprotocol entry, the spelling a
browser uses. Both spellings at once, a second entry, or an entry that does not
decode to a nonempty token are refused with 400. Preserve `input[end..]` as the
initial frame input. `accept(mut out, key)` appends the 28-byte
`Sec-WebSocket-Accept` value. Refused 426 requires a
`Sec-WebSocket-Version: 13` response header. Allocation refusal raises Capacity.

`decoder` and `next` consume arbitrarily split input, stop at one event, and
advance a caller-owned cursor. A Ping is immediate even inside a fragmented
message; its inline payload must go to the sole writer as a Pong. Text and
binary messages are distinct events. Text UTF-8 state spans fragments and
control frames. A Close event contains a validated payload to echo. Reject and
Close terminate decoding and release partial assembly.

## Frame encoding

```hirsel
pub opaque type ServerEncoder: send
pub opaque type ClientEncoder: send
pub fn server_encoder(max_frame: u64) -> ServerEncoder noalloc
pub fn client_encoder(max_frame: u64) -> ClientEncoder noalloc
pub fn encode_server(mut e: ServerEncoder, mut out: Bytes, fin: bool, opcode: u8, payload: Bytes) -> Result[(), u16]
pub fn encode_client(mut e: ClientEncoder, mut out: Bytes, fin: bool, opcode: u8, payload: Bytes, mask: Inline[u8, 4]) -> Result[(), u16]
pub fn binary_head(e: ServerEncoder, mut out: Bytes, n: u64) -> Result[(), u16]
```

`encode_server` appends an unmasked frame. `encode_client` appends a masked
frame and takes a fresh, unpredictable four-byte mask for each call. Both
validate the frame before writing and track fragmentation and close state.
`binary_head` appends an unmasked binary header for a caller that writes the
payload in place. It requires a server encoder with no open fragment or sent
Close. These operations return a close code on validation error and raise
Capacity if output growth is refused. The owner retains the frame and its send
cursor until it is fully written, and flushes any Close under one absolute
close deadline. The driver also owns the composite upgrade deadline and idle
Ping/Pong timers. The runner applies its binary-only policy above this module.

Frames and assembled messages share the configured payload cap. The decoder
reserves nothing from a declared length. Its inline header is at most 14 bytes.
Control payloads use 125 inline bytes. While the message is incomplete, the
assembly buffer grows by powers of two starting at four, capped at max_frame
and the admission limit. If the last arrival needs more space, the buffer
grows to the exact message length. The configured cap must be a nonzero power
of two. New storage is admitted before old storage is refunded. Each allocation
rounds to eight bytes. For the default
power-of-two cap, growth peaks at 1.5 times that cap, plus rounding. With receive scratch S = 8192, the peak bound is
`g(k) = S + round8(cap(k)) + round8(cap(k)/2)`, where
`cap(k) = min(next_pow2(max(k, 4)), max_frame)`. Thus g(3) is 8208 bytes
and g(262144) is 401408 bytes. Wsock must fund its receive scratch before recv and account for
assembly growth, retained messages and decoding separately. Sending does not
transfer their charge.

The shape adapts tungstenite 89576c6's server handshake and frame machines and
Goose's hypothetical sans-I/O server sketch in `docs/design/coroutines.md`.
The change from tungstenite is growth from received bytes rather than its
declared-length reservation. RFC and upstream hand vectors are the oracles.

`frame_count` reports completed physical frames, including non-final data
fragments when next returns Need. It allocates nothing and keeps the machine
pure. The socket driver uses this progress to renew idle on frames rather than
on trickled bytes or only on a completed message. The count uses checked u64
arithmetic, like other source counters.

## Client opening

```
pub type Endpoint { secure: bool, host: String, port: u16, authority: String, target: String }
pub type Header { name: String, value: Bytes }
pub type Error: send = InvalidUrl | InvalidRequest | HeadTooLarge | BadResponse | HttpStatus(u16)
    | UnexpectedProtocol | UnexpectedExtension(Bytes) | MissingTrust | NoAddress
    | Network(NetError) | UnexpectedEof | InvalidFrame(u16) | Protocol(u16) | Closed
pub opaque type Offer
pub type Progress = Pending | Accepted(u64, Option[String]) | Refused(Error)
pub fn endpoint(url: String) -> Result[Endpoint, Error]
pub fn offer(host: String, target: String, take protocols: List[String], headers: List[Header], nonce: Bytes) -> Result[Offer, Error]
pub fn offer_bearer(host: String, target: String, take protocols: List[String], headers: List[Header], nonce: Bytes, token: Bytes) -> Result[Offer, Error]
pub fn offer_sealed(host: String, target: String, take protocols: List[String], headers: List[Header], nonce: Bytes) -> Result[Offer, Error]
pub fn request(o: Offer) -> View[Bytes] in o noalloc
pub fn response(mut o: Offer, input: Bytes) -> Progress
```

`Error` is the client's one error type.
The opening gives the variants from `InvalidUrl` to `UnexpectedExtension`.
The opening acquires no entropy and performs no I/O.

`endpoint` reads a `ws` or `wss` URI ([RFC 6455 §3](https://www.rfc-editor.org/rfc/rfc6455#section-3)).
The scheme is compared without regard to ASCII case.
`secure` is true for `wss`.
`host` is the percent-decoded, lower-cased host, without brackets for IPv6.
`port` defaults to 80 for `ws` and 443 for `wss`.
`authority` is the URI's host and port text, for the `Host` field.
`target` is the path, `/` when empty, and the query.
Userinfo, a fragment, an empty host or port 0 is `InvalidUrl`.
A URI longer than `http1.HEAD_MAX` is `HeadTooLarge`.

`offer` writes `GET target HTTP/1.1` with `Host`, `Upgrade: websocket`, `Connection: Upgrade`, `Sec-WebSocket-Version: 13` and `Sec-WebSocket-Key` ([RFC 6455 §4.1](https://www.rfc-editor.org/rfc/rfc6455#section-4.1)).
The key is the base64 of `nonce`, which must be 16 fresh random bytes.
Each protocol in `protocols` is offered in order in one `Sec-WebSocket-Protocol` field.
A protocol must be a non-empty token and appear once.
`headers` follow as given.
A header may not name `Host`, `Connection`, `Upgrade`, `Content-Length`, `Transfer-Encoding` or a `Sec-WebSocket-` field the opening owns.
An invalid nonce, host, target, protocol or header is `InvalidRequest`.
A request over `http1.HEAD_MAX` bytes or 64 fields is `HeadTooLarge`.
No extension is offered.

`response` resumes over the same growing buffer, so it reads each head byte once.
It is `Pending` until the head is complete.
A head over `http1.HEAD_MAX` bytes or 64 fields is `HeadTooLarge`.
A malformed head or HTTP version is `BadResponse`.
A status other than 101 is `HttpStatus(status)`.
A 101 needs `Upgrade` listing `websocket` and `Connection` listing `upgrade`, compared without regard to ASCII case.
It needs exactly one `Sec-WebSocket-Accept` equal to `accept` of the key.
Otherwise it is `BadResponse`.
Any `Sec-WebSocket-Extensions` field is `UnexpectedExtension(value)`.
A selected protocol must equal one offered, compared case-sensitively.
Otherwise, or when selected twice, it is `UnexpectedProtocol`.
A server may select none.
`Accepted(end, protocol)` gives the head's end offset, where frame input starts, and the selection.
After `Accepted` or `Refused`, further calls are `Refused(BadResponse)`.

## Client

```
pub type Config { max_payload: u64, protocols: List[String], headers: List[Header] }
pub type Received: send = Text(Bytes) | Binary(Bytes) | Pong(Bytes) | PeerClose(Bytes)
pub type Kind: key = TextFrame | BinaryFrame | PingFrame | PongFrame | CloseFrame
pub type Opened: send { input: ReadHalf, output: WriteHalf, read_ahead: Bytes, cursor: u64, protocol: Option[String] }
pub opaque type Session: send
pub fn open(take input: ReadHalf, take output: WriteHalf, take opening: Offer, clock: Clock, deadline: u64) -> Result[Opened, Error] waits
pub fn open_sealed(take input: ReadHalf, take output: WriteHalf, take opening: Offer, take token: Secret[Bytes], secure: bool, clock: Clock, deadline: u64) -> Result[Opened, Error] waits
pub fn connect(n: Net, trust: Option[Trust], clock: Clock, random: Random, url: String, take config: Config, deadline: u64) -> Result[(Session, Option[String]), Error] waits
pub fn connect_with(n: Net, trust: Option[Trust], clock: Clock, random: Random, url: String, take config: Config, opts: TcpOptions, deadline: u64) -> Result[(Session, Option[String]), Error] waits
pub fn post(mut session: Session, kind: Kind, payload: Bytes, random: Random) -> Result[(), Error]
pub fn flush(mut session: Session, clock: Clock, until: u64) -> Result[bool, Error] waits
pub fn send(mut session: Session, kind: Kind, payload: Bytes, clock: Clock, random: Random, deadline: u64) -> Result[(), Error] waits
pub fn receive(mut session: Session, clock: Clock, random: Random, deadline: u64) -> Result[Received, Error] waits
```

`open` writes the offer's request and reads the response until it is complete.
`deadline` is one absolute monotonic deadline for both.
The response buffer holds `http1.HEAD_MAX` + 8192 bytes, and each read takes at most 8192.
A refused opening is the opening's error.
End of stream before the head completes is `UnexpectedEof`.
On success, `read_ahead[cursor..]` holds frame bytes that arrived with the response.
A TCP caller passes `net.split` of its socket.
A `wss://` caller passes the halves `tls.connect` returns.
[`wsock.client`](wsock.md), the Runner's `hirsel.17` client, is built on `open`.

`offer_bearer` builds an offer with `Authorization: Bearer <token>` for a token the
program holds. `offer_sealed` reserves that field for a `Secret[Bytes]`, and only
`open_sealed` sends such an offer with `secure` selecting `tls.send_secret` or
`tcp.send_secret`. The token stays outside program memory (TLS-5), and the secret
must carry the matching exclusive transport use. An unauthorized half is
`Network(Denied)` before any byte. `open` refuses an
`offer_sealed` offer with `InvalidRequest`.

`connect` reads the URI with `endpoint`.
It draws a 16-byte nonce from `random`.
It connects to an IP literal directly.
For a name it calls `net.lookup` and tries each address in order.
A name with no address is `NoAddress`.
`wss` needs `trust` and runs `tls.connect` against the URI's host with ALPN `http/1.1`.
`wss` without `trust` is `MissingTrust`.
One `deadline` covers lookup, TCP, TLS and the opening.
`connect` returns the session and the server's selected protocol.

`connect_with` is `connect` with `opts` on the TCP socket, in the sense of `host.connect_with`.
They apply before TLS or the opening sends a byte, and `connect` passes `net.tcp_defaults()`.
`notsent_lowat` bounds the data the kernel holds unsent, which keeps queued frames short on a slow or lossy path.
An option the grant, host or a tape recording refuses is `Network` with the cause that [NET-1a](../../../docs/spec/net.md#net-1a-socket-option-allowance-timestamp-and-info-contract) names.
On `wss`, socket timestamps describe the encrypted TCP bytes.

`Config.max_payload` bounds each frame and each reassembled message.
It must be a power of two of at least 128, so every control frame fits.
Otherwise `connect` gives `InvalidFrame(1009)`.
`Config.headers` may carry application fields such as `Authorization` and `Origin`.

`send` encodes one complete masked frame with four fresh bytes from `random`.
A write failure releases the stream.
After a local Close, only a Pong may be sent, until the peer's Close arrives.
A frame the state forbids is `InvalidFrame(1002)`.

`post` and `flush` are `send` for a caller that has other work while the peer is not reading.
`post` encodes one frame and holds it, without waiting.
While a frame is held, another `post` is `InvalidRequest` and changes nothing.
`flush` writes the held frame from its first uncommitted byte.
It is true once the whole frame has reached the socket, including any ciphertext TLS held, or when no frame is held.
It is false at `until`, and a later `flush` resumes at the same byte.
Any other failure, a cancellation included, releases the stream, so no frame follows a cut one.
`send`, and every frame `receive` writes, finishes the held frame first.
A `send` whose deadline passes before then is `Network(TimedOut)`: the held frame stays, and nothing of the new one is sent.

`receive` returns one text, binary, Pong or Close event.
Text is validated UTF-8.
Fragments are reassembled.
A Ping queues a Pong after any posted frame. A newer Ping replaces a Pong that has yet to start.
A partially written Pong finishes before the latest reply (RFC 6455 §5.5.3).
While a reply is owed, `receive` alternates short writes and reads until its deadline.
A timeout keeps partial input and pending output. Later calls to `receive`, `flush` or `send` resume the writes.
On the peer's Close, `receive` echoes it unless a Close was sent, drains the stream to EOF and returns `PeerClose(payload)`.
TLS truncation after both Close frames counts as a clean end.
A protocol error sends Close with its status, releases the stream and is `Protocol(code)`.
EOF without Close is `UnexpectedEof`.
After the stream is released, calls are `Closed`.

- **Authority.** `connect` and `connect_with` need a `Net` with a `Connect` rule for the destination, a `Resolve` rule for a name, and a `Tls` rule for `wss`.
  `connect`, `connect_with`, `send` and `receive` read `Clock` and draw from `Random`.
  `post` draws from `Random` and `flush` reads `Clock`.
  `open` reaches only the halves it is given and `Clock`.

## Client laws

Opening cases sit in `core/std/tests/websocket_upgrade.hirsel`.
The session and socket option cases sit in `core/std/tests/websocket_client.hirsel`.
The `post` and `flush` cases sit in `core/std/tests/websocket_post.hirsel`.

| Law | Bug it catches | Oracle |
|---|---|---|
| **client_checks** status and challenge | a status other than 101 accepted, a refusal's status lost, or a wrong challenge accepted | The RFC 6455 §1.3 sample key's response is accepted; `200` and `503` report their status; a missing `Upgrade` or wrong accept is refused. |
| **rfc_opening_and_read_ahead** request and read-ahead | request bytes, key encoding or protocol order wrong; frame bytes after the head lost | The request equals the hand-written RFC 6455 opening; every proper prefix is `Pending`; the Ping after the head decodes from the returned offset. |
| **refuses_unoffered_or_invalid_response** selection | a protocol or extension the client did not offer accepted, or space-separated lists read as members | `Chat` for `chat`, an unoffered `chat`, `permessage-deflate`, `close Upgrade` and `h2 websocket` are refused; `403` reports 403; no selection is accepted. |
| **refuses_unbounded_opening_head** bounds | a response head past 64 fields or 32,768 bytes read | 65 fields and an unfinished 32 KiB head are `HeadTooLarge`. |
| **WC1** live session | read-ahead lost after the 101, a Ping unanswered, masks reused, or the peer's Close not echoed | Over a loopback stream the client reads the text coalesced with the 101; the wire carries the Pong, the text and the Close echo masked by hand with the taped masks. |
| **WC4** resumed frame | a resumed flush repeating or skipping bytes, a second post replacing the held frame, or a late `send` starting its frame | A hand-masked frame cut at every byte arrives whole, once and in order. |
| **WC5** frame order | a Pong, a Close echo or a sent frame written inside a cut frame | The scripted wire is the held frame's remaining bytes, then the hand-masked next frame. |
| **WC6** failed flush | a session used again after its frame was cut | After a reset every call is `Closed` and the script sees no write. |
| **WC7** stalled peer, plain and TLS | a frame lost or repeated between partial writes, or true returned while TLS holds ciphertext | A peer that stops reading, then resumes, reads every posted frame whole, and nothing is left when `flush` is true. |
| **WC8** cancelled flush, plain and TLS | a frame following a cut one after cancellation, or a cancelled flush reported as done | The peer reads whole frames, one cut frame, then the end of the stream. |
| **WC9** socket options, ws and wss | `opts` dropped, or set only after the connection opened | The accepting peer's kernel reports the receive window the client advertised: at most 16384 bytes with `recv_bytes: 8192`, more with `connect`. |
| **WC10** Pings behind a blocked frame | a timeout ending the session or a newer Ping overwriting a partial reply | The scripted peer receives the remaining bytes once, followed by the masked Pong for the latest Ping. |
| **WC11** receive-only progress | the reply depending on an explicit flush | A stalled plain or TLS peer resumes, sees every data frame and one Pong for the latest Ping, then completes Close. |
| **websocket_over_tls** wss | `open` over TLS halves losing the upgrade or the echo | `tls.connect` then `wsock.client`, which runs `open`, against `tls.accept`; the client reads back its own bytes. |
