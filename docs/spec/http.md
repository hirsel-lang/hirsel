# HTTP

## Wire profile

Hirsel serves HTTP/1.0 and HTTP/1.1 in `std.http`, and the Edge Front mounts HTTP/2
(RFC 9113) on TCP 443 and HTTP/3 (RFC 9114) over QUIC on UDP 443 into the same Place
router. For each subject below the cited sections apply with the choices and departures
in the numbered rules. The std server speaks neither HTTP/2 nor HTTP/3, so CONNECT
routes apply only to HTTP/1.x listeners. A Front exchange that carries CONNECT gets 501;
HTTP/3 advertises `SETTINGS_ENABLE_CONNECT_PROTOCOL = 0` (WebSocket over HTTP/3 is
rejected), 0-RTT writes are rejected, and kTLS is rejected.

| Subject | Normative edition and sections |
|---|---|
| HTTP/1.1 messages, targets, lengths, chunked bodies, incomplete messages and persistence | [RFC 9112 §§2–3, 5–9](https://www.rfc-editor.org/rfc/rfc9112) |
| HTTP/2 and HTTP/3 request streams, framing, QPACK, extensible priorities, `Alt-Svc` and graceful `GOAWAY` | [RFC 9113 §§4–8](https://www.rfc-editor.org/rfc/rfc9113), [RFC 9114 §§4–8](https://www.rfc-editor.org/rfc/rfc9114), [RFC 9204](https://www.rfc-editor.org/rfc/rfc9204), [RFC 9218](https://www.rfc-editor.org/rfc/rfc9218), [RFC 7838](https://www.rfc-editor.org/rfc/rfc7838) |
| Fields, dates, connection options, representation metadata, methods, expectations, redirects, validators, ranges and statuses | [RFC 9110 §§5–15](https://www.rfc-editor.org/rfc/rfc9110) |
| URI components, percent encoding and reference resolution | [RFC 3986 §§2.1, 3, 5](https://www.rfc-editor.org/rfc/rfc3986) |
| Event-stream grammar and interpretation | [WHATWG HTML July 2025 Review Draft §9.2.5–6](https://html.spec.whatwg.org/review-drafts/2025-07/#parsing-an-event-stream) |
| Form value encoding | [WHATWG URL August 2025 Review Draft §5.2](https://url.spec.whatwg.org/review-drafts/2025-08/#concept-urlencoded-serializer) |
| DEFLATE stored blocks, zlib, gzip members and Zstandard frames | [RFC 1951 §3.2.4](https://www.rfc-editor.org/rfc/rfc1951#section-3.2.4), [RFC 1950 §2](https://www.rfc-editor.org/rfc/rfc1950#section-2), [RFC 1952 §§2.2–2.3](https://www.rfc-editor.org/rfc/rfc1952#section-2.2), [RFC 8878 §3](https://www.rfc-editor.org/rfc/rfc8878#section-3) |
| Idempotency response codes | [Idempotency-Key draft 07 §2.7](https://www.ietf.org/archive/id/draft-ietf-httpapi-idempotency-key-header-07.html#section-2.7) |
| TLS server names and certificate identity | [TLS-9](tls.md#tls-9-server-handshake), [RFC 5280 §4.2.1.6](https://www.rfc-editor.org/rfc/rfc5280#section-4.2.1.6), [RFC 6125 §6.4.4](https://www.rfc-editor.org/rfc/rfc6125#section-6.4.4) |
| Retry header string, base64 and JSON | [RFC 8941 §3.3.3](https://www.rfc-editor.org/rfc/rfc8941#section-3.3.3), [RFC 4648 §§3.5, 4](https://www.rfc-editor.org/rfc/rfc4648#section-4), [RFC 8259 §§2–8](https://www.rfc-editor.org/rfc/rfc8259) |
| Decimal float output and generated API descriptions | [ECMA-262 edition 16, Number::toString](https://262.ecma-international.org/16.0/#sec-numeric-types-number-tostring), [OpenAPI 3.1.0 §§4.8.8–4.8.17, 4.8.24](https://github.com/OAI/OpenAPI-Specification/blob/3.1.0/versions/3.1.0.md#paths-object) |

`std.http` accepts listeners from `Net`. The runner registers managed routes on that server.
The [runner](../../core/programs/runner/RUNNER-SPEC.md) owns call credit, publisher release
and binding authority. The [Store](../../core/programs/store/STORE-SPEC.md) owns reply
recovery and keyed time. K-4 specifies durable claim state. Section 5 owns the recording
contract.

Net binds [`host.udp.backend`](../operator-settings.md#host-udp-backend) at reactor creation.
Under io_uring, the default
transmit policy permits zero-copy TLS ciphertext sends to non-loopback TCP peers, `always`
to any TCP peer and `never` to none. `HIRSEL_NET_SEND_ZC` selects this policy. Both settings
refuse unknown values. Plaintext sends retain the caller's ownership through cancellation.
Neither backend nor transmit policy changes the HTTP result or replay inputs.
[Net datapaths](net.md#net-17-udp-datapaths)

## Settings

The runner column describes the unconfigured runner profile. Operators can select other
limits. The Place entry point takes explicit HTTP and relay configurations. The runner
binds the `place.http.*` settings listed below at activation. The std column
gives the standalone defaults, including the fields returned by `std.http.defaults()`.
An equals sign means the same value as the runner profile. Rows for other owners give their
bounds or policies.

| Setting or bound | Runner or owning profile | std default | Meaning |
|---|---:|---:|---|
| `SourcePolicy` | optional resolver | transport peer | Selects the source IP to charge for each request head |
| `SourcePolicy.trusted_pre_head_max` | optional | none | Bounds unresolved first heads on a Unix listener or from trusted IP prefixes |
| `sockets_max` | 4096 | 512 | Admitted sockets across all phases |
| `http_max` | 1024 | 512 | Connection tasks, including keep-alive |
| `upgrades_max` | 3072 | 0 | Upgraded protocols |
| `router.RouteAdmission.requests_max` | per route | none | Requests through response and drain, including sockets promoted on that route |
| `router.RouteAdmission.upgrades_max` | per route | none | Upgraded sockets on that route until completion |
| `conns_max` | 1024 | 512 | First-phase sockets (runner `pending_max`) |
| `ip_sockets_max` | 32 | 512 | Live sockets per source |
| `refuse_max`, `refuse_ms` | 16, 1000 | = | Refusal slots and time from accept |
| Slot wait | `refuse_ms / 5`, from 1 to 20 ms | = | Time a socket that meets a cap waits for a connection to end or start closing |
| Overload start and end | 500 ms | = | How long the processor's queue must stand before the server looks for lost clients, and how long the server must go without refusing a batch before it stops shedding load |
| Overload count | 100 ms | = | How long one count of lost clients lasts |
| Overload looks, lost clients | 64, 32 | = | Batches looked at in one count, and the sum of lost clients at which the server sheds load. Each count keeps 7/8 of the sum before it |
| Overload queue threshold | 100 µs | = | Delay of a new task that counts as a standing queue |
| Overload target | 12 | = | Batches that run ahead of a new task while the server sheds load |
| Overload refused share | 15/16 | = | The largest share of a connection's batches that is refused |
| Overload start line | 16 | = | New connections under overload whose task has not started yet |
| Refusals in a row | 128 | = | Sockets the supervisor refuses under load before it lets every ready task run |
| `inbox_cap` | 64 | = | Supervisor inbox capacity |
| `http1.HEAD_MAX`, head field capacity | 32 KiB, 64 | = | Standalone parser defaults |
| `head_max`, `fields_max` | 32 KiB, 64 | = | Configurable per-connection limits shared by the head and trailers |
| `pipeline_max`, `body_inline` | 8192 B, 16384 B | = | Pipelined tail and inline body |
| `body_max` | 1 MiB | = | Decoded request body, overridable per route |
| `out_cap`, `handler_bytes` | 8192 B, 256 KiB | = | Writer buffer and request scope. Runner Places with generated HTTP bindings add the bind allowance, bind-child overhead and handler overhead to this requirement and refuse start or generation switches as `http.handler_bytes` when it does not fit |
| `first_head_ms` | 5000 | = | Runner upgrade deadline |
| `hello_ms` | 10000 | — | Runner session deadline from the 101 |
| `idle_ms`, `head_ms` | 60000, 10000 | = | Keep-alive idle and subsequent head |
| `body_ms`, `handler_ms`, `write_ms` | 30000 each | = | Body, handler and output unit |
| `drain_ms`, `linger_ms`, `drain_max` | 2000, 2000, 65536 B | = | Unread body and close |
| `streams_max`, `state_max` | 256, 16384 B | 0, 0 | Stream groups and encoded state |
| `reads_max` | 64 | 0 | Concurrent one-shot reads |
| `heartbeat_ms`, `lease` | 15000, 300000 ms | = | Stream heartbeat and positive lifetime for streams without an explicit length |
| [`host.udp.backend`](../operator-settings.md#host-udp-backend) | Auto | = | Socket backend (NET-17) |
| `HIRSEL_NET_SEND_ZC` | auto | = | io_uring TLS transmit policy |
| Accept queue order | accept order | = | Order among accepted sockets |
| Ready request batch | 16 | = | Ready requests per cancellation check |
| HTTP/1 chunk line bound | 1024 B | = | Includes extensions |
| Length, chunk-size and port digit limits | 19, 16, 5 | = | Decimal, hexadecimal and decimal respectively |
| `place.http.refusal_retry_s` | 1 s | — | Refusal retry delay for runner responses under B-7 and B-11 |
| `retry_after_s` | `Some(1)` | = | `Retry-After` seconds for transport 429 and 503 replies, including socket refusals. `None` omits it |
| `place.http.binding_retry_s` | 5 s | — | Binding unavailable retry delay for `Retry-After` on binding or mint unavailability |
| `place.http.subscription_retry_ms` | 1000 ms | — | Subscription retry delay for the SSE `retry` field |
| Fingerprinted asset lifetime | 31536000 s | = | `Cache-Control` max-age |
| Raw stream data credits (`k`) | 2 | = | Outstanding data items |
| I/O scratch size (`I`) | 8192 B | = | Connection, finish and client input buffer allowances |
| Client secret encoding buffer | 8192 B | = | Plain contribution to a protected request |
| `REDIRECT_DRAIN`, `ADDRESSES` | 2048 B, 64 | = | Redirect drain and dial candidates |
| Dial workspace | 16384 B | = | Authority, resolved addresses and protocol list |
| Monitor scratch, timer allowance | 64 B, 4096 B | = | Reader monitor and timer reservations |
| Raw stream control allowance | 520 B | = | Owner inbox, writer and credit channels, queue and control slot |
| Stream guard probe allowance | 4096 B | = | Writer's release-check workspace |
| Encoded-body header allowance | 131072 B | = | Extra wire bytes when decoding |
| JSON depth limit | 64 levels | — | Argument and reply nesting |
| `relay_sends_max`, `relay_positions_max` | 1024, 1024 | — | Outstanding sends and positions |
| `place.http.relay_principal_max` | 5 | — | Held relay positions per Caller |
| Application error status | 422 | — | Generator default |
| `op_record_max` | 16384 B | — | Stored operation metadata including both schemas |
| Reclaim batch, orphan examination limit | 2, 3 | — | Expired rows per scope and entries examined per sweep |
| `retention_ms`, `keys_max`, `principal_keys_max` | explicit | — | Required per keyed operation |

## 1. std HTTP

### HTTP-1: The server, its task group and its limits

`http.serve[S: shareable + send](take ingress: Ingress, c: Clock, tasks: Tasks,
err: Stderr, take cfg: Config, take routes: router.Router[S], take state: S) -> Result[(), ServeError]`
owns the ingress and shares S with handlers. `Ingress` accepts plain listeners,
TLS listeners with an `https.Terminator`, or a channel of single-request exchanges.
Each variant takes an optional per-head source policy. Runner converts its
[Front](../../core/programs/runner/http_front.md) into the exchange ingress.
Independent calls have independent caps. `serve_with_stop` also takes a stop receiver
carrying the deadline. `serve_with_factory[S: send]` gives each admitted connection an owned S. The factory runs under `state_bytes` in the supervisor.

**Handler state.** Every handler receives a read-only view of S. `serve` and `serve_with_stop`
hold one S in one `Arc` ([MEM-15](memory.md#mem-15-arc)) for every
connection, which is why S is `shareable` ([OWN-4](ownership.md#own-4-bounds)): it holds
values and capabilities only, so concurrent handlers read it in place, with no owning
task, channel or copy. State that changes has one owning task. A `Sender` to that task
is a resource and never `shareable`, so such state goes through `serve_with_factory`,
whose factory makes each connection its own sender and shares the read-only part as an
`Arc` field.

```hirsel
type Pages: shareable + send { titles: Map[String, String] }

type Edit: send { title: String, text: String }
type Site: send { pages: Arc[Pages], edits: Sender[Edit] }

fn site(pages: Arc[Pages], edits: Sender[Edit]) -> Site {
    Site(pages: arc.share(pages), edits: channel.sender(edits))
}
```

For contextual promotions, `serve_with_promotion_context` takes one `PromotionConfig`.
Its lifecycle defaults reserve the specified state bytes, reserve zero stream-context bytes
and require no retirement. The connection and stream factories, driver, optional retirement
notification and upgrade factory are named fields. HTTP-15 accounts for the surviving state. A generated handler receives its relay endpoint
in this state.

After the original HTTP child joins, the supervisor checks `needs_retirement` and
schedules `ConnectionLifecycle.retire` when requested, including after a socket transfer.
After a managed stream child joins, the supervisor calls `PromotionConfig.retired`.
WebSocket and CONNECT upgrades follow the protocol-task path. For a contextual upgrade,
`make_session` can place an application per-IP claim in the owned `upgrade.Session.state`.
A refused spawn drops that state. Once admitted, the protocol task owns its cleanup through
startup, cancellation and completion. The built-in socket charge stays on the promoted
slot until the child joins.

TLS is a property of the ingress, not of the state mode. Every form that takes an
`Ingress` serves HTTPS over `TlsListeners` with its own state: `serve`, `serve_with_stop`,
`serve_connection_ingress` and `serve_ingress`. A CONNECT route with per-connection state
therefore tunnels over TLS through `serve_connection_ingress`. There is no separate HTTPS
entry point. A `TlsListeners` ingress uses TLS 1.3 and offers `http/1.1`. Each accepted
socket completes the handshake in its own connection task before its first request.
The handshake runs through the share that `https.terminator` binds. A server over
`Listeners`, `UnixIngress` or `Exchanges` never reaches a TLS key or `Secret[Bytes]`. The handshake
selects the identity matching the
client's SNI, ignoring ASCII case, or the first identity for an unmatched name, absent name
or IP literal. The handshake shares the first-head deadline. Failure closes without a
response. Each key stays in the provider, has `tls_serve` policy and has one shared holder
per connection (8 bytes per identity in the supervisor's state charge). A server
from `https.with_tickets` resumes TLS 1.3 sessions. Its ticket keys belong to the process,
and the supervisor draws a new one every 11 hours as it accepts. HTTPS accepts any
`refuse_max` and skips the plaintext refusal workers.
Excess sockets close without a reply before TLS negotiation. `https.run_ca` mints a P-256 CA
with validity endpoints rounded down to whole seconds. `https.issue` makes a leaf with the
same validity and its own key restricted to `tls_serve`. `https.push_roots` supplies PEM trust roots. Clients
verify dNSName and iPAddress SANs exclusively, including when the common name matches.

One acceptor per listener stops accepting while the supervisor inbox is full. The kernel
backlog holds later connections. The accept queue order applies among accepted sockets. It
refuses a socket if admission would exceed any socket, HTTP, first-phase or per-source cap,
or if spawning its connection returns `Capacity` and the socket cannot wait for room (below).

A connection keeps its slot until its task ends. That is after its peer closes or `linger_ms`
passes when the server closes first, and after the server has read the end when the peer does.
A client that closes and reconnects can therefore arrive before its old slot ends. A socket
that meets a cap waits up to the slot wait for a connection to end that would relieve it. When
one starts closing, the first waiting socket it would relieve waits for that connection's end
instead, however long that takes. A socket whose wait is over is admitted, or refused if it
still meets a cap. At most `min(http_max, sockets_max)` sockets wait, and from one source at
most its per-source cap. Others that meet a cap are refused at once, as are Exchange arrivals.

IP listeners and Front exchanges supply `IpPeer(ip)`. Outside a trusted pending
pool, the server charges this IP immediately. `UnixIngress` takes one owned
`UnixListener` and its source policy. It supplies `UnixPeer` to the resolver
and the handler. Each accepted Unix socket reserves a pending first head
under `trusted_pre_head_max`, or `conns_max` when unset, until the resolver
claims a client IP. IP prefixes apply only to IP peers. Stop closes the
listener. The caller retires the socket node under [NET-13](net.md#net-13-unix-streams).
When the source policy returns an address with a different normalized key, the server checks
the per-IP cap and moves the count before starting the handler. A move above the cap
receives 503. The policy can refuse the head with an HTTP status. Runner's trusted-proxy
policy requires one canonical `X-Forwarded-For` literal from a configured peer.
[Ingress policy](../../core/programs/runner/ingress_policy.md)

A refusal slot buys a static 503 with `Connection: close` and the transport refusal retry delay,
followed by `net.finish`, all by accept + `refuse_ms`, or the end of its wait + `refuse_ms` for a
socket that waited. With no free slot the supervisor discards what has already arrived, up to
8192 bytes, writes the same 503 and closes, all without waiting. With `refuse_max` 0 it closes
without a response. Refusals occupy their own population and never wait on a client in the
supervisor.

When requests arrive faster than the processor can answer them, every reply would come later and
later until no client still waits for it. An `std.http` server therefore limits the work it takes
on. A batch is what one HTTP/1.1 connection, with or without TLS, has sent when the server reads
its next request with no input left. Each batch normally starts at once, also when the processor's
queue never empties, because clients that ask again after each reply keep it full and still get
every reply. When the queue has stood for the overload start time, the server looks at up to 64
batches in each overload count. It counts a client as lost when the client had ended its side
before the handler of one of the batch's requests started and, 20 ms after the connection's last
reply, the socket has no peer any more. A client
that ended its side and still reads is not lost. A socket refused without a free refusal slot
counts too when its client had left. When the sum of lost clients reaches 32, the server sheds load.
The counts go on while the processor's queue is found standing more often than not. The server then
refuses a share of the batches. About once in 1 ms plus the time a new task waits for the processor,
it counts the batches that ran ahead of that task. The share grows while they are more than the
overload target and shrinks while they are fewer, so the server takes on what it can still answer soon.
Each connection applies the share to its own batches: of `n` batches in a row it refuses `n` times the
share, rounded up or down, and the time it was accepted decides where it starts. A client that asks again after a
refusal therefore gets served, and at least one batch in 16 is. Neither a refusal nor a reply
waits for another connection. While the server sheds load, at most 16 new connections wait for
their task to start. A further socket gets the 503 at once. Handlers that wait for something other
than the processor leave its queue short, and then the share goes to zero.

Each request without a body in a refused batch gets a 503 with the transport refusal retry delay
and `Content-Length: 0`, in order, and the connection stays open. A refused request that has a
body, asks for `100-continue` or an upgrade, or closes the connection gets a closing 503. No
handler runs for a refused request. Requests on HTTP/2, HTTP/3 and
Front exchanges are not refused this way.

The server learns that a client has left only when it next reads from or writes to that
connection, which keeps its slot until then. A client that has only finished sending still gets
its replies. The server gives no request precedence by age.

For a Runner Front, intake reserves refusal capacity before it takes ownership of an
arrival. When this capacity is occupied, the upstream owner retains the arrival. If the
opening or session window refuses an accepted eligible request, the Front sends an empty
503 with the transport refusal retry delay by the refusal deadline. On H1 it sends
`Connection: close` and finishes the connection. On h2 it ends the refused stream with
final HEADERS, including when that stream has no DATA credit. A local dial reports
`Http(503)`. A committed response follows its transport's terminal rule.
[Runner Front admission](../../core/programs/runner/RUNNER-SPEC.md#3-sessions-principals-and-frames)

| Population | Admission | Release |
|---|---|---|
| Accepted but awaiting the supervisor | At most `inbox_cap` plus one held per listener | Supervisor takes socket |
| Waiting for a slot | At accept, when a cap is met | A connection it waits for ends, its slot wait passes, or `Stop` |
| Admitted socket | At accept admission | Last connection, stream or protocol task ends |
| HTTP connection | At accept admission | Connection task ends, including overlap at promotion |
| First-phase socket | At accept admission | End of first response, stream handover or upgraded protocol's `Established` (Hello accepted for WebSocket) |
| Stream or upgrade | At promotion, before the head | Group or protocol task ends |
| Refusal | Free refusal slot | Refusal task ends |

The total socket bound is `sockets_max + min(http_max, sockets_max) + refuse_max + inbox_cap +
listener_count`. HTTP-15 gives the logical byte bound. Calls reserve connection bytes at spawn. A socket whose
connection reservation the supervisor cannot admit is refused like any other, and HTTP-12
reports the reservation requested and the bytes available. No promotion depends on capacity
obtained after committing its head.

Cancelling `serve` cancels and joins its children. On `Stop(D)` the server drops its listeners,
admits no new connections or promotions, and forwards the stop to established protocols. Idle
connections close immediately, without a response. Active connections finish their current
exchange and close. A head that arrives whole commits its connection active before the handler
starts, with its route claim if the route is counted. A head that arrives in pieces commits at
its first bytes, and an error reply commits before it is written. The end of an exchange commits
the connection idle. A connection publishes each transition and then reads the stop, and the
supervisor publishes the stop and then reads the transitions. So at least one of them sees the
other, and a connection that becomes idle after `Stop` closes immediately.
Each active deadline, including a one-shot read's, becomes the earlier of its own deadline
and D. A stream finishes its current event and closes. `serve` returns `Ok(())` when its
children end. At D cancellation interrupts outstanding waits, including waits issued with a
later deadline.

### HTTP-2: The connection task

The connection owns both transport halves, obtains a head (HTTP-3) and frames and routes
the request (HTTP-4 and HTTP-11). The selected handler runs in a child under the remaining
`handler_bytes` and the route’s step account. It builds the scoped request from owned
input and offsets. A complete inline body can be read directly from that input. Its cursor
limits partial reads and any later upload loan to the unread payload. Each unbuffered demand
sends a buffer to the connection and receives the filled buffer and decoder result. Both
handoffs precede the next demand. The connection retains the pipeline tail and enforces the
deadline until completion. A child may serve successive requests on this connection, one
at a time, with a fresh byte bound and scratch region each time. A route with a step limit
starts its own child. Success returns the outcome and state. A trap closes the command
sender and the connection joins the failed child. HTTP-7 decides reuse.

A route from `router.direct(handler, steps)` has no child. Its handler cannot wait, takes no
responder and returns `Result[Response, HandlerError]`. It runs in the connection's task under
`isolate`, the remaining `handler_bytes` and a bound of `steps`, and sees a request body only
through `http.inline_body`. A trap, a refusal and a returned error give the reply and the
diagnostic that they give from a child. A reply with a body writer becomes a 500.

`steps` bounds the direct handler's work, not its time. Nothing interrupts the handler: past its
deadline or `D` it runs on, giving way to other tasks at every turn (MEM-30). HTTP-5's deadlines
are checked when it returns, before its result is looked at. An expired handler deadline gives
503 for a reply, a returned error and a trap alike. After `D` the connection closes without a
reply, and `serve` returns only once the handler has.

`router.direct_if_buffered(handler, steps, fallback)` chooses once per request after
route admission and body limits. It uses the direct call above when `body_ms` is nonzero
and `http.inline_body` holds the entire body. Otherwise it runs `fallback` under the raw
handler rules, including `route.steps`. A failed direct call never retries the fallback.
The choice is local to this head, even for consecutive requests on the same route.

### HTTP-3: Head parsing, once and resumable

`http1.resume(b, mut h, mut cur)` on successive fragments returns the same progress and head
as `http1.request` on the same bytes. Across fragment boundaries the cursor retains the
complete lines already parsed. A line is parsed once its LF is in view, so each head byte is
read at most twice and a malformed line is `Bad` when its LF arrives. Framing, ingress, routing and WebSocket acceptance use
that head. Its end marks the first byte available to the next protocol. The parser accepts
LF or CRLF in heads and initial empty lines. It preserves field order and duplicates. `Bad`
gives 400 and `TooLarge` gives 431, except that overflow of the request line alone gives
414. Each closes the socket. [HTTP/1.1 terminal fields](http1-trailers.md) extends
this parsing boundary for chunked messages without adding fields to the head.

### HTTP-4: Framing (RFC 9112 §6, §7)

RFC 9112 §§3.2, 6.1–6.3 and 7.1 define the target forms, message length and chunk grammar.
The following rules select the boundary or refuse the request with a static response and
close. Their numbers also identify the checks used by handlers and bindings.

1. Both `Transfer-Encoding` and `Content-Length` give 400. Hirsel chooses rejection under
   RFC 9112 §6.3 so competing lengths cannot select a different message boundary.
2. Multiple lengths or a list, even of identical lengths, give 400. A single length must be
   decimal and fit the length digit limit. Invalid syntax gives 400. A valid length over the
   route's body cap gives 413.
3. Across transfer-coding fields in wire order, a non-final `chunked`, an empty or malformed
   coding, parameters on `chunked`, or any coding on HTTP/1.0 gives 400. Only after syntax
   and position checks does an unsupported coding give 501. A single `chunked` selects
   chunked framing.
4. With neither field the request body is empty (RFC 9112 §6.3).
5. Chunk lines and data terminators require CRLF. The chunk size must fit the hexadecimal
   digit limit without overflow, and the cumulative decoded size must fit the route. Hirsel
   validates and discards extensions within the chunk line bound.
6. Trailers use the head field grammar and strict CRLF. Their bytes and fields count with
   the head toward `head_max` and `fields_max`. They never appear in the handler's head.
7. A chunk or size failure during a read returns `BodyError` and disables reuse even if the
   handler catches it. An observed body-limit failure forces 413 before the final response
   or handover.
8. Enforce RFC 9112 §3.2's single valid `Host` on HTTP/1.1, including absolute form, where
   the target authority wins. Validate both authorities under RFC 3986 §3.2.2–3. A port,
   when present, must be nonempty decimal, within the port digit limit and fit u16. Invalid
   authority gives 400. CONNECT admits only authority form, `host:port` with a port
   (RFC 9112 §3.2.3); any other CONNECT target gives 400. Authority form on another method
   gives 501. A valid CONNECT with no CONNECT route gives 501 (HTTP-10 CONNECT). Only
   OPTIONS admits asterisk form.
9. Split the path on slash **before** percent-decoding each segment to UTF-8. A decoded
   slash belongs to its segment. Empty, dot and dot-dot segments before or after decoding
   give 400, except the empty final segment of a trailing slash. Routing excludes the raw
   query (B-4).
10. `Expect: 100-continue` sends 100 on the handler's first body read. With no read it sends
    none. Other expectations give 417.
11. The writer owns `Content-Length`, `Transfer-Encoding`, `Connection` and `Trailer`. A handler
    setting them directly gets `HeaderReserved`. Other names, including `Hirsel-*` and
    `Idempotent-Outcome`, are available to handlers. Invalid RFC 9110 §5.1 or §5.5 syntax gives
    `HeaderInvalid`. `header` takes over owned `Bytes` without copying them.
    `ready_fields` makes the same checks once for a set of fields that any number of
    responses share, and leaves out Date. `header_ready` adds one set to a response; its
    lines follow the response's other fields and count toward the same output limit. A
    field that takes a single value (Age, ETag, Server, Expires, Location, Retry-After,
    Content-Type, Content-Range, Last-Modified, Content-Location, Content-Disposition,
    Strict-Transport-Security, Access-Control-Max-Age, Access-Control-Allow-Origin,
    Access-Control-Allow-Credentials) is `HeaderInvalid` when it is twice in a set or in
    both the set and the response, in either order. Any refused field fails the whole
    response. Final status must be 200–599
    (`StatusInvalid` otherwise). These errors become 500 before commit. Only the writer sends 100 or 101. It omits body and framing
    fields on 1xx, 204 and 304, including where a 304 could carry length metadata. HEAD
    sends GET's framing fields and no body. Known-length responses use `Content-Length`.
    An unmeasured response is chunked on HTTP/1.1 and keeps the connection. On HTTP/1.0 it
    has neither framing field, and the connection closes after its body (RFC 9112 §6.3,
    §7.1); a HEAD reply has no body to delimit and keeps the connection. An empty flush is
    not a chunk. A body its writer abandons gets no last chunk, and the connection closes.
    A relayed reply takes its length from the upstream decoder (HTTP-10).
    `response_typed` writes `application/json` into a body before it returns. A body over
    1 KiB is measured first and has its exact length. The response owns those bytes, and they count against
    the memory of its owner until they are sent. Streams use chunked framing on HTTP/1.1 or close delimiting on
    HTTP/1.0, with `Connection: close`.
12. A proxy can refuse a request. If it forwards one, its client must see the direct
    server's answer for the forwarded bytes, without an extra request crossing the message
    boundary.

### HTTP-5: Absolute deadlines

Phase and output deadlines use the monotonic `Clock`. The handler deadline and the relay
lifetime are fixed at head completion. Each granted request-body pull has a fresh progress deadline. Durations below are
relative to the stated start.

| Phase | Start | Duration or deadline |
|---|---|---|
| First head | Accept | `first_head_ms` |
| Idle | End of previous response and its drain | `idle_ms` until first byte |
| Later head | Its first byte | `head_ms` |
| Request-body progress | Granted pull, after Continue | `body_ms`, capped by the handler deadline |
| Relayed response | Complete request head | Listener stream lease, lowerable by the handler |
| Relayed reply body read | Start of the read, after the previous block is written | The reply's `idle_ms`, capped by the relay lifetime |
| Handler | Complete head | `handler_ms`, exposed by `http.handler_deadline(req)` |
| Output unit | Before first send | `write_ms` for the whole response, for one stream event or control item, or since the last delivered byte of a relayed reply's block |
| Drain | Handler returns with unread body | Earliest of handler deadline, return + `body_ms` and return + `drain_ms` |
| Linger | Start of close | `linger_ms` for `net.finish` |

Each read and write carries its deadline. Between successful operations the task checks the
clock again, including when the next operation is ready. Every handler wait uses the
earlier of its own deadline and the handler deadline. Check the handler deadline on return
from the wait. Body reads, runner calls and reads obey this bound. A route's `steps` bounds pure computation (MEM-30). Before commit an expired
first-head, head or body deadline gives 408, and an expired handler deadline gives
503. Both close the connection. A connection that has sent no byte of a request when its
first-head or idle deadline expires closes without a reply or linger. Bytes that arrived
before the close are still read. After commit, timeout closes without another status.

The ingress applies `first_head_ms` from accept to each new HTTP/1.1 connection on both of
its public ports, including port 80 when that port only redirects. The limit is the same
before and after the connection reaches the Front. The ingress limits a TLS handshake to 10
seconds and closes without a response when it fails. If a handshake ends after
`first_head_ms`, the connection gets its 408 at once. A silent HTTP/2 connection closes after
60 seconds without an HTTP/1.1 response.

### HTTP-6: The anchored request and the read buffer

The scoped `Request in buf` anchors `method`, `target`, `path`, `segments`, `query` and
`field` views to the connection's frozen input. Offsets are private. The handler can keep
bytes by copying with `http.copy_bytes`, charged to its scope. The checker rejects a request view
in a sendable outcome, stream or upgrade spec, or producer state (OWN-19–22).

`query_param` appends the UTF-8 value to the caller's `out` and returns whether the name was
present. It follows B-4 for separators and escapes. Absence yields `false`, a bare name or
`name=` an empty value, and a repeated decoded name `Repeated`. Malformed escapes or invalid UTF-8 in a name or the selected value
give `Escape` or `Utf8`.

The request's `scratch: Region` is inside `handler_bytes`. Every handler exit refunds the
whole region (MEM-7–8). A response preserving region data must own a copy. Only between
requests may the connection compact the pipelined tail.

`bearer_token` borrows one RFC 6750 bearer credential. An absent Authorization field
returns `Ok(None)`. Duplicate fields, other schemes and malformed tokens return `Error(())`.
`origin_matches` requires exactly one byte-equal serialized Origin. `read_body` appends the
remaining decoded bytes through EOF to the caller's `out` under the selected route's body limit and the handler's
allocation budget. It uses the same framing, deadlines and 100-continue behavior as `read`.

An arrived body within `body_inline` can be viewed in the request. Otherwise
`body.read(mut b, mut into)` supplies buffered bytes first, then body bytes from bounded
scratch. Bytes beyond its end remain available after the handler returns. Reads never modify
the frozen input.

### HTTP-7: Drain, close and keep-alive

Close after the response if either side requests close, HTTP/1.0 lacks keep-alive, the
response is close-delimited or partial, the outcome is a stream, or framing or a sticky body
error prevents reuse. Otherwise discard at most `drain_max` unread body bytes within the
drain deadline. Larger or late bodies close. When the declared length still unread is already
over `drain_max`, the response carries `Connection: close`. Drain uses fixed scratch, with at most
`ceil(drain_max / I) + 1` reads. Close uses `net.finish` under `linger_ms`. It releases both
halves even on scratch allocation failure. A successful upgrade transfers the socket without
drain or finish.

When `serve`, `serve_with_stop` or `serve_with_factory` serves `Listeners` or a `UnixIngress` and `idle_ms` is longer
than 1 s, a connection that has been idle for 1 s gives up its task. Its socket waits in one
idle set per server, and the connection reservation is refunded. Under `serve_with_factory` the
connection keeps its state value and its `state_bytes` charge while resting and moves that same
state back into the next task; the factory never runs twice for one connection, and the state
drops once on every exit. A new connection that has sent
nothing for 1 s does the same and keeps its `first_head_ms` deadline. The
connection keeps its slot, its source and its idle deadline. When bytes or an error arrive, the
supervisor starts a task for it again, which reads the next head as before. An end with nothing
before it, the idle deadline and a stop close the socket without a task. The supervisor takes at
most one socket between two events and 64 before it lets the ready tasks run. A
connection keeps its task when the set refuses its socket, and all do when there is no set, as
while a recording is made.

A server with an idle set may have less memory than all its HTTP slots need at once. A
connection whose reservation is refused then waits for room, whether it is new or comes from
the set, as long as another task of the server runs whose end can give room. A new
connection takes its slot and waits in the set until it has bytes or `first_head_ms` ends; under
`serve_with_factory` it holds no state while waiting and calls the factory only when admitted. The
supervisor holds the first socket that has bytes and no room, and takes no other from the set
until it has started that one's task. It tries when a task ends and every 50 ms. A socket whose
bytes arrived before the supervisor looked at its deadline is served however long it then
waits, and `first_head_ms` or `head_ms` starts anew with its task. While a socket is held, a
connection gives up its task as soon as it is idle. It does so too while more sockets are open than
the budget has room for tasks, and while a crowd of new sockets still waits for first answers.
Connections that have been answered and wake together are no such crowd. While three quarters of the
tasks the budget has room for run, it does so after 100 ms. To the overload limit of HTTP-1 a held
socket is a standing queue. When the server sheds load, or when no other task runs, a connection
without room gets the 503 of HTTP-12 and closes.

### HTTP-8: One handler at a time, and the pipelining allowance

At most one handler runs per connection. During the handler only its body reads may read the
socket. Buffer at most `pipeline_max` following bytes and parse them only after the current
response completes. Filling that allowance stops reads. A head too large after compaction
gives `TooLarge`.

### HTTP-9: The writer and the committed-prefix cursor

A short successful send commits its accepted prefix. Resume at the first unaccepted byte.
Failure or unit timeout closes without a second response. Flush pending output before a
body, handler or idle wait. The writer's buffer stays within `out_cap` even for a larger
caller-owned body.

When a client has already sent more of its next request, the connection may hold a finished
reply and send it together with the next one, in order. It holds only complete replies of
in-memory bytes, at most `I` bytes in all, in the exchange scratch, and only on a server without
a stop channel, connection plan or trace. The handler of the next request gets one turn. If it has
not finished by then, the held replies go out before the connection waits for it. Before a
direct handler whose step bound exceeds one turn (MEM-30) they go out at once. They also go out
before any read, any route claim, any reply that is not held, and close. The send has its own
`write_ms`. A reply counts as sent only once that send succeeds.

A handler's task that writes its own body (`response_measured`, `response_unmeasured`) gives
each flushed block to the connection. The connection lays the head and the blocks in the same
scratch, at most `I` bytes, and gives the handler one turn. It sends them when the handler has
not flushed again by the end of that turn, when a block does not fit, and at the end of the
body, whether or not the body is complete. Once a millisecond has passed since the body began or
its last such send, it sends a new block before giving that turn. So one send can carry several
blocks, a block leaves before the connection waits for the handler, and a handler that computes
between blocks can delay only a block it flushed within a millisecond of the last send, until it
flushes or waits. A reply with an authorization guard or a release gate sends each block by
itself, as does one sent while body bytes wait in the scratch.

At each ready request batch boundary the connection checks cancellation
(CONC-10).

`Date` uses one wall-clock reading per response head and IMF-fixdate (RFC 9110 §§5.6.7,
6.6.1). If `std.time.from_unix_ms` cannot represent the time, `DateInvalid` precedes any
byte of that field.

### HTTP-10: Outcomes

The sendable `Outcome` variants are `Reply(Response)`, `Stream(stream.Spec)` and
`Upgrade(upgrade.Spec)`. A response owns its status, fields and body: bytes, a body writer, a file span, or an upstream connection to relay. HTTP-9 writes it. A stream or upgrade transfers ownership only
after admission. A refused promotion returns the socket to the connection for a 503 and
close.

A stream carries status, fields, source bounds and the original handler deadline as its
pre-head deadline. The handler encodes a raw producer's `codec + send` state P in the
handover block. Encoded P must fit `state_max` or the handler gets an error before commit.
The connection encodes the head in its existing output buffer and copies it into the
handover block. The group owns the socket before any head byte is written. The producer
decodes P under its own limit. Stream promotion discards the connection's pipelined tail.
HTTP-15 accounts for blocks that survive promotion.

After the request decoder finishes, clean input EOF leaves the promoted response running. A read fault, excess input, a failed write, and the stream deadline still settle their respective owners.

**Relaying a response.** The handler uses `std.http_client` to dial, send and read the
upstream head under the earlier of its own and the handler deadline. It owns the connection
and chooses the downstream status and fields. Before an upstream head, `gateway_status` maps
`Deadline` to 504, `TargetTooLarge` to 414, `FieldsTooLarge` to 431 and other errors to 502.
`preflight` encodes the exact upstream head, generated fields included, before any dial. To deliver a 504 the upstream deadline must leave
room before the handler's 503 deadline.

During a streamed upload, `http.relay_upload` uses the admitted body decoder and one
payload buffer. It receives upstream response heads while the producer reads the
client or writes upstream. A final head cancels and joins an unfinished upload
before returning the response to the handler. The upload writer starts its `write_ms`
progress allowance when it has body data to send and renews it after a successful socket
write. The connection deadline, handler deadline and absolute relay lifetime bound the
upload. Both connections retire after an
early final with unread request bytes. The relay never replays the exchange.

`http.response_relayed(status, take upstream, idle_ms)` makes a reply whose body is the rest
of the upstream response. It requires a fresh response head and a nonzero `idle_ms`;
otherwise it refuses with `InvalidRelay` and drops the connection. The reply owns the
connection as data. The handler sets its fields with `header` and returns it as `Reply`, and
the connection task writes it. Fields undergo HTTP-4(11). `relay_fields` preserves their
order, excluding hop-by-hop and `Connection`-nominated fields (RFC 9110 §7.6.1),
`Content-Length`, `Date` and fields the downstream writer would refuse. Proxy authentication
fields apply to the immediate hop (RFC 9110 §11.7) and are excluded.

The reply's length is the upstream decoder's, read when the reply is made. `ContentLength(n)`
gives n. `Chunked` and `CloseDelimited` give an unmeasured body. `Empty` gives zero, or on a
HEAD exchange the length the head advertised, unmeasured if it advertised none. HTTP-4(11)
frames the reply as any other of that length. A HEAD request or a status without a body sends
the head alone and drops the connection unread. The body bound is the one the handler gave
`finish_request` or `limit_response`.

The connection task sends the head as one output unit. It then reads at most `out_cap`
decoded bytes from upstream into its output buffer and writes them as one block, one chunk
when chunked, and repeats. It reads the next block only after the client's socket has accepted
the previous one, so it holds at most one block beyond the upstream connection's own input
buffer (HTTP-16). Each read has a fresh deadline `idle_ms` after its start. Each delivered
byte of a block renews a `write_ms` allowance. Neither bounds the whole body. Both are capped
by the relay lifetime: `http.relay_deadline(req)`, which `http.limit_relay` can lower, clamped
by stop and binding expiry. A lifetime already ended before the head gives HTTP-5's 503.

Upstream's clean end completes the body. A chunked reply then sends its last chunk under its
own `write_ms`, and HTTP-7 decides reuse. Any other end leaves the body incomplete: an upstream
error or short body, an expired idle bound, write allowance or lifetime, a failed write, a
revoked binding or stop. An incomplete body gets no last chunk, leaves a declared length
unmet, and closes the connection (RFC 9112 §8). Every end drops the upstream connection, which
closes it. A relayed connection is never reused or parked. The relay sends no heartbeat and
adds no field. The client's input is not read during the body, so its loss is seen by a later
write.

A relayed reply is an ordinary reply for admission and hooks. It takes no stream slot and no
group reservation. It holds its route claim, read permit and send credit until the body ends.
`request_done` then sees `Completed` for a whole body, `TimedOut` for an expired bound,
`Draining` under stop and `PeerLost` otherwise. Under `serve_planned` the head's plan and the
connection context stay bound until then.

Fields undergo HTTP-4(11). `relay_fields` preserves their order, excluding hop-by-hop and
`Connection`-nominated fields (RFC 9110 §7.6.1), `Content-Length`, `Date` and fields the
downstream writer would refuse. Proxy authentication fields apply to the immediate hop
(RFC 9110 §11.7) and are excluded.

**Local range sources.** `http_range.serve_source` accepts a single `If-Range`
whose value matches the strong ETag or the source's `last_modified` at whole-second
precision. Supply a timestamp only when it is a strong validator. The server emits
it as `Last-Modified` and parses HTTP-dates with `std.http_date`. Weak tags, invalid
or repeated validators, mismatches and dates without a source timestamp select
the full representation (RFC 9110 §13.1.5).

**Stored objects.** `s3.serve.serve` in the [`hirsel.ai/s3`](https://github.com/hirsel-lang/s3) package accepts the route's access decision. `Denied` gives
403 before any store request. Only `Granted(key)` carries a key. A GET with exactly one
`Range` may select one byte range (RFC 9110 §14.1.2). Unit names ignore ASCII case,
surrounding blanks are allowed and positions saturate at the largest u64. Ignore malformed,
reversed, other-unit and multiple ranges, serving the whole object. For `If-Range` a
matching strong ETag keeps the range. A weak tag, HTTP-date or mismatch selects the whole
object (RFC 9110 §§8.8.3.2, 13.1.5).

The earlier of the `open_ms` deadline and the HTTP-5 handler deadline covers lane admission
and the reply wait for both `object.open` and `object.stat`. `object.open` includes Range in the
signed GET. At the store's head it returns `Ready(part, connection)` with the status, half-open
span, size and ETag, or `Unsatisfiable` for 416. A 206 span inconsistent with the request and
reported size, or a 200 without Content-Length, gives `Malformed`.

| Result | Downstream answer |
|---|---|
| Whole object | 200 |
| Satisfiable range | 206 with `Content-Range: bytes first-last/size` |
| Unsatisfiable | 416 with `Content-Range: bytes */size`, size obtained by HEAD |
| Missing key | 404 |
| Store deadline or other failure before the head | 504 or 502 respectively |

Both 200 and 206 advertise `Accept-Ranges: bytes` and the store's ETag. Only `Content-Type`
and `Last-Modified` are also copied. The relay's data credits bound body storage
independently of object size.

**Upgrade.** Only the requested upgrade may be returned. Refuse a request with a nonzero
Content-Length or any Transfer-Encoding with 400 before invoking the handler. `Taken`
transfers both halves and the read buffer with the exact bytes after `head.end`, plus the
encoded 101 head. An encoded target carries the route's bounded codec argument. For a
contextual target the supervisor calls the session factory with the route's chosen key and
the originating connection's retirement value after finding a slot. The factory may refuse
or return an owned `S: send` and a plain `fn(take Taken, take S)`. The supervisor
moves them into the protocol task with CONC-3. Refusal returns the socket for a 503.
The protocol task must fit its declared `bytes n` before the
first 101 byte. `upgrade.start` writes the whole 101 under one unit deadline, then yields
the halves and tail. An incomplete 101 closes the socket. The runner's `GET /hirsel` is a
raw upgrade route. The session's `hello_ms` starts at the 101. HTTP-1 governs both socket
slots.

**CONNECT.** Register a host and port with `router.add(mut b, "CONNECT", "example.com:443", take route)`.
Bracket IPv6 addresses. Exact authority matches ignore ASCII case and take precedence over
the fallback pattern `*` in either registration order. Set `upgrade_bytes` for a tunnel.
Without a matching route a valid CONNECT gives 501. The handler reads the
target with `http.connect_target(req)` (host, with IP-literal brackets removed, and port)
and the request fields with `http.field`. It refuses with any non-2xx `Response`, after
which the connection stays HTTP. It accepts by returning
`Upgrade(upgrade.tunnel(req, reserve, take session)?)`. A 2xx `Reply` or a `Stream` on
CONNECT is a handler error and gives 500. Std never dials the target and relays nothing.
The session owns the tunnel socket and dials with its own `Net` grant.

Acceptance is an upgrade whose head is `HTTP/1.1 200 OK` with the spec's fields and
`Date`. It has no `Content-Length`, no `Transfer-Encoding` and no body (RFC 9110 §9.3.6).
CONNECT content has no defined meaning, so a nonzero `Content-Length` or any
`Transfer-Encoding` gives 400 before the handler. Everything else follows Upgrade above:
admission against `upgrades_max` before the head, a refused promotion's 503, the route's
`upgrade_bytes`, `state_max` for the encoded argument and the session's bounds. The
session's first `upgrade.read` returns the bytes the client sent after the request head,
in order. After the 200 the connection never returns to HTTP.

#### WebSocket origin policy

Under SPEC-RULE-1128, `std.wsock.Config.origin` and `std.http.websocket_upgrade`
use the same [origin policies](../../core/std/api/http_origin.md). `native_origin()`
permits an absent Origin only. `any_origin()` accepts absence or a single field.
`custom_origin(check)` passes the optional borrowed value to the caller.
`granted_origin()` accepts a single canonical HTTPS origin, including IP literals
and explicit `:443`. A grant verifier can compare `canonical_origin` with the
origin bound to the grant before upgrading.

`origin_policy(entries, require_origin)` matches serialized origins with ASCII
case folding and exact port spelling. A malformed entry returns its index.
`*` matches any supplied value. A host wildcard in `https://*.example:443`
matches one or more labels below `example`. A missing field passes a list
only when `require_origin` is false. Repeated fields and denied origins get
403 before 101. Absence of Origin establishes no identity. Wire takes an
explicit upgrade credential, never an ambient cookie or forwarded identity.

Runner checks a supplied Origin on the Wire manifest against the configured
policy. A permitted page can preflight a GET with `Authorization`. A manifest
read by that page checks its credential independently of the next upgrade.
A GET or HEAD without Origin reads the running Place's public description.
The response carries `Cache-Control: no-store`. Ordinary HTTP handlers own
their cookie sessions, cross-origin policy and request forgery checks.

### HTTP-11: Router and raw handlers

A raw handler receives the scoped request, `scratch: Region`, a mutable `Responder` and
state S, and returns `Result[Outcome, HandlerError]`. HTTP-2 states what a direct
handler takes and returns. Its authority is its arguments
and S (CAP-3). Shareable state may contain immutable data and grants such as `Dir`.
Move-only listeners and `Latest` remain with their owner. Sending a channel sender does not
confer shareability.

`router.add` registers a method and pattern, and `router.build` returns an immutable
`Router[S]` or `RouteConflict`. Match HTTP-4(9)'s segments: literals, whole-segment `{name}`
captures, and optional final `{name...}`. The most specific pattern wins, including a
literal match over a capture. Overlapping patterns for one method with neither more specific
fail build in either order. Raw and generated routes share this check.

`http.serve_planned` reads one immutable `Arc[P]` from the application's `Latest[P]`
when a complete head arrives, before source attribution. Both the router and the handler
state come from that plan. A promoted stream or upgrade retains the same plan until its
owner finishes. Each subsequent head on a keep-alive connection takes a fresh snapshot.
The listener retains its source policy, pre-head limits and socket counts across publication.
A new route limit counts outstanding claims for the same registered method and pattern
across plan generations.

A planned handler's state is `PlannedState[S, C]`: the head's `Arc[S]` beside the
connection's own `C: send`. The supervisor makes `C` once per admitted connection under
`connection_bytes`, the connection carries it across heads and publications, and between
heads the connection holds `C` alone, so an idle connection pins no plan generation.
`request_done` sees `C` after each request ends on the wire, once the head has dropped its
plan and router, so a waiting hook pins no replaced generation. A promoting head runs it
with `Transferred` before handing over `C` and its plan. A promoted stream
or upgrade holds `C` and the head's plan until its owner ends, so `C` lives as long as
the socket; the stream and session factories borrow `C` mutably before the owner starts.
`C` is guarded wherever it is: between heads, while bound into a head's state (including
inside the handler's task), and in the promoted owner. When `retire_connection` is set,
each guard sends `C` home to the supervisor when dropped, whether its holder returned,
trapped or was cancelled at the stop deadline. After the connection and any promoted owner
have joined, the supervisor runs `retire_connection(take C)` in the slot's retirement task,
the same mechanism and deadline as `ConnectionLifecycle.retire`; the slot is held until the
hook returns. Without the hook, `C` drops with its last holder.

An unknown path gives 404. A known path with an unrouted method gives 405 with `Allow`
listing the routed methods. HEAD prefers an explicit HEAD route and otherwise runs GET with
its body suppressed. `OPTIONS *` gives 204 with `Allow`. CONNECT routes appear in
`Allow` only for `OPTIONS *`.

### HTTP-12: Errors are values

The serving entries take a `Stderr` grant. If the server refuses the handler scope
before route selection, it sends an empty 503 and closes. If a selected handler fails
before the first accepted byte of the final head, it sends an empty 500 and closes.
This includes a trap, byte or step exhaustion, and returned handler errors. A complete
interim 100 leaves the final response available. A partial interim write closes.
HTTP-5 governs expired deadlines. Cancellation closes the transport.

After any final-head byte, including a 101 prefix, failure closes the transport. A failed
chunk producer leaves its accepted chunks unterminated. The owner finishes the wire before
reporting the registered method and route pattern, the ordered causes and their sites, or
the refused limit and counts. A 413 names the limit that refused the body, as in
`POST /upload knob=body_max limit=<bytes> amount=<bytes>`, with `knob=chunk_work` for a
route's chunk framing allowance. A preselection diagnostic identifies the admission phase.
A refused connection reservation reports
`HTTP connection admission requested=<bytes> available=<bytes>`. The supervisor offers it to
the one-slot report channel without waiting, so acceptance never waits for logging and a
refusal arriving while that slot is full is not reported. When an accept returns `Exhausted`,
the acceptor retries every 50 ms and offers one `HTTP accept exhausted` line to the same channel
until it accepts again.
Request data and application failure text stay out of the diagnostic.


### HTTP-13: The SSE encoder (WHATWG event stream)

`sse.event(out, name, id, data)`, `sse.comment` and `sse.retry` append bounded WHATWG
events. An event name or ID containing CR or LF, or an ID containing NUL, gives
`SseError.Field`. Data must be UTF-8. Encode each line (CRLF, CR or LF in the input) with
the prefix `data: ` and LF, then write the terminating blank line. Rejecting invalid IDs at
append prevents emitting an ID that an HTML reader would ignore. An event over the buffer
bound gives `TooLarge`. Any error leaves the entire buffer byte-identical. Control items
occur only between events. HTML §9.2.6 governs delivery at a truncated event.

`std.sse` also provides bounded EventSource decoding (`sse.decoder`, `sse.feed`,
`sse.finish`, `sse.last_event_id`, `sse.retry_ms`) and `sse.head_defaults` for streamed
response heads ([`std.sse`](../../core/std/api/sse.md)).

### HTTP-14: Static asset manifest

The [`hirsel.ai/assets`](https://github.com/hirsel-lang/assets) package implements static asset
serving on top of `std.http`. An asset manifest indexes regular files in a directory at startup.
Static responses send `X-Content-Type-Options: nosniff`. The server selects the
media type by suffix. A library cannot supply a response header. For package
companions, `.js` and `.mjs` use `text/javascript`, `.wasm` uses `application/wasm`,
`.css` uses `text/css`, `.json` uses `application/json`, `.wgsl` uses `text/plain`,
`.woff2` uses `font/woff2`, `.png` uses `image/png`, `.webp` uses `image/webp` and
`.bin` uses `application/octet-stream`. The application chooses the exposed paths.
Preserve library bytes and relative paths when preparing HTML assets.
A precompressed `.gz` sibling supplies the gzip
representation for a compressible file. The connection streams the selected span under the
read-only directory grant with bounded memory. A response's `Content-Length`, ETag and body
describe one version of the file, named by its size, modification time and inode. A file whose version
changed since indexing is hashed again for the request and served under its original name. Its
fingerprinted name then receives 404. A version change after the head is chosen gives 500 before
the head is sent, and one during the body ends the connection. The caller states how the files can
change. `InPlace` files are copied before they are sent. `ReplacedOnly` promises that every change
renames a new file over the old one, and the server may then send the file's own pages: editing or
truncating such a file in place can put changed or zeroed bytes into a reply of the declared length.
Choose `InPlace` when unsure. Select a representation with `Accept-Encoding`, send `Vary: Accept-Encoding`
and use its quoted SHA-256 hex digest as a strong ETag.

A directory manifest has a mount prefix of decoded path segments. Match the prefix segment by
segment after HTTP-4 target validation, then look up the remaining segments relative to the
directory. At the mount root, serve `index.html` (or `200.html` if absent); for unmatched
extensionless non-dotfile routes under the mount, serve `200.html` (or `index.html` if absent)
with `no-cache`. A path outside the mount or without an asset or fallback match receives an empty
404.

A matching `If-None-Match` gives 304 before range processing. Advertise `Accept-Ranges: bytes`.
For GET, resolve a single byte range against the selected representation. A satisfiable range
gives 206 and its inclusive `Content-Range`. An unsatisfiable range gives 416 and
`Content-Range: bytes */length`. Ignore malformed and multi-range fields and a nonzero suffix on an empty representation. Apply a range
conditioned by `If-Range` only if the field matches the selected strong ETag.

A fingerprinted name has the form `name-<first 8 hex of identity digest>.ext`. Its cache
policy is `public`, the fingerprinted asset lifetime as `max-age`, and `immutable`. Other
names receive `no-cache`. For each HTML entry, the build-time asset preparation tool resolves
the transitive static ES module graph, rewrites static module references and the entry's import
map to fingerprinted aliases whose digests cover the rewritten bytes, and injects
dependency-ordered `modulepreload` links into the HTML head.

### HTTP-15: Ownership inventory

Logical charges follow MEM-19, MEM-20, MEM-24, MEM-26 and CONC-4. Use the
[MEM-24 task and channel charges](budgets.md#mem-24-logical-charges): `T(r)` excludes the
reserved limit and includes an r-byte result. `ch(cap, item)` prices a channel of that
capacity and item size. Kernel descriptors, buffers, provider memory and call stacks lie
outside the account. The following quantities bound overlapping lifetimes, including a
promotion while the connection still owns its slot.

| Reservation | Contents and release |
|---|---|
| 1, 7, 7a · Fixed supervisor | Task, event inbox, router, config, one waiting-socket entry per HTTP slot, a count per source with two entries for each HTTP, stream and upgrade slot, two sets of HTTP slots at one bit per slot, `T(0) + 64` per acceptor and `refuse_max × R` at serve, refunded at stop. The idle set costs 128 bytes, 408 for each HTTP slot, `ch(1, u64)`, `T(0) + 64`, one resting-state slot per HTTP slot, the phase each connection publishes at one Latest per HTTP slot with two shared phase values, and `ch(max(http_slots, 1), (u64, state_handle))`. A refusal worker costs `R = T(0) + 64 + I`, and refusals without a slot share one buffer of `I`. The overload task costs `T(0) + 1024`, with `ch(1, notice)`, channels of 64 and 32 notices for the overload count, a channel of one notice per HTTP slot, and one shared flag. Diagnostics require one worker with a 256-byte formatting allowance and a one-slot report channel. One 32-byte cause cell funds the isolation of each connection factory call (FAIL-16). The supervisor calls factories one at a time, so one cell suffices, and the cell is refunded or reused once the call ends. |
| 2–6, 9a–9b · Connection C | `T(0) + B_r + round8(out_cap) + I + J + H + W + ch(1, reply) + ch(1, demand) + ch(1, pull) + handler_bytes + max(X, P)` across exchanges. `B_r = round8(head_max + pipeline_max + body_inline)`. H holds the first 64 field spans inline. Additional fields remain in the input block. `ch(1, reply)` is the channel that answers the claims of counted routes. W is the block of the input carrier and decoder cursor, with its two shared cells. The demand and pull channels between connection and child stay for the next exchange. Body, drain, finish and held replies share one scratch allowance. P is the promotion reservation: the block of the request to the supervisor and its reply channel. |
| 8–9 · Handler | X funds the job block, the task and one slot each for dispatch and completion. The slots move the state handle, the head's block and the job block. The job block carries the request, the channel ends and then the handler outcome, which stays in place. The connection allocates it, so it does not count against `handler_bytes`. After ordinary reads, the job returns both empty body channels for reuse. The normalized target draws on `handler_bytes` and the child gets the balance. Before publishing a reusable result the child refunds unused bytes to the connection. The next dispatch funds a new bound, so refunds for earlier results cannot enlarge that bound. It returns state on success. The connection funds the failure write independently. Measured response callbacks remain in the child’s account through their last flush. |
| 13c · Stream handover | The handler funds one block of `round8(out_cap + state_max)` for the head and encoded state. The charge survives until the writer copies the head and the source releases the block. |
| 13d · Relayed reply | The handler funds the boxed upstream connection from `handler_bytes`, including its wire buffer, final-head storage (HTTP-16), authority and encoding buffer. It stays charged there, as an owned reply body does, until the connection task drops the reply at the end of the body, before the next head is read. |
| 10–13b · Stream group S | Admit before head commit and release at group end. The sum in §2 includes every child, credit and control slot. |
| 14, 14a · Subscription and one-shot frame | Publisher's session budget pays for held content until retirement (§2, B-11). `reads_max` bounds waiting reads. |
| 14b · Release fences | Each read or group funds its root, first `Arc[Fence]` and two handles. At `Joined` the publisher reserves two further `Arc[Fence]` and one `Arc[u64]` on its ledger. The writer shares the Place's round register (runner §3). |
| Upgraded task U | The transport owner reserves a close buffer, a one-slot start channel, a one-slot socket reply channel and `T(0) + n` for the protocol child. The child decodes before requesting the 101 and receives the socket after the complete head. |
| 15 · Upgrade handover `W_u` | At most `B_r + round8(out_cap) + round8(state_max) + upgrade_retained`. Charge transfers to the supervisor at connection exit. Free the 101 head when written and the buffer when dropped. `state_max` bounds either the encoded argument until decode under n or the session factory's new allocations until drop. `upgrade_retained` covers existing handler or connection allocations the session can keep after connection exit (MEM-20). Application-funded world channels continue to use their own reservation. |
| 16–16c · Relay | B-8 specifies admission and refund for each relay charge. |
| 17 · Keyed claims | K-7 prices Store rows and K-8 the recovery queue. |

At the population caps the server byte bound is
`fixed + http_max × (C + F) + streams_max × max(S + W_s + F_s) + upgrades_max × (U_max + W_u)`.
The supervisor funds the connection factory's `F = state_bytes + round8(size(S))` per slot and the stream
context factory's `F_s = stream_bytes` per stream that needs it. Each factory term is zero
when that factory is unused. Take the stream maximum over admitted route kinds. For each, `W_s` covers the
surviving charge in row 13c, bounded by `handler_bytes`. The connection
reservation covers those blocks while its slot is occupied. After exit the supervisor
covers them even when a new connection uses the slot. `U_max` includes the largest protocol child allowance among upgrade routes.

**Connection factory failure.** The supervisor calls each connection state factory, such as
`serve_with_factory`'s `make_state` or a connection plan, inside
[`isolate`](failure.md#fail-16-isolation) and funds the call itself. It reserves the
cause cell first, then admits the factory's allowance F. Three outcomes decline only that socket: a
refused cell, a refused allowance, and a failure that `isolate` catches inside the factory, such as
exhausting the allowance or calling `fail`. A caught failure inside the factory always refuses the
socket immediately; a refused reservation waits for room when the server has an idle set and
another task runs (HTTP-7), and otherwise refuses the socket like any other. The listener, every other connection and later
admissions continue. A refused reservation never enters the factory. A caught failure cleans and
refunds the factory's allocations. Its other effects persist, including sends, cell and log
writes and provider operations (FAIL-16). `isolate` does not catch a `Cancelled` failure or a run
stop. Either one still ends the supervisor and cancels its connections.

### HTTP-16: Client response body storage

`std.http_client.read(mut connection, mut into)` appends decoded response payload to the
caller's existing `Bytes` capacity. A zero-byte result marks the end of the response, and a
full buffer can receive it. If payload remains, a full buffer returns `NoSpace` without
consuming that payload, and the caller can resume with spare capacity. A chunked or
close-delimited response may have to receive framing or one byte first.

The connection reads chunk framing in batches into its wire buffer. It copies payload
that arrived during a head or framing receive once. With a known payload window and no
staged bytes left, it receives directly into the caller's allocation, bounded by the spare
capacity and the remaining payload in that window. Close-delimited bodies use the remaining
decoded-body limit and require transport EOF. Data staged beyond the body remains available
for the next response on this low-level connection. Reads neither grow the caller's buffer
nor require admission. Its payer keeps the charge. The wire buffer starts at I and may
grow to `http1.HEAD_MAX`. The connection reserves that ceiling for final-head storage.

### HTTP-17: Client request bodies

```hirsel signatures std/http_client
pub type Coding: key + send = Raw | Form
pub type Segment: send = Plain(Bytes) | Sealed(Secret[Bytes], Coding)
pub type RequestBody: send = Fixed(u64) | Chunked | ChunkedTrailers(http.TrailerPlan) | Segments(List[Segment])
```

Use `request_limits()` for the default request head of 8192 public bytes and 64 fields.
Set `head_max` and `fields_max` independently on `Limits.request` for pooled requests,
or pass the record to `set_request_limits` on an idle connection. Count every emitted
field, including Host and generated framing. The standalone `encode_request` uses its
output capacity and the supplied field limit. `preflight` takes the same request limits.
Response parsing still uses the storage of `http1.Head` (HTTP-16).

For a tunnel, send CONNECT with an authority-form `host:port` target and `Fixed(0)`.
The target supplies Host and the client omits Content-Length. On a 2xx reply,
`finish_request` ignores framing fields and stops at the end of the head (RFC 9110 §9.3.6).
`take_tunnel` consumes the connection, returning its read half, write half and any bytes
already received after the head. Consume those bytes first. The connection cannot return
to HTTP reuse. Other statuses retain HTTP response framing.

For other methods, `Fixed(n)` writes `Content-Length: n` and requires exactly n plain bytes. `Chunked` sends
one chunk per `write` or `write_segments`, ending with `finish_request`. `ChunkedTrailers(plan)`
sends a chunked HTTP/1.1 body whose terminal fields are declared by `plan` and written via
`finish_request_trailers` (or ended with no trailers via `finish_request`; see
[HTTP/1.1 trailers](http1-trailers.md)). `Segments(list)` passes a whole body to `start`,
followed by `finish_request` with no write. `write_segments` on `Fixed` gives
`InvalidRequest` and `write` on `Segments` gives `State`.

`Plain(bytes)` sends the given bytes. `Sealed(secret, Raw)` emits secret bytes only at the
sink. `Sealed(secret, Form)` form-encodes a value using the URL serializer (§5.2). The
caller supplies the names, separators, encoded plain values and Content-Type. A protected
header or body segment requires the matching TLS-5 transport use. `tls_send(name)`
authorizes a verified TLS stream, while the exclusive `tcp_send` use authorizes plain TCP.
A denial gives `Write(Denied)` before any bytes of that operation reach the wire. A refused
start or segmented write makes the connection unusable.

For `Segments`, the length is the sum of all encoded segment lengths. Without a secret the
client writes it and sends from caller storage over any stream. With a secret, one
`tls.send_secret` or `tcp.send_secret` covers the head, protected headers and body. Its kind 2 mark covers the whole
body, including a trailing secret. For chunked writes a kind 3 mark covers the chunk data. A
chunk with no nonempty plain contribution gives `InvalidRequest` before sending: the secret
may encode to zero bytes, which would end the body.

The head and the plain parts of a protected request or chunk must fit the client secret
encoding buffer before output: an overlong request line gives `TargetTooLarge`, overlong
fields give `FieldsTooLarge`, and overlong plain body parts give `TooLarge`. Protected bytes do not count against its
capacity. Neither a secret's length nor the computed length reaches the program, a render or
an error. Request and error renders show method, target and fields, substitute `[secret]`
for each protected value and omit the body.

### HTTP-18: Client fetch, redirects, decoding and reuse

A hop of [`std.http_client.fetch`](../../core/std/api/http_client.md#fetch) sends one request
and receives its final head. Origins compare scheme,
ASCII-lowercased host and effective port (RFC 9110 §§4.2–4.3). Each hop leases a connection
for that origin, uses `start` and `finish_request`, and shares the fetch's absolute deadline
through DNS, connect, TLS, redirect drain and every final `fetch_read`. Every wait observes
cancellation.

**CONNECT authentication.** An HTTP or HTTPS proxy URL with a login sends Basic
on CONNECT by default. With `proxy_challenge_basic`, send an anonymous CONNECT first.
On 407, read the Proxy-Authenticate challenges (RFC 9110 §11). Negotiate, NTLM
and Digest take precedence over Basic and give `Proxy(UnsupportedAuth(name))`.
If only unrecognized methods are offered, report a token of at most 32 bytes.
Never include parameters in the error. A missing or malformed offer, no login
or a second 407 gives `Proxy(AuthRequired)`.

For Basic, retry once within the same deadline. Reuse the connection only when
the reply permits persistence, consumes exactly its framing and fits the CONNECT
limits (16384 bytes of decoded body and the same head and trailer budget).
Otherwise reconnect to the same proxy address with the same TLS checks.
SOCKS authentication is unchanged.

**HTTPS proxies.** A pool fixes the proxy endpoint, credentials, trust and bypass rules.
Only connections in that pool can be reused. For an `https://` proxy, negotiate HTTP/1.1
over verified TLS to the proxy, then issue CONNECT for the origin host and port. The proxy
login belongs only on CONNECT. Fetch removes any caller-supplied `Proxy-Authorization`
from origin headers. CONNECT carries no origin headers. A successful response ends at
the header boundary. Buffered bytes beyond it give `Proxy(MalformedResponse)`.
Use that stream for HTTP or [start a second TLS session](tls.md) for HTTPS.
Both sessions use the proxy port for authority checks and share the dial deadline with
DNS, TCP and CONNECT. Any socket ceiling must allow TLS tunnelling. A failed handshake
consumes the connection, so retries open a new one. A handshake failure gives `Proxy(Handshake(e))` for the proxy
and `Http(Connect(e))` for the origin. Timeouts and cancellation retain `Http(Deadline)`
and `Http(Cancelled)`.

The outer handshake uses the pool profile by default (`PublicWeb1` for
`pool_with_tls_proxy`). Set `proxy_profile` on the route to select it independently,
including when presenting a certificate. The outer handshake uses depth 8. When
presenting a certificate it requires TLS 1.3 and a certificate request. A bypass
uses the pool profile directly.
The nested origin session uses the profile supported by `tls.connect_over` and
`tls.connect_over_presenting`, currently `PublicWeb1`.
The ordinary proxy pool uses the same trust for both sessions. `pool_with_tls_proxy`
requires an HTTPS proxy (`ProxyScheme` otherwise) and accepts independent proxy trust
and a proxy-only client identity. The identity must cover the proxy name
(`ProxyIdentity` otherwise). It is kept apart from the origins' identity table: the
proxy is never offered an entry of that table, and an origin is never offered the
proxy's identity, also when both have the same host name. Origins select from their
table whether they are proxied or bypassed (client identity, below). A proxy that
refuses the client's certificate gives `Proxy(Handshake(Tls(Protocol(d))))`, also when
its alert arrives in place of the CONNECT reply.

**Redirects.** The pool binds
[`host.http_client.redirects`](../operator-settings.md#host-http-client-redirects) when it opens.
`Return` follows none. `Follow(n)` permits n redirects. A further one,
including a loop, gives `TooManyRedirects`. A followable status needs exactly one `Location`
resolvable against the current URL (RFC 9110 §10.2.2, RFC 3986 §5). Repeated Location or an
unusable target gives `Location`. Absent Location or a status other than the five below
returns the response.

| Status | Method on next hop | Body |
|---|---|---|
| 301, 302 | POST becomes GET, other methods stay | Drop when method changes, otherwise resend |
| 303 | GET, except HEAD stays HEAD | Drop |
| 307, 308 | Same method | Resend |

Dropping a body removes `Content-Encoding`, `Content-Language`, `Content-Location`,
`Content-Type`, `Digest` and `Last-Modified`. The writer supplies framing fields. Drain the
redirect body up to `REDIRECT_DRAIN`. At a clean boundary, reuse for the same origin or park
for its own origin. Otherwise close.

On a change of origin, including a downgrade, `redirect_credentials = Strip` permanently
removes all `Protected` fields and every Authorization or Cookie field, case-insensitively.
`Forward` preserves them. Proxy-Authorization stays confined to the proxy.
Independently, `redirect_sealed = Refuse` returns `CrossOriginSecret` before replaying a
`Sealed` body across origins. `Replay` permits resending it. The defaults are `Strip` and
`Refuse`. Neither option changes method rewriting, route checks or TLS-5 sink authority.

**Retry-After.** The default `Ignore` leaves redirect timing and response statuses alone.
`Honor(max_ms, retries)` waits for a single valid delay-seconds or HTTP-date on followed
redirects and retries GET, HEAD, OPTIONS or TRACE after 429 or 503 at most `retries` times
across the fetch. Only a valid single field triggers a status retry. A wait above
`max_ms` or reaching the absolute deadline returns the response instead. The wait
starts at the head and releases the lease while asleep. Guarded requests and streamed
uploads return the response to the caller.

**Coding.** When [`host.http_client.decode`](../operator-settings.md#host-http-client-decode)
is true, the caller supplies neither Range nor Accept-Encoding,
and the method is not HEAD, offer `gzip, zstd` at each hop. Decode the final
response as follows (RFC 9110 §8.4).

| Content-Encoding | Result |
|---|---|
| Absent or identity | Payload unchanged |
| gzip or x-gzip | Decode consecutive RFC 1952 members. Trailing non-member data gives `Coding(Flate(TrailingData(offset)))`. |
| deflate | Require the RFC 1950 zlib wrapper. Raw DEFLATE gives `Coding(Flate(Header))`. |
| zstd | Decode frames and skip skippable frames. An excessive window gives `Coding(Zstd(WindowTooLarge(asked)))`. |
| Other, including a list | `Coding(Unsupported)` |

A caller supplying Accept-Encoding receives the encoded body and `fetch_coding = None`.
HEAD, 204 and 304 supply no body to decode. The decoded byte limit is
[`host.http_client.body_max`](../operator-settings.md#host-http-client-body-max), which replaces
the caller's default when supplied. The encoded byte limit is
`body_max + 5 × ceil(body_max / 65535) + encoded-body header allowance`, including inputs
that produce no output. The block term prices a stored DEFLATE block (RFC 1951 §3.2.4).
Crossing either byte limit gives `Http(TooLarge)`. The Zstd history is bounded by
[`host.http_client.max_window`](../operator-settings.md#host-http-client-max-window). On returning a decoded response, admit its decoder and I-byte input
buffer. It writes into the caller's spare capacity and refunds both at drop. Undecoded
bodies follow HTTP-16.

**Pool authority and admission.** `pool(n, c, tasks, trust, profile, cfg)` holds the Net, Trust and TLS profile. Every HTTPS dial uses the selected profile, including redirects, retries and dials with a client certificate.
The pool cannot be sent. Its sendable `Client` carries a coordinator handle, Clock and
Limits. `share(cl)` adds a handle to that same coordinator without allocating. The pool
owner controls its lifetime, and all client handles use the same slot and waiter limits.
A lease holder does its own socket I/O. Each dial, leased connection or idle
connection owns one [`host.http_client.conns_max`](../operator-settings.md#host-http-client-conns-max)
slot from dial start to close.

Serve the oldest waiter first. Prefer the most recently parked connection of its origin.
Otherwise dial in a free slot, or close the least recently parked connection of any origin
and dial there. With no slot, wait. Close connections idle at least
[`host.http_client.idle_ns`](../operator-settings.md#host-http-client-idle-ns), including when
the pool receives no new requests.
A full [`host.http_client.waiters_max`](../operator-settings.md#host-http-client-waiters-max)
queue gives `Busy` immediately. Expiry while waiting gives
`Http(Deadline)` at the deadline, without waiting for pool traffic. A pending dial never
prevents serving another ask with an available slot.

Dial under the pool's reservation and the ask's deadline. Try up to `ADDRESSES` addresses in
resolver order, and use the origin host as the HTTPS name. `Limits.family = Some(IPv4)` or
`Some(IPv6)` filters every direct dial to that family. A numeric host of the other family
returns `NoAddress` before a socket is opened. A name with no selected-family address also
returns `NoAddress`. With a family chosen, `localhost` is that family's loopback address and
isn't looked up. The same choice filters the proxy address when a route is used, and is
applied again for every redirect. `PoolSettings` does not override this caller-owned choice.
Every client handle from one pool carries the same choice, so an idle connection cannot have
the other family. Resolver output is capped at `ADDRESSES` before filtering, so a response
longer than that cap can hide a selected-family address that appears later.
Report the dial error to its asker. If the asker cancels, park a successful dial.

Park only when the body ended cleanly, reuse is allowed and no staged bytes follow it. Extra
bytes close the connection. On leasing an idle connection, a readiness poll at the current
pool time finding data, end or error closes it and proceeds to the next candidate.
`fetch_read` parks at body end. An uncoded body with no payload (HEAD, 204, 304 or zero
Content-Length) parks before `fetch` returns. The response retains its head.

Dropping an unparked lease closes and releases its slot. Dropping an unread response never
waits, allocates or fails for capacity, including when the pool has stopped. Dropping the
pool cancels dials, closes idle connections and answers current and future waiters `Gone`.
Leased responses remain usable.

**Charge.** Before creating the channels or spawning the coordinator, pool construction
admits the combined charge under the current limit. The charge includes the coordinator,
a dial and connection reservation per slot, the ask and return channels,
and the idle, dial and waiter tables. The coordinator waits for requests until the earliest
waiter or idle deadline using its own timer slot. A dial's reservation includes workspace and trust-root
copies. A budget refusal creates neither channels nor a coordinator.
[`pool_bytes(trust, cfg)`](../../core/std/api/http_client.md#pool-memory) returns that
charge from the calculation construction admits, so funding exactly that amount opens the
pool and one byte less gives `Budget` with that amount requested. With `N = conns_max`,
`Q = waiters_max` and `r = round8(len(roots))`, or 0 for `System`, the charge is
`T(W) + ch(max(Q, 1), ask) + ch(N, return)`, where
`W = N × (2 × HEAD_MAX + 24576 + round8(request.head_max) + 2r + boxed(bytes[Connection])) + seq(idle, N) + map(site_key, 8, max(4, 2N)) + seq(dial, N) + seq(waiter, Q)`
in MEM-24's recipes over the pool's item and entry sizes. For `pool_with_tls_proxy`,
add the separately rounded length of its proxy roots to `r`. Each HTTPS proxy slot
also reserves 65536 bytes for the inner TLS session. No other limit enters it.
Invalid limits give `Settings` and an unrepresentable charge gives `PoolSize`, from both
`pool_bytes` and construction. The charge excludes the caller's trust value, identity
lists and every fetch's own storage. Presenting an identity adds nothing to it, also
inside a tunnel. The pool pays for the origin key, lease and connection wherever they
travel. A fetch pays for its own URL, rebuilt headers, reply channel, head copy and
decoder. A parked connection leaves no charge on its handler.

**Streamed bodies.** `upload` leases a connection for the URL's origin as a hop does, and
sends the head of a request whose body is HTTP-17's `Fixed(n)` or `Chunked`. `upload_write`
sends body bytes from the caller's storage and keeps none. `upload_finish` ends the body and
returns the final response, which is coded, bounded, read and parked as a fetch's is. A
streamed body is sent once: the response is returned whatever its status, a redirect
included, and the retry rule below applies only until the first request byte leaves. An
`Upload` owns its lease, so dropping it before `upload_finish` closes the connection.

**An answer to a cut upload.** A server may answer and close before it has read the body
(RFC 9112 §9.6). When `upload_write` or the closing chunk fails in transport, the client
sends nothing more, and `upload_finish` reads the final response that arrives within the
upload's deadline and `silence_ns`, skipping interim heads. Without a complete valid final
head it returns the write's error, classed as that write classed it. The response's
framing decides where its body ends: a body cut short is an error, and so is a
close-delimited one unless the origin's TLS stream ended with `close_notify`, because a
failed send can consume the socket's reset and leave a cut stream reading as ended. The
connection never parks, whatever the response's fields say, and the request is never sent
again. `write`, `write_segments` and `finish_request` on a `Connection` follow the same
rule. A local refusal such as `InvalidRequest` or `Write(Denied)` is not a failure in
transport.

**Expect: 100-continue.** `upload_continue` is `upload` whose head carries
`Expect: 100-continue` (RFC 9110 §10.1.1) for a body of at least one byte; `Some(0)` sends
no expectation. After the head it waits, within the upload's deadline, for up to
[`host.http_client.continue_ns`](../operator-settings.md#host-http-client-continue-ns),
skipping interim responses other than 100. A 100, or the end of that wait, returns
`Proceed(upload)`, and the body follows as for `upload`. A final response first returns
`Answered(response)` with no body byte sent. That head declared a body the server never
received, so the connection closes at the response's end instead of parking. A redirect is
returned like any other final response, so the caller can send the body to its `Location`.
A 417 is not returned: the head goes once more without the expectation, on a fresh
connection, and the result is `Proceed`. The client speaks only HTTP/1.1, so this is the
HTTP/1.1 exchange of RFC 9112.

`endpoint(cl, base_url)` accepts an origin URL with path empty or slash and no query or
fragment. Its sendable `Endpoint` is confined to that origin. `call` requires a target
beginning with slash (`Url(Invalid(0))` otherwise). Follow redirects within the origin. A
redirect out of it gives `CrossOrigin` before any byte goes to the other origin.

`fetch_guarded` returns redirects without following them. It and the guarded upload
operations call the caller's acquisition function once per attempt, after checkout and
encoding and immediately before the first write. This includes fresh retries and the
second head after a 417. A returned guard must exclude withdrawal through that write.
The client releases it before waiting for a response. Returning `None` parks the unused
connection and yields `Http(Write(Denied))` with zero request bytes on that attempt.

Retry a reused connection on a fresh connection **once**, only before any response byte and
only for `Write(_)` other than `Write(Denied)`, `Receive(_)` or a head cut short by peer close (`MalformedHead`).
Either the request has not started, or its method must be safe under RFC 9110 §9.2.1. An
`Idempotency-Key` field does not make a request eligible. A new connection gets no retry.
A connection error when a request byte may have left and before any response byte, when not
retried, is `Uncertain(e)`. The server may have acted on the request. Other origin
connection errors give `Http(e)`.

**Client identity.**

```hirsel signatures std/http_client
pub type Identity { names: String, chain: List[Bytes], key: Secret[Bytes] }
pub fn pool_presenting(n: Net, c: Clock, tasks: Tasks, take trust: Trust, profile: tls.TlsProfile, take identities: List[Identity], cfg: Limits) -> Result[Pool, PoolError]
pub type PoolError = Settings(LimitError) | Budget(Capacity) | PoolSize | Identity(u64) | ProxyIdentity | ProxyScheme
```

`pool_presenting` is `pool` with a table of client identities, and `pool` is
`pool_presenting` with an empty table. Both return the same `Pool`, so one pool serves
origins that are shown a client certificate and origins that are shown none. An identity
belongs to the pool, as its Net and Trust do. `Fetch`, `Call`, `upload`, `Client` and
`Endpoint` carry none, so no request chooses, adds or withholds one. It stands beside
`pool` as `tls.connect_presenting_profiled` stands beside `tls.connect_profiled`
([TLS-1](tls.md#tls-1-client-handshake), client certificates).

- **Entry.** `names` is a comma-separated list of
  [TLS-3](tls.md#tls-3-authority) patterns, without the bare `*`. `chain` and `key` are
  `connect_presenting`'s. Construction keeps `secret.narrow(key, "mtls_client_id(<names>)")`
  and drops the caller's holder ([TLS-5](tls.md#tls-5-secrets)). The pool's key therefore
  holds that one use, for the names that both the entry and the key's policy cover.
  `Identity(i)` names the first entry, by index, whose narrowing is `Invalid` or which
  holds a pattern an earlier entry holds. It creates nothing. The table is fixed for the
  pool's life: a replacement credential is a new pool.
- **Selection.** A hop to an `https` origin takes the entry holding the most specific
  pattern that covers its host, with the host normalised as TLS-1's verification name. An
  exact name comes before a wildcard, and a longer wildcard before a shorter one. The port
  takes no part. The `Tls` and `Connect` rules of `n` bound the ports. With an entry the
  dial is `tls.connect_presenting_profiled` with its chain and key. With none it is
  `tls.connect_profiled`. Both use the pool profile and depth 8. Presentation requires TLS 1.3 and a certificate request. Inside an
  HTTPS proxy's session they are `tls.connect_over_presenting` and `tls.connect_over`.
  An `http` origin has no handshake and no identity.
- **Authority.** Selection grants nothing. Every presenting dial passes TLS-1's checks
  before issue, including the `Tls` rule and the key's `mtls_client_id` pattern for the
  verification name. A selected entry presents or its dial fails. The pool never dials a
  selected host with `tls.connect`.
- **Reuse.** A lease takes an idle connection only when it belongs to the hop's origin and
  was dialled with the entry selection gives that hop, or with none when selection gives
  none. Slots, waiter order and eviction are unchanged.
- **Redirects.** Each hop selects from its own URL, as a first hop does. A redirect to a
  host that no pattern covers, or to an `http` URL, presents nothing. A redirect to a host
  that another pattern covers presents that entry. The cross-origin rules above still
  strip and refuse request credentials. An identity is not part of the request, so a hop
  back to the first origin presents again.
- **Failures.** No fetch error is added.

  | Case | Result |
  |---|---|
  | The server asks for no certificate | `Http(Connect(Tls(Unrequested)))`, with no request byte sent. The dial goes on to the next address as after any failed handshake. |
  | The key's policy does not cover the host, or the chain or key is refused | `Http(Connect(Denied))`, `Http(Connect(Tls(Chain)))` or `Http(Connect(Tls(Key)))` |
  | The server refuses the certificate | `Uncertain(Receive(Tls(Protocol(d))))`, with d the alert TLS-1 lists |

  A TLS 1.3 server gives its verdict after the client's Finished, so a refusal arrives at
  the first receive, after the request has been sent. The client cannot tell it from an
  alert sent after the server read the request, so the retry rule above classes it. The
  connection closes. A parked connection has carried a response, so its certificate was
  accepted.
- **Charge.** Construction builds the table under the limit current at the call, before
  the pool's reservation: each entry's patterns, its narrowed key and its chain, which
  moves into the table and is shared with each presenting dial. A proxy's identity is
  built and charged the same way. A refused allocation is `Budget(c)` and makes nothing.
- **Recording.** A presenting dial is TLS-1's `TLS_CONNECT` issue, which carries the chain
  and the key's designation and policy. The pool adds no replay point and no frame field.
  Selection is computed from the URL and the table, so a replay selects the same entries
  and reuses the same connections.

*Laws.* Each is a case of the fetch laws in
[`http_fetch_identity.hirsel`](../../core/std/tests/http_fetch_identity.hirsel), except FE20. A loopback
`tls.accept_verified` server under a `TlsClient` rule answers with its
`tls.verified_name`, and a loopback `tls.accept` server answers with a fixed body. The
pool resolves URL hosts, so the servers listen on `127.0.0.1` and `127.0.0.2` under one
leaf naming both addresses, and URLs name the IP literals. The fixture CA of the [TLS
laws](tls.md#laws) signs the client leaf `alpha.test`, and the pool holds one entry,
`127.0.0.1`, so that address is covered and `127.0.0.2` is not.

- **FE17.** It catches a pool that ignores its table, presents another entry's chain, or
  never reuses an identified connection. Two fetches to the verifying server are both
  answered with the fixture leaf's name, and the server accepted one connection.
  *Oracle:* the server's verifier and the name written in the fixture.
- **FE18.** It catches a pool that presents to every `https` origin, and one that leases
  an identified connection to a plain origin. On the same pool, a fetch to the plain
  server on a name no pattern covers is answered. That server asked for no certificate,
  and `connect_presenting` to it is `Tls(Unrequested)` by TLS-1's
  `client_credential_never_dropped`, so an answer shows a plain handshake. A fetch to the
  plain server on a name the entry covers gives `Http(Connect(Tls(Unrequested)))`, and the
  server read no request byte. *Oracle:* TLS-1's result table.
- **FE19.** It catches an identity that follows a redirect. The verifying server answers
  307 to the plain server on an uncovered name. `Follow` returns the plain server's body,
  and that server asked for no certificate. The same 307 to a second verifying server on
  an uncovered name gives `Uncertain(Receive(Tls(Protocol(116))))`, and that server's
  `accept_verified` gave `Certificate(Absent)`. *Oracle:* the second server's verifier and
  RFC 8446 §6.2's alert code.
- **FE20.** It catches an identity shown to the wrong peer of a tunnel. In
  [`https_proxy.hirsel`](../../core/std/tests/https_proxy.hirsel) the proxy and the origin
  share one host name, and each demands a client certificate from its own CA. A 407 with a
  close, a reused tunnel and a redirect to an uncovered origin leave each peer with its own
  leaf, and the uncovered origin asks for none. With the identities swapped the proxy's
  refusal is `Proxy(Handshake(Tls(Protocol(48))))`, and with the proxy's identity at the
  origin the origin's is `Uncertain(Receive(Tls(Protocol(48))))`. *Oracle:* the two servers'
  verifiers and RFC 8446 §6.2's alert code.

### HTTP-19: Content-coding negotiation and dynamic compression safety

`std.http1.negotiate` is the one Accept-Encoding choice for every Hirsel responder
([RFC 9110 §12.5.3](https://www.rfc-editor.org/rfc/rfc9110#section-12.5.3)). Codings ignore
case and `x-gzip` is gzip. A member with an invalid weight is ignored, and a repeated coding keeps
its greatest weight. An explicit weight overrides `*`, which covers every coding the field does not
name, identity included. Identity named by neither is acceptable but ranks below every positive
weight. The greatest positive weight wins, and ties prefer `br`, `zstd`, `gzip`, then identity. No
field, or an empty one, selects identity. When nothing available is acceptable, a static origin
answers 406 with `Vary: Accept-Encoding` and a front sends identity.

A front encodes a dynamic response only when `std.http1.dynamic_coding` allows it. That decision
denies by default and reads the origin's head before the front rewrites or adds a field.

- The trusted origin must declare the body free of secrets through its own channel. No header
  makes that declaration. `Cache-Control: public` does not, and neither do Cookie,
  Authorization, `Sec-Fetch-*`, user activation or navigation fields, whether present, missing,
  repeated or forged.
- `Cache-Control: no-transform`, `private` or `no-store`, `Set-Cookie`, and a Vary naming
  `Cookie`, `Authorization` or `*` each veto encoding, even under the declaration. The front
  forwards such a response unchanged and keeps `no-transform`.
- 1xx, 204, 205 and 206 replies, and replies carrying Content-Encoding, Content-Range, Trailer or
  `Accept-Ranges: bytes`, pass through unchanged.
- An encodable response varies on Accept-Encoding. A request `no-transform`, or a negotiation
  without an acceptable coding, sends identity.
- An encoded response weakens a strong ETag exactly once and drops Content-Length. HEAD decides
  as GET and sends the same head with no body. A 304 for an encodable representation adds the
  same Vary, weakens a strong ETag and keeps the cache policy.

Static immutable assets are outside this rule. Their prepared representations hold no
per-request secret (HTTP-14).

## 2. Stream ownership

**Before the head.** A stream starts with HTTP-10's absolute pre-head deadline. It sends no
heartbeat. The first unit of a raw stream is its head. A
subscription waits for B-9's completing initial Batch. A reader end first closes without
output. A deadline first gives HTTP-5's 503 as one output unit. A publisher `Ended` first
gives B-7's status. No handover takes a clock reading.

**After the first head byte.** For a stream without `Content-Length`, set `lease_end` from
the commit reading plus the configured lease. At every owner event, test the applicable
pre-head or lease deadline. The timer wakes at start
+ n × `heartbeat_ms` and separately at the pre-head deadline if needed. A full inbox may
coalesce a tick because a pending event performs the same check. A ready source with credit
can progress without waiting on the publisher or on a busy writer.

The writer holds the sole write half. It writes one complete output unit per deadline under
HTTP-5 and HTTP-9. Incoming bytes are discarded. EOF, a read error or more than
`pipeline_max` incoming bytes ends the stream.

A `spec_fixed` stream uses `write_ms` to bound the wait for the next item after the head
or previous item finishes writing. Each item has its own write deadline. The writer sends
raw bytes and refuses an item that would exceed the remaining `Content-Length`. A source
that keeps producing and writing within those deadlines can send its entire body past the
lease used by other streams.

**Data and control.** For a raw source,
`available credits + items being built + queued items + writer-held items = k`. Only
completion of a data write returns its credit. A subscription's Batch credit covers the
frame from offer through write. Without a credit the publisher marks it for repair. One
independent slot carries heartbeats, terminal chunks and control events. They never split a
data unit.

| Source | Result of one credit |
|---|---|
| Raw | Decode P once in `producer_bytes`, release its encoded block, and call `next(mut state)` per item under `event_max` and `producer_steps`. `None` ends normally. A decode failure, error, byte or step exhaustion, or an empty or oversize item ends the source as failed. P's growth is charged to its producer. |
| Subscription | Join as a session and subscribe on PubIn with the group's retirement mark. The publisher charges held and coalesced content to that session (B-9). |

For a committed `text/event-stream` source, an idle tick with nothing
queued sends the SSE comment `:\n\n`. For an event stream, supply `Cache-Control: no-store` and
`X-Accel-Buffering: no` when absent.

**End and release.** Source completion or failure, peer end, write failure, stop, lease,
pre-head deadline, binding expiry, Reset and Ended can end the group. Cancel the producer.
For a healthy writer with a committed head and a whole body, finish pending units and send
the terminating control item. An ordinary chunked stream terminates with `0\r\n\r\n`. B-9
defines final subscription events. Lease and stop have no final SSE event. A failed producer
leaves an incomplete body.

The unit in flight and terminal item share one deadline, end + `write_ms`. At terminal
completion or deadline, cancel and join remaining children. If both halves return, call
`net.finish` under `linger_ms`, otherwise their drop closes the socket. The group waits at
most `write_ms` plus the producer's time to its next cancellation point (one item's
`producer_steps`) plus `linger_ms`, excluding scheduling delay. Raw P contains no resource
and drops without a wait. For a stream without `Content-Length`, total own progress is
bounded by the sum of `handler_ms`, the lease duration and `heartbeat_ms`, plus release.
For a fixed-length stream, the length bounds the number of nonempty items, each with its
own wait and write deadlines.
Retirement adds no publisher wait.

A subscription or read retires even if cancelled and no more traffic arrives. It closes its
retirement mark and inbox and offers `Drained` without waiting. The supervisor also offers
the wake after joining an ended owner. If PubIn is full, a queued message triggers the same
sweep. No blocked sender needs to win a slot. The publisher retires closed marks after every
message, dropping session, Cover, read set and held content. At most
`streams_max + reads_max + 1` live or unswept sessions can hold state, including a newly
joined session before that message's sweep. Ordinary call responses do not join. An unmarked
WebSocket session retires through `Left`.

**Reservation.** The supervisor pays `S = T(0) + group grant` before promotion. Let
`h` be a socket half's result size. The release guard and the exclusive wall-clock expiry
determine two additions to the group grant.

| Condition | Additional grant |
|---|---|
| Release guard present | One stream guard probe allowance for the writer |
| Release guard present or expiry set | One expiry task, `T(0) + timer allowance`, even when both conditions hold |

| Source | Group grant before those additions |
|---|---|
| Raw producer (rows 10–13b) | Raw stream control allowance + I for finish + `T(h) + round8(out_cap)` for the writer + `T(h) + monitor scratch` for the reader + `T(0) + timer allowance` for the heartbeat + `T(0) + producer_bytes` for the producer and a join observer with a cause result. A contextual driver also reserves its task and start, transport and report channels. |
| Managed subscription | `std.stream.managed_reservation(out_cap) + round8(encoded seed length)`. The reservation includes the application task, start and writer channels and delivery forwarding task. It covers the owner inbox, retirement mark, encoding stack, writer, reader, heartbeat and finish workspace. The publisher funds frames and session content outside S. |

For a raw producer, require `producer_bytes ≥ (k + 1) × event_max + state_max`.
Refuse an undersized spec before commit. Managed subscriptions
use publisher credit and have no producer task or producer-owned event.

## 3. Runner bindings

### Serving a Place

A Place serves the same routes and entries whether it starts with the App or
from a call to `places.ensure`, in a process or in a pool. The [site](app.md#app-7-interfaces-and-sites)
selects the Place and protocols. Runner uses the serving generation's
`PlaceConfig`, registry and bindings to answer the request. A route selects
a method and path before the application binds the request.

- A direct `HttpBinding` selects one entry under B-3. A managed
  `HttpHandlerRoute` can combine the operations its context allows under B-1.
  Each transaction commits separately. Put an atomic change in one transaction.
- A raw route or asset fallback uses its supplied capabilities. Serving a file
  needs no Runner session. Only Runner dispatches managed writes.
- On Wire the client requests entry keys directly. It needs no HTTP binding
  for those entries. A trigger-only registration stays internal.

For example, the [counter](../../runtime/hirsel-serving-linux/tests/counter/place/main.hirsel)
serves a file at `/`, reads its query at `GET /api/value` and uses a Keyed
binding at `POST /api/add`. A Wire client can subscribe to that query,
call the recovered transaction and join the room. Starting at zero, a
committed addition of one changes the live value to one. If the reply is
lost, retrying under the same Caller with the original identity and input
returns the recorded outcome while retained. Reusing the identity with
different input cannot add again. Wire and Stream use stream positions
and digests. Keyed HTTP uses the application claim in K-2. Equal input
alone establishes no retry identity across these protocols.

The Front reads a single W3C `traceparent` version `00` and forwards its context on
the logical Open. A duplicate field, malformed value or all-zero trace or span ID
supplies no context. Outbound `std.http_client` requests carry only the trace
headers the application supplies.

### B-1: The sealed handler context

The runner's generated handler takes opaque connection state `HttpConnection[G, H, A]`.
`A` is typed per-connection app state (`A: send`, built by `PlaceHttp.app: HttpApp[A]`; `()` when
unused). A raw route reaches it through `runner.http_app(conn) -> View[A] in conn`. The
matched route tag selects the registered binding and its entry for admission (B-2).
An application-defined managed handler (`HttpHandlerRoute[A]`) selects its callback shape
explicitly per route via `HttpHandler[A]`: `Scoped` receives only the request-scoped `runner.Ctx`
with no access to `A`, while `WithApp` explicitly opts that route into also receiving a read-only
view of the connection's `A` (carrying caller-supplied host capabilities such as `Net` or `Secret[Bytes]`)
alongside `runner.Ctx` without self-dialing loopback or adding ambient authority to `Ctx`.
`ctx.caller` returns the admitted Caller, and `ctx.random` (`runner.context_random`)
returns the Place's `Random` capability (`noalloc`, zero Store writes) for per-request
entropy such as nonces or tokens without starting a transaction or introducing ambient
randomness. The route declares which entries `calls`
may invoke (`Compute`, `Recovered`, `Unrecovered` or `Participating` `Transact` entries),
which queries `ctx.read` may read and which queries `ctx.subscribe` may
subscribe to. A call outside its list, or after binding expiry or revocation, returns
`Refused(NotAllowed)` before forwarding. `ctx.call` takes a `CallWant` carrying a
client-supplied `Idempotency-Key` identity (`runner.http_request_identity` /
`runner.http_identity_refusal`) for `Recovered` (or `Compute`) entries and returns
`Refused(NotAllowed)` for `Unrecovered` or `Participating` entries.
`ctx.call_unrecovered(context, key, arg, deadline_ms)` (`runner.context_call_unrecovered`)
invokes an `Unrecovered`, `Participating` or `Compute` entry without a client retry
identity, forwarding `Transact` entries through the HTTP relay as H5 local calls (no
recovery row, durable-before-reply in group commit order, `Failed(Gone)`, `Refused` and
`InDoubt` preserved), and returns `Refused(NotAllowed)` for `Recovered` entries so a
recovered entry never silently falls back to unrecovered dispatch.
Only the runner holds managed-store write authority. A handler writes through a transact
entry, with no `Db`, `Tx`, `Head` or Place grants.

### B-2: One transport-neutral ingress service

HTTP and WebSocket ingress apply these four steps in order.

1. Determine the source under HTTP-1.
2. Bind in the transport's task. WebSocket binds once at Hello. HTTP binds once per request
   under the HTTP-5 handler deadline. The application's `Wire.bind` maps the credential to a Caller
   or refuses. Without it, each HTTP request or WebSocket session receives a fresh anonymous
   16-byte random subject. K-2 supplies a keyed request's binding. A waiting HTTP binding
   runs within the request scope. Deadline expiry cancels and joins the child, discards any
   late result and prevents preparation and forwarding. The handler deadline gives 503. A
   shorter send deadline gives 504.
3. Pure `runner.prepare(reg, admitted, want)` resolves the entry, checks attenuation,
   decodes arguments, computes the digest and stream key, then checks budget and deadline
   against arrival. A current key uses its real decoder, including `via` validation, under
   `arg_max` and a step bound. A gone key (in the two activation registries but absent from
   the running registry) continues as a gone call under V5. It digests bounded bytes without
   a decoder, using B-12's prior mapping for HTTP. An unknown key gives `NoEntry` with no
   admission.
4. Reserve the session's unit or the HTTP relay's unit (B-8), then forward.

`Admitted` carries the Caller, allowed entries and monotonic arrival at bind for HTTP or
receipt of each Call for WebSocket. Binding performs no entry lookup, decoding or
runner-defined authentication. Sendable work carries the entry, stream key, position,
argument bytes, `request_digest(entry key, argument bytes)`, budget and deadline. Only
preparation, including K-9 for retirement, creates a `Send`. The stream key is
`caller_key ‖ t u64 BE ‖ n u64 BE`. No bearer token is stored.

Admission counts sockets per source and globally, session and pending slots, the runner's
per-session send allowance, and HTTP relay sends and positions. WebSocket sessions use
cumulative grants in calls and bytes under the
[runner call-credit protocol](../../core/programs/runner/RUNNER-SPEC.md#31-call-credit).
HTTP uses relay capacity independently. The per-source cap applies to sockets and does not
bound relay positions. Hirsel sets no request rate by IP or Caller. A proxy or application
may impose such a policy. Before upgrade, HTTP-1 owns refusal. After upgrade, a full frame
pool gives WebSocket Close 1013, a rejected credential Close 1008. A refused HTTP credential
and a full relay or slot table follow B-7.

**HTTP sessions.** Each generated bound request reserves a session slot before step 2 binds it. A verified or anonymous Caller then enters the application's connect hook before dispatch or deduplication. A connect hook that denies the Caller gives HTTP 403 with an empty body. A full session slot table gives 503 under B-7. A completed response releases its session through the disconnect hook. A promoted B-9 SSE stream keeps its session until the stream ends, including the wait for its first complete image. A later GET opens a new session, even over a reused connection. Raw application routes and HTTP-14 static assets create no managed session.

Managed HTTP, SSE and joined one-shot reads enter through the Front. A delivery remains
charged to its session through the Front's write report. Runner §3 defines publication-fence
acceptance, Event octet acknowledgement, the binding check at every flush and the terminal
Closed that retires a joined session.

### B-3: `HttpBinding` values

`HttpBinding` declares `op`, method, path, entry key, field sources, mode, success and error
statuses, `body_max`, `arg_max`, `deadline_ms` and `steps`. Register bindings as immutable
library values after entries. `bind` returns `Result[(), RegisterError]`. A failed binding
check gives `InvalidBinding(BindError(op, check))`, identifying the operation and failed
check. `describe` finalizes the bindings together. A binding error fails `place` and
describe (exit 2) and prevents startup.

1. The entry must exist, except for a retirement (K-9).
2. Query takes Read or Subscribe (GET, SSE for Subscribe). Compute takes Read (GET or POST)
   without retry identity. Only recovered transact entries take Stream or Keyed (POST, PUT,
   PATCH or DELETE). Refuse either mode on an unrecovered entry with a binding error naming
   its op. Room and Granted entries have no direct HTTP mode. Use `bind_keyed` for Keyed and `bind_retired`
   for retirement, with K-1's open checks.
3. A durable endpoint binds one entry. Every op satisfies B-12 and is unique, including
   across active and retired registrations.
4. Every argument field has exactly one Path, Query, Body or Form source. No two fields
   share a capture, parameter or member. Path fields and captures correspond exactly.
   Path, Query and Form require B-4 scalar forms. Query and Form also accept the options
   and lists specified in B-4. GET forbids Body and Form. A route that mixes Body and
   Form fails with `InvalidBinding(BindError(op, Fields))`.
5. Argument and result schemas must have B-4 forms and pass B-5's analysis. On failure
   identify the opcode or cycle.
6. Query Read, Query Subscribe and Event Subscribe require success status 200.
   Compute Read and recovered Transact Stream and Keyed accept 200, 201 or 202.
   A 202 carries the application's typed result. It starts no background work and creates
   no polling route. Transact application error statuses span 400–599. For other entry
   kinds the unused error field stays in 400–499. Stream bindings of one entry must agree
   on both statuses. A mismatch names both ops.
7. Build all routes together under HTTP-11's conflict rule.

Describe uses u32 little-endian source tags 0, 1, 2 and 3 for Path, Query, Body and
Form, respectively. Describe appends a u32 little-endian binding
count after its tables. Each binding is encoded
in declaration order, then a u32 little-endian default count. Each default consists of its
canonical argument definition number (u64 LE), UTF-8 field name and pre-encoded codec value
(both u32 LE length-prefixed). Defaults occupy `4 + Σ(16 + name_bytes + value_bytes)`.
Charge the full Describe to activation (six-byte value header) and PREPARED
(`212 + |describe|`, STORE AP1b). Each activation registry keeps its own defaults. The
release and Describe identity digests include them. The entry's codec fingerprint continues
to cover its canonical codec schema.

### B-4: Lexical forms (JSON, path and query)

Encode parsed values in declared field order. Equivalent spellings yield the same argument
bytes and request digest across transports. JSON is UTF-8 RFC 8259. Exceeding the JSON depth
limit or duplicating any object member gives 400. Map assembly rejects duplicate canonical
encoded keys. A live decoder also rejects distinct encodings yielding equal keys, including
via a validator. A gone alias can check only the encoded keys.

| Opcode | Type | JSON | Path / query |
|---|---|---|---|
| 0 | `()` | `null` | refused at bind |
| 1 | bool | `true`, `false` | `true`, `false` |
| 2 | char | a string of exactly one scalar value | one scalar value |
| 3-5 | u8, u16, u32 | a number matching `0\|[1-9][0-9]*`, in range | the same digits |
| 6 | u64 | a **string** of canonical decimal, because JSON numbers above 2^53 are not portable | canonical decimal |
| 7-9 | i8, i16, i32 | a number matching `-?(0\|[1-9][0-9]*)`, in range, with no `-0` | the same |
| 10 | i64 | a **string** of canonical decimal | canonical decimal |
| 11, 12, 22-25 | f32, f64, f16, bf16, f8e4m3, f8e5m2 | below | refused at bind |
| 13 | String | a string. `\u` escapes decode; a lone surrogate gives 400. The output escapes `"`, `\` and U+0000-U+001F as `\u00XX`, and nothing else | path: percent-decoded; query: form-decoded (`+` is a space, then percent-decoding). Must be UTF-8 |
| 14 | `List[u8]` (Bytes) | a string in RFC 4648 §4 base64 with padding; non-canonical padding bits give 400 | refused |
| 14 | `List[E]` | an array, in order. An E with LEAST 0 is refused at bind | query only, below |
| 15 | `Map[K, V]`, any K | an array of `[k, v]` pairs in insertion order. A pair is a 2-element array; a duplicate key gives 400. An entry (key plus value) with LEAST 0 is refused at bind, the codec's minimum-size rule | refused |
| 16 | `Option[T]` | `null` or T's form. As a record field, an absent member is also None. Refused at bind when T is nullable (below) | query: below. Path: refused |
| 17 | `Result[T, E]` | `{"ok": t}` or `{"error": e}`, exactly one member | refused |
| 18 | tuple | an array with exactly the tuple's arity, in element order | refused |
| 19 | record | an object with its fields by name, in any member order. An unknown member gives 400. A missing member gives 400 unless the field is an `Option` (None), a Presence (`Absent`) or has a declared default (the default, which is the HTTP form of RUNNER-SPEC §6's `Resolve`) | only its scalar fields, through `FieldSource` |
| 19 | sum | a variant with 0 fields is `"Name"`; with 1 field `{"Name": v}`; with n ≥ 2 `{"Name": [v1, …, vn]}` | refused |
| 19 | `std.presence.Presence[T]`, a record field | an absent member is `Absent`, `null` is `Null` and T's form is `Value`. An `Absent` member is left out of the output. Refused at bind when T is nullable (below) | refused |
| 19 | via | the form of the type it is written as | that type's form |
| 20 | Never | no JSON value is accepted | refused |

A query and a form body both use application/x-www-form-urlencoded (WHATWG URL §5).
Split pairs on `&`, skip empty pieces and split each remaining pair at the first `=`.
A bare name has an empty value. Decode `+` as a space and `%2B` as a literal plus.
Names and values require well-formed percent escapes and UTF-8. Path segments follow
RFC 3986, where `+` is literal.

Nullability follows nominal and `via` definitions down to unit or Option. Refuse `Option[T]`
at bind when T itself admits `null`.

`f16`, `bf16`, `f8e5m2`, `f32`, and `f64` accept JSON numbers and the strings `"NaN"`,
`"Infinity"` and `"-Infinity"`. `f8e4m3` has no infinity: it accepts only JSON numbers and
`"NaN"`, refusing `"Infinity"` and `"-Infinity"` with 400. Round
once to the target width, nearest, ties to even. A finite number rounding beyond that width
gives 400. Finite output uses ECMA-262's fixed/exponent choice and shortest round-trip
digits at the target width. Emit negative zero as `-0`. Non-finite values use the strings
above. `"NaN"` means the codec's canonical quiet NaN. (SDK JSON uses `"inf"`/`"-inf"`
instead; see [SDK terminal JSON encoding](sdk.md#calling-an-entry-from-the-terminal).)

Map insertion order is part of the value and its digest. The TypeScript client uses pair
arrays or insertion-ordered ES Maps.

Unknown names, names declared for another source and repeated non-list parameters give
400. Query and Form accept bool, char, fixed-width integers and String, including through
`via`. They accept optional scalars and lists of scalars other than Bytes. Repeats occur in
arrival order and an absent list is empty. `name=` gives an empty string for String and
400 for other scalars. An omitted scalar uses its declared default, then None for an
optional scalar, or gives 400 if required.

Body fields select `application/json`. Form fields select
`application/x-www-form-urlencoded`. A declared body requires exactly one matching
Content-Type, optionally with `charset=utf-8`. Missing or unsupported media gives 415.
A route without a body source requires an empty body (400 otherwise). Read under the
body byte limit and deadline, then assemble the record within `arg_max` and `steps`.
Validation in B-2 uses the entry's real decoder. Assembly or validation refusal gives 400
with `Bad.kind`.

A writer with a prepared structural format can quote a byte grant for reading
its canonical JSON with that format. The grant covers typed-reader scratch and
the decoded value. Readers must still enforce their own bound on untrusted
input. [Canonical decode grants](../../core/std/api/json.md#canonical-decode-grants)

### B-5: Reply encoding and its bound

Decode replies as `Result[R,E]` for transact, R for compute and the B-11 envelope for query
reads. The Place writes JSON with exact Content-Length, using `out_cap` and a depth stack
`J = 16 bytes × JSON depth limit` already in C. There is no per-reply allocation or
`Capacity` failure. A reply exceeding that depth gives 500 `{"fault":"depth"}` over HTTP.
Other codec failures give 500 `{"fault":"codec"}`. Both faults preserve the durable outcome
and its WebSocket delivery. The Front may replace the wire framing under B-14 after the
Place has encoded the JSON.

At bind the schema must bound JSON length by `a·n + b` for n consumed codec bytes. This
sizes the write deadline and SSE length bound. Charge a bool at 5 bytes, integers by their
longest decimal at that width (quote 64-bit values), floats at 24 bytes, a char at 12,
String at 6 per byte plus 2, and Bytes at 4/3 per byte plus 2. Include punctuation and names
for composites. Charge fixed text to the binary tag, count or other consuming ancestor, or
to b at the root. Every recursion cycle must consume a tag or count. A zero-consuming cycle
or u64 coefficient overflow refuses bind. Unit, records and tuples can contribute fixed
text. A list element or map entry with a zero-byte codec representation is refused at bind
(B-4).

### B-6: Retry identity under `Stream`

A Stream binding requires a single RFC 8941 string `"<stream>.<position>"` in
`Idempotency-Key`. Stream is 32 lowercase hex digits encoding the two big-endian u64s t and
n. The client mints t from Welcome keyed time (STORE §1.8 S7) and n is its nonce. Position
is canonical unsigned decimal fitting u64. A missing, repeated or malformed key gives 400
`{"refused":"idempotency_key","expected":"\"<32 hex t‖n>.<p>\""}`.

Pass `Authorization` unread to the application binding. Rejection gives 401 and
unavailability gives 503 with the binding unavailable retry delay. An anonymous Caller under
B-2 is fresh per request. Cross-request Stream recovery therefore needs an application
binding. The runner exposes no `POST /.hirsel/principal`. Stream identity is (Caller, stream, position) and the digest covers entry key and
arguments. Equal requests over HTTP and WebSocket reach the same Store admission.

The generated client sends `Hirsel-Expected-Caller`, padded RFC 4648 base64 of the Welcome
Caller (issuer byte, subject length byte, subject up to 64 bytes). After binding and before
preparation, malformed or repeated values give 400. A differing Caller gives 403
`{"refused":"fenced"}`. The client treats the pending result as locally unknown under the
[SDK installation rules](sdk.md#shared-client-runtime). A raw client may omit the header.
Its key addresses the Caller to which its credential binds on that request.

An anonymous request retires its Caller after response or transport failure. Capture its
subject before the first Ask. Fence the relay with `RelayEnd` after writing or joining the
failed owner. Send `RetireCaller` after acknowledgement that the relay took the Asks,
holding the connection slot through retirement submission. Ended relay or head permits
cleanup to finish. Reopen reclaims unreachable anonymous rows.

### B-7: Statuses

| Answer | HTTP response |
|---|---|
| Framing, route, retry-key or credential error | HTTP-4, HTTP-11 and B-6 |
| `Refused(NoEntry)` | 404 |
| `Refused(Malformed(Bad))` | 400 `{"refused":"malformed","kind":<Bad.kind>}` |
| `Refused(NotAllowed)` | 403 without body |
| `SubjectTooLong(limit, actual)` | 400 `{"refused":"subject_too_long","limit":64,"actual":N}`. No retry delay. On a generated Stream attempt the refusal marker is `subject_too_long`. |
| `Refused(Overloaded)`, `Refused(Budget(_))` | 503 with the refusal retry delay, subject to B-9's initial-result rule |
| `Refused(Deadline)` | 504 |
| `Refused(RequestMismatch)` | 422 `{"refused":"request_mismatch"}` |
| `Refused(HistoryUnavailable)` | 410 |
| `Refused(StreamFuture(at))` | 400 `{"refused":"stream_future","now":<at>}` and `Hirsel-Now: <at>`, both as unsigned decimal milliseconds |
| Missing, repeated or malformed `Idempotency-Key` (B-6) | 400 `{"refused":"idempotency_key","expected":"\"<32 hex t‖n>.<p>\""}` |
| Malformed or misplaced `Hirsel-Freshness` (B-13) | 400 `{"refused":"freshness"}`, before any read or admission. No retry delay. |
| Bookmark not reached (B-13) | 503 `{"refused":"reset"}` with the refusal retry delay from the holder; 503 `{"refused":"behind","applied":"<position>"}` with the reader's retry delay from a reader with no reachable holder |
| `Abandoned` | 409 with the refusal retry delay. Retry with the same key. A send held behind `Rejected(latest)` waits to its own deadline inside the handler deadline, then gets this answer. |
| Store `Error(Full)` | 503 with the refusal retry delay |
| `Returned(Ok(r))` or compute R | `ok_status` with r in JSON |
| Successful query | B-9 or B-11 |
| `Returned(Error(e))` | `error_status` with e in JSON and `Hirsel-Result: error` |
| `Failed(Raised(k))`, `Failed(OutOfBytes(_))`, `Failed(OutOfTime(_))`, `Failed(Gone)` | 500 `{"fault":"<variant>", ...}` |
| `Failed(Conflict(name))` | 500 `{"fault":"conflict","name":<JSON string>}` carrying the conflict name |
| `Failed(ReplyMax(over))` | 500 `{"fault":"reply_max","reply_max":<u64>,"size":<u64>}`: the reply passed the entry's `reply_max` |
| `InDoubt` | 502 `{"outcome":"in_doubt"}`. Retry with the same key. |

The generated router sets `Hirsel-Result: error` once after measuring the typed JSON for a
returned application error, including on replay. A codec or depth fallback emits its 500
fault body without this header. The header identifies the body branch. Commitment and
retry follow the delivery metadata. Edge response overlays cannot supply this header.

On a Stream binding, every authoritative commit carries `Idempotent-Outcome: committed`,
including an application error. Only this marker advances the generated client's
installation position. Without it the pending position stays open. A `Duplicate` also
carries `Idempotent-Replayed: true`, with the saved reply and B-12's status. A commit the
publisher has released also carries `Hirsel-Position` (B-13), the position of the round that
released it.

On a generated Stream binding, an authoritative terminal refusal at prepare, before posting
an Ask, or on delivery carries `Hirsel-Refused: <kind>;key=<quoted request key>`. It
describes that one attempt. An earlier delivery can still have committed. A timeout or
closed reply channel that may leave an Ask pending carries no refusal marker. The writer
reserves both commitment and refusal fields.

### B-8: The HTTP relay, and delivery failure

The relay is a publisher client beside the head. It joins before its first forward. It
reserves before forwarding and delivers exactly one Outcome per accepted send, in runner
V1–V5 order.

| Charge | Cap and lifetime |
|---|---|
| 16 · Ask and reply channel | The connection pays `ch(1, reply_max + 16) + ch(1, ())` for replies and waiter liveness. Take an Ask credit before posting or answer 503 without posting. Even if the connection ends, the Ask holds its credit until taken. |
| 16a · Send records and timers | `seq(RelaySend, s) + s × (T(0) + timer allowance)`. Each accepted send holds its slot through handover and timer retirement. |
| 16b · Positions | `seq(RelayPosition, p) + p × backing + (2p − 1) × round8(HeadIn)`. Positions also obey the per-principal cap. Each record holds the digest and space for a pending request. |
| 16c · Delivery blocks | `(h + 1) × round8(largest bound served by the relay)`. The relay funds each delivered Outcome through response write or closed reply channel. One block may be copied while each connection holds one. |

Here `h = http_max`, `s = relay_sends_max` and `p = relay_positions_max`. In these formulas
a type in a size argument denotes its MEM-24 logical size and `seq(t, n) = round8(t × n)`.
For each position, let `c` be the maximum Caller subject length and `e` the maximum entry
key length among registered, gone and keyed entries. Its backing is
`counted(OwnerNumber) + round8(c) + 2 × round8(c + 18) + round8(reply_max) + round8(arg_max) + round8(e)`.
The two stream keys include the Caller encoding and stream ID. Add `round8(K-3 key limit)`
per position when the registry has keyed bindings. The same argument and reply storage
moves from the pending record into the head batch. Allow one array element per position
plus up to `p − 1` for the answered prefix of a partially consumed batch. The head keeps
that batch first, so at most one array retains such a prefix.

The startup reservation is the sum of rows 16a–c and
`T(0) + ch(2h + s + p, RelayEvent) + 2 × ch(h, ()) + head lease + ch(1, Relay) + seq(Option[RelayTell], p)`.
The last two terms fund the startup channel and the publisher's pending tells. The head
lease costs a MEM-24 resource block for its wire head, two Latest handles and one
`Arc[HeadLife]`, plus two Latest roots, two counted HeadLife nodes and one counted
OwnerNumber. Compute the sum with checked arithmetic before starting the relay.

The two credit channels reserve independent inbox capacity for Asks and anonymous
retirements. The remaining inbox slots cover send timers and Told messages. A replacement
retirement may wait for a retirement credit independently of Asks. Each connection waits
for at most one reply at a time. Every posted Ask, Expired, retirement and Told has room
in its share.

Check the send and handler deadlines and binding expiry at acceptance. A passed deadline
gives `Deadline`. A full send, position or caller allowance or an oversized relay argument
gives `Overloaded` immediately. Pending and forwarded calls share these allowances. The
relay pays for the argument copy, stream key, digest and outcome reserve at acceptance.

Drain a bounded prefix of ready events, then offer pending positions in acceptance order
as one batch, without waiting to fill it. A full head inbox leaves the batch with the
relay. Retry on the next event or after one millisecond while work is pending. A closed
inbox refuses all pending sends and releases their positions. Replacement never transfers
a pending request to a different head.

Before posting, retire waiters past either deadline, past binding expiry or whose handler
has left the reply wait. The handler owns the sole liveness sender. Its cancellation or
return closes that channel even if no reply is possible. A transport loss takes effect
when it ends the handler's wait. A guarded call also leaves on notice of revocation.
A position without a live waiter releases its argument, reply storage and session work
without entering the head. Otherwise use a live waiter's session, activation and send
deadline, preferring the latest effective deadline. The head checks activation at use.
Session close waits for the held work. After forwarding, abandonment or disconnect
cannot release a position still owed by the head. The publisher fills the reserved
backing for the answer at Told.

For a held Stream position an equal digest joins locally as a separately owed send. Another
digest gives `RequestMismatch` immediately. While owed, a send gets `Abandoned` if its
deadline fires first, or the head's answer when the publisher delivers Told in V3/V4 order.
Duplicate admission sets B-7's replay marker. K-5 owns keyed send identity. An unrecovered
managed-handler call (`ctx.call_unrecovered`) reserves its own relay position without
joining other sends, forwards as an H5 local request with no Store stream row, and delivers
its `Outcome` through `Told` in H3/V3/V4 order.

Handover into the send's own one-slot reply channel never waits. A closed channel discards
the delivery. At handover cancel the timer before joining it. `Cancelled` releases its send
record immediately. A successful join means an `Expired` was posted: retain the record until
that message is taken. IDs are never reused. Retirement waits only for the timer's bounded
work to its next cancellation point. Place cancellation also cancels and joins all
outstanding timers. Thus repeated expiry and disconnect leave both send and position caps
intact.

An Outcome passes the writer's release check without a load or publisher session at the
connection, including local joins and keyed answers. Disconnect drops the receiver. The
relay still owes the send until answer or expiry, and the head may execute it. Partial
delivery, timeout or close after commit cannot undo a commit. Re-sending the same live
identity returns the saved reply under B-7.

### B-9: SSE as a subscription sink

A GET on a Subscribe binding joins the publisher as its own subscription session only if
at least one `Accept` field contains an explicit `text/event-stream` range with absent or
valid positive `q` and no unmatched media parameters. A missing field, wildcards alone,
a zero weight, or an invalid range do not request a subscription. Without a qualifying
range, a Subscribe binding (or an explicit managed subscribe) returns 406.
A subscription waits for its first complete group, including an
empty result, before writing the head. The group receives reader-funded frames and holds
the session budget. An earlier `Ended` gives B-7's ordinary response. An oversize initial
result (`Refused(Budget(Room))`) gives 503 with
`{"refused":"budget","requested":"<u64>","available":"<u64>"}` and omits `Retry-After`.
HTTP-5 bounds this wait. A subscription's view (read set, CoverSet and last value) is charged
to `place.subscription_read_bytes`, not `place.request_bytes`, for as long as the subscription
lives. A view whose charge exceeds it at admission is answered 503
`{"refused":"subscription_read_bytes","limit":L,"actual":N}` with no `Retry-After`, where L is
the configured setting and N is the view's charge (RUNNER-SPEC §3 "The HTTP ledger";
[operator settings](../operator-settings.md#place-subscription-read-bytes)). After the head,
the stream ends with `reset`.

After the head, write the subscription retry delay once in an SSE `retry` field. Each
delivered frame yields one event with one JSON data line. A `batch` event of a state query
carries `id: <position>`, the B-13 position of that batch; `ended`, `reset` and `expired`
events carry no id. Ids therefore move strictly forward across commits on one stream.

A request's `Last-Event-ID` is a bookmark under B-13: a position of this store and branch
bounds the stream as `at-least` does, and any other value is ignored. It combines with
`Hirsel-Freshness` by taking the higher bound. Reconnect still starts a fresh subscription:
the first event is a whole complete group at or above the bookmark, and no rows resume. A
holder that has not reached the bookmark ends the stream with `reset`, or answers 503
`{"refused":"reset"}` before the head (B-7).

| Event | Data |
|---|---|
| `batch` | `{"version":"<u64>","groups":[<Group>…],"outcomes":[]}` |
| `ended` | `{"sub":<u32>,"outcome":<Outcome>}` |
| `reset` | `{"version":"<u64>","outcomes":[]}` |
| `expired` | `{"reason":"auth_expired"}` |

Each group has `sub: 0` and `rows`. Its `kind` is `"complete"` or `"delta"`, the JSON
spelling of the Runner group tag. A complete group includes `value` decoded as R, even for
a zero-byte encoding (unit yields `null`, an empty record `{}`). A delta omits `value`
when R is unchanged. A batch containing a top-level `complete` field is malformed.
The first group on a stream must be complete. Apply groups in array order and publish
the final image for the batch under the [Runner group rule](../../core/programs/runner/RUNNER-SPEC.md#3-sessions-principals-and-frames).
SSE owes no send outcomes.

A present row has `slot`, `table`, `key`, `present: true` and `value`. A removed row has
`present: false` and omits `value`. Thus a present nullable value survives transport. Use
the slot schemas for K and V, and B-4 for them and R. Stream the frame through `out_cap`
with the blank line last. The event bound is B-5's `a·n + b` for frame size `n ≤ max_frame`.
The frame remains on the publisher's ledger.

A binding with `expires_at_ms` expires on its first event check with
`wall_ms ≥ expires_at_ms`. A wall alarm also wakes the owner at expiry. Before the head,
answer 401. After commit send no further batch and end with `expired` in the control slot.
Lease and stop normally send a terminating chunk without a final event. If the expiry event
misses its deadline, the next request's 401 is authoritative. A raw private stream ends its
body and relies on that 401.

`Ended` and `Reset` use the control slot at the next unit boundary and end the stream, even
if the final event misses its deadline. A full owner inbox stalls data delivery. The
publisher marks the subscription for repair and sends a whole replacement when the reader
makes progress. Rows exceeding the session budget reset under the runner's session budget
rule. After Reset, a fresh request obtains the full subscription state. B-11 governs the
writer's release check for each event.

**Event entries.** An HTTP Subscribe binding to an Event entry uses one B-9 SSE subscription.
The server checks the bound Caller and topic before sending the response head. Denial returns
HTTP 403. Each delivered commit is one SSE `batch`. An Event delta carries `events`, an
array of objects with `order` and `payload`. The payload uses the entry's HTTP codec.
Complete groups and ordinary subscription groups omit `events`. The B-9 size limit
applies after JSON expansion to the whole event.

Reset ends the response. On Reset or stream loss, the managed client invalidates the
established instance, reports one gap through its last fully applied version, and starts a
fresh subscription. The new image contains zero past events. Event streams omit SSE IDs
and take no `Hirsel-Freshness` (B-13).

### B-10: Generated router, client and OpenAPI

From Place Describe the generator produces a handler per binding and an alias per durable
op. All share HTTP-11's conflict check, B-2's preparation and reservation, B-4's argument
mapping and B-5's reply encoding.

The TypeScript client exports one function per binding. Stream calls use the alias and share
the WebSocket SDK's [durable installation store](sdk.md#shared-client-runtime). Across
transports one installation never reuses a position for a different request. After a crash a
pending call retains its bytes, identity and request media. JSON is the stored default
for a request with a body. A form request carries its media through every retry. A
request without a body sends no Content-Type. Stream and Keyed clients decode the error
branch of the registered Result when the status matches `error_status` and
`Hirsel-Result` equals `error`. Durable Stream delivery still requires
`Idempotent-Outcome: committed`. Use B-4's Maps and B-9's row envelopes.

Serve deterministic immutable OpenAPI bytes at `GET /.hirsel/openapi.json`. The document
describes B-4 schemas, row envelopes, Idempotency-Key, Authorization, B-7 responses, keyed
claim header names and K-6's retention extensions. A request body advertises its one
selected media type. Form schemas describe present scalar values and repeated fields
with form/explode encoding. Optional fields, omitted lists and fields with defaults
are excluded from the required list. Each numeric status has one response
object. A collision lists the headers from all outcomes and uses `anyOf` for alternative
JSON schemas, which can accept the same body. `x-hirsel-outcomes` describes each origin,
the presence of `Hirsel-Result`, possible empty bodies, commitment and retry behavior.

### B-11: One-shot reads

One-shot reads accept state queries only; an Event entry has no one-shot read. A query returns `Answer[R]` with a value and an opaque CoverSet. A Read takes one of
`reads_max` slots or gives 503 `Refused(Overloaded)`. The handler joins under its Caller and
subscribes on PubIn with a retirement mark. It waits for the completing initial Batch under
the HTTP-5 handler deadline. The publisher's base version at subscription determines the Cover's rows
(runner G3). The WebSocket frame bounds apply over either transport.

The successful 200 body is B-9's batch JSON with exactly one complete group. `describe`
exposes this envelope over R and its slots. Compute Read returns R through B-5. `Ended` and oversize results follow B-7 and B-9,
deadline follows HTTP-5.

The handler pays for its session, inbox and mark. The publisher pays for the frame's rows.
Close inbox and mark and offer `Drained` before releasing the read slot. Failure or
cancellation releases the slot on task end and wakes the publisher as in §2.

**Release.** The writer checks the 200 head and entire body as one content unit at the rows'
version. A status derived from a publisher `Ended` is content at its version. A fixed status
without data passes unchecked. A dropped unit writes none of its bytes. Answer 503
`{"refused":"reset"}` with the refusal retry delay. A head passing the check carries its
whole body despite intervening commits. Check each SSE event, including `ended`, as a unit.
A dropped event ends that stream with `reset`. A read whose view exceeds
`place.subscription_read_bytes` is answered 503
`{"refused":"subscription_read_bytes","limit":L,"actual":N}` with no `Retry-After`;
`{"refused":"reset"}` remains for a release-check drop.

Each Describe slot carries K's canonical value schema immediately after its ordered key
schema and before the row value schema. Its u32 LE byte count and schema add
`4 + |key_json|` bytes to Describe and activation. The identity digest covers it. Check the
B-4 form at bind. The publisher decodes ordered row keys with the program's key codec, then
encodes with K's value codec under the row budget. Codec or budget errors take the
row-encoding failure path. This also applies to derived and `via` codecs. WIRE and Store
keys retain their ordered representation.

The value-codec re-encode applies only to the B-9 JSON envelope, which renders keys through
`key_json`. A managed route's `HttpRenderer` receives each row key as the ordered Store key
without its table prefix. These are the bytes a WebSocket `SubRow` carries. Decode them with
`std.codec.decode_key`.

### B-12: Stable operation IDs

An `op` is a program-chosen registry-unique address matching `[a-z0-9][a-z0-9_.-]{0,63}`.
One entry may have several ops. Neither route nor op contributes to B-6's Stream identity or
digest. K-1's keyed identity includes the op.

`POST /.hirsel/op/{op}` addresses a Stream, Keyed or Retired binding. Path fields move into
the query. The route and alias pass the same headers and body to a keyed claim. The
generated Stream client always uses the alias.

For a Stream op present only in the previous activation, resolve by entry key under runner
§6.

| Entry | Alias |
|---|---|
| Gone from the registry | Keep the alias. Assemble with the previous field mapping, argument schema and encoded defaults under B-4, without the gone decoder. For a new identity the Store commits `Failed(Gone)`. A retry gets the stored reply rendered with the previous schema and statuses. |
| Still live | Give 404 with no admission. The identity is still reachable over any live route to the entry or WebSocket Call. |
| Op drops out of both activations | Alias gives 404. A key in neither registry is `NoEntry`. |

The stored Outcome contains neither HTTP status nor op. A live entry's current statuses
render every Stream route to it, including retries of earlier calls (B-3). A gone entry uses
its previous statuses. A status change can therefore affect retries after deploy. Body bytes
remain the stored reply. A removed keyed op instead follows K-9.

## 4. Keyed operations

### K-1: The declaration

`bind_keyed(reg, binding, rule)` registers a recovered transact entry. The identity of a
claim is (op, Caller, key). A `KeyedRule[G]` supplies the claim function, `retention_ms`,
`keys_max` and `principal_keys_max`. `bind_retired(reg, op, method, route, retirement)`
supplies the claim function and former `keys_max` without an entry, field map or statuses.
Registration checks op, route and alias conflicts in either order.

Retention must be positive, at most 2^53 milliseconds, and longer than `deadline_ms`. Both
quotas must be positive and the principal quota cannot exceed the op quota. Each claim
header is a distinct lowercase RFC 9110 token. An active or retired keyed op without a claim
mint refuses open with `KeyedNoGrant(op)`. A call mint is unnecessary.

The first admission commits an op record containing entry key, argument and result
schemas, field mapping in declaration order, method, both statuses, retention and quotas,
`body_max` (the maximum decoded request body in bytes), `arg_max`, entry byte and step
bounds, encoded Outcome bound (`reply_max − 24`), deadline, claim function identity bytes (PROG-9) and selected header names.
It contains no credential. A route may move if its captures still
match the record's Path fields. Open compares active declarations with the record. For
retirement it checks method, claim identity, header names and captures, and checks declared
quota under K-8. A changed policy refuses open with `KeyedOpChanged(op, field)`. Each admitted claim records its encoded Outcome bound. A redeploy may change the reply declaration when every retained reply fits the new admission contract (Runner F12). Other policy fields keep their original open checks.

The function's identity catches a rename, signature change or substitution, and permits body
edits. A body edit changing how a claim is identified requires the application to rename the
function or bind a new op.

### K-2: The principal and the key come from application code

A keyed or retired binding runs its application claim function once per request in place of
`Wire.bind`, before prepare. The function receives a fresh G from the Place's claim mint and
a `ClaimRequest` of selected headers and body. Compare header names case-insensitively,
lowercase them and preserve arrival order, repeats and raw values. Bound the body by
`body_max`. Include Authorization only when listed. The route and alias supply identical
inputs.

Mint before copying the headers or body, so mint failure wins over copy failure. The mint
cannot wait. Its G is charged to `claim.mint_bytes` and its work to `claim.mint_steps`
independently of wire and trigger mints. Admitted HTTP requests bound pending mints. Run the
function under `claim_bytes` and `claim_steps`.

`Ok(Claimed{caller, key})` supplies the Caller and K-3 key. The same [issuer and subject rules](../../core/programs/runner/RUNNER-SPEC.md#3-sessions-principals-and-frames) apply to the claim and to a Wire binder. A rejected claim, fault or exhausted function bound gives 401 without admission. A claim that returns a Caller with an oversized subject gives `SubjectTooLong` and HTTP 400 under B-7. A mint
capacity or byte failure gives 503 with the binding unavailable retry delay. Mint fault or
step exhaustion gives B-7's 500 fault. Neither runs the function or admits a claim.

The application alone interprets credentials, checks signatures and chooses tenant and key.
A tenant selector can select a verification key but cannot authenticate the tenant by
itself. A function that checks freshness uses its own granted Clock, independently of Store
keyed time. Explicit recording covers those provider reads and secret verification verdicts.
`secret.verify_hmac_sha256` reveals only the verdict, and `hmac.equal` depends in time only
on input lengths. A signed body under an unsigned delivery ID authenticates the body alone:
a new ID denotes a distinct claim. Choose the application key according to the identity the
sender authenticates.

### K-3: The key

A key is 1–255 visible ASCII bytes (0x21–0x7E). Empty or invalid gives 400 and no admission.
Thus a function can distinguish an accepted request with no usable key from a failed
credential (`Error(())`, 401).

### K-4: The store control extension

Keyed claims are Store control state (F2). A successful body commits its application effects
and terminal control writes together. An application error or failed run commits only the
control writes, including its reply. The journal and checkpoint carry the keyed trees.
Under STORE AP1a, a serving commit carries no call record.

Let `O = len8 ‖ op`, `C = issuer u8 ‖ len8 ‖ subject` and `Q = O ‖ C ‖ len8 ‖ key`. Here
each `len8` prefixes its following bytes. Use `o`, `c` and `q` for their maximum encoded
widths, derived from B-12, the 64-byte Caller subject bound and K-3. Let `e = o + 8 + q` and
`p = o + c + 8 + q` be the expiry index key bounds.

| Tree | Key | Value |
|---|---|---|
| `keyed_ops` | O | K-1 record including both schemas, at most `op_record_max`; a larger record refuses bind |
| `claims` | Q | State u8 (3 Admitted, 4 Replied), 32-byte digest, u64 expiry (0 while Admitted), u64 encoded Outcome bound, then the arguments or encoded Outcome. The header is 49 bytes. |
| `claim_exp` | O ‖ expires_ms u64 BE ‖ Q | empty |
| `claim_pexp` | O ‖ C ‖ expires_ms u64 BE ‖ Q | empty |
| `claim_count` | O | u64 count of live or unreclaimed rows |
| `claim_pcount` | O ‖ C | u64 count for this op and Caller |
| `claim_open` | Q | empty, present exactly while Admitted |

The digest is B-2's digest over entry key and argument bytes. The op record supplies status,
result schema and run bounds. Delete zero counts. K-6 removes the empty, unbound op record.

Keyed time is the deciding Store run's `at` on main (STORE §1.7), the maximum of its
wall-clock reading and last committed time. Frames and checkpoints preserve it across
reopen. Admission, replies, reclaim, orphan sweep and open checks use this time. A decision
relying on expiry must either delete or replace the row in the same commit, or persist the
time floor before depending on it (K-9). A committed expiry cannot reverse.

### K-5: Admission

`admit_claim` decides in one Store run on main, at its keyed time. An Admitted row is live.
A Replied row is live if `expires_ms = NEVER` or `at < expires_ms`, where
`NEVER = 2^64 − 1`. An expired row is absent even when its stored bytes await reclaim.
Admission, both expiry indexes, the orphan sweep and the open check all use this test.

Apply the following cases in order.

| Row | Answer |
|---|---|
| Absent | Reclaim under K-6. If either remaining count is at quota or the Store cannot admit the row and K-7 reserve, give `Error(Full)` (503) and commit nothing. Otherwise commit Admitted with digest and arguments, insert `claim_open`, take the reserve and execute. Replacing an expired claim removes its old indexes and count contributions atomically. |
| Live, digest differs | `RequestMismatch` (422). |
| Replied, digest equal | `Duplicate` with stored reply, original op status and B-7's replay marker. |
| Admitted, digest equal, worker live | Join the worker. If this send reaches its own deadline first, `Abandoned` (409). |
| Admitted, digest equal, no worker | Start a worker or join the K-8 recovery run. No prior attempt can have committed effects without a reply. |

At most one worker holds a live claim. Each keyed send reaches the head under its own send
ID through the B-8 relay, with its own send, position and delivery charges. Only the Store
decides liveness and digest equality. Told carries the answer back by send ID, including
after claim expiry: an old send can still receive its old outcome while a new send of the
same key gets a new one. Claim, key, argument and prepare refusals before admission leave no
durable request state.

### K-6: Retention, expiry and reclaim

Set `expires_ms` to reply run `at + retention_ms` if strictly below `NEVER`, and to `NEVER`
otherwise, including when `at` itself is at the maximum. The reply commit stores expiry and
both index entries and removes `claim_open`. Admitted claims never expire. The keyed time is
fixed at the start of the reply run. A successful run takes at most `deadline_ms`, leaving
at least `retention_ms − deadline_ms` after commit in the absence of a forward clock jump.
At expiry the key becomes available for a new operation. Arrival before expiry does not suffice if Store admission occurs at or beyond it.

Fresh and duplicate replies marked `Idempotent-Outcome: committed` carry `Hirsel-Dedup-Until`,
the exclusive expiry in
unsigned decimal milliseconds or `never`. Refusals and replies leaving the claim Admitted
omit it. OpenAPI publishes `x-hirsel-retention-ms` and `x-hirsel-dedup: "horizon"`. The
operator selects retention to cover the sender's supported retry and redelivery windows.

Backward wall-clock motion holds keyed time at its committed floor and can lengthen
retention. A forward jump can expire finite claims and can give new replies `NEVER`. A later
rollback cannot revive a committed expiry. `NEVER` sorts after finite expiries and keeps the
op record live.

**Quota reclaim.** In the admission transaction, first reclaim up to a reclaim batch of
expired rows at the principal index front if it is at quota. If the op is then at quota, do
the same at its op index front. Delete both index entries and update both counts with each
deletion. An expired front frees a row in its step. A full scope with only live rows refuses
even if another principal has expired rows. K-7's resident admission still applies.

**Unbound ops.** K-9 ensures all their rows are expired. After each group and at each
recovery tick, examine at most the orphan examination limit of op records and expiry entries
together. Walk `keyed_ops` and each orphan's `claim_exp` range in key order. Bound records
cost one examination. Delete up to a reclaim batch per sweep and remove the last counts and
record when empty. The cursor holds at most an O and an expiry index key, wraps at the end
and restarts at open. A deleting sweep must fit the unreserved resident limit. A refused
commit leaves both state and cursor intact. For N op records and rₒ orphan rows per orphan
op o, a pass needs at most `N + Σₒ (ceil(rₒ / reclaim batch) + 1)` admitted sweeps.

### K-7: Cardinality and bytes

`keys_max` bounds live or unreclaimed rows per op and `principal_keys_max` per (op, Caller).
Counts change atomically with the rows. With K-4's widths and the Store entry charge
`E(k,v) = 62 + round8(k) + round8(v)`, the resident bound includes:

| Object | Charge |
|---|---|
| Claim and possible expiry/open entries | `E(q, 49 + max(arg_max, reply_max − 24)) + E(e, 0) + E(p, 0) + E(q, 0)` |
| Per op | `E(o, 8) + E(o, op_record_max)` |
| Per op and Caller with rows | `E(o + c, 8)` |

One binding costs at most its per-op charge plus `keys_max` times the claim and per-Caller
charges. The sum counts against `resident_limit`.

**Terminal reserve.** Each Admitted claim reserves room for a control-only reply even when
other claims commit and snapshots retain the old roots. Charge its row at maximum argument
or reply size at admission. Reserve both expiry insertions without taking credit for
deleting `claim_open`. `frame_max(claim)` is the journal frame and section headers plus four
control edits at their format overhead and bounded payloads: put `claims(q, 49 + reply_max − 24)`,
put `claim_exp(e, 0)`, put `claim_pexp(p, 0)` and delete `claim_open(q)`.

Let `n_max = floor(resident_limit / 70) + 1` and `h = 1 + ceil(log2(n_max))`. Four tree
edits, each with up to `6h + 2` stamps at the Store's 32 KiB page allowance, bound the
retained-root peak. The terminal reserve Rₜ includes the expiry charges, frame and
retained-root peak. Account for the difference between the actual and maximum row charge
until terminal publication. A success's application writes draw from unreserved room.

`reserved` sums Rₜ over Admitted claims. Every commit fits `resident_limit − reserved`,
except that a claim's own terminal commit may spend its Rₜ. It releases that reserve
atomically with its reply. Refusal preserves the entire reserve. Refusal of application
effects for room leaves an ownerless claim for K-8.

Each open claim also holds `frame_max(claim)` of journal credit. Every append must fit
uncovered bytes plus its frame within the hard journal limit less all credit remaining after
publication. A checkpoint refusal leaves credits intact. Total journal credit is at most
`reserved`.

At writable reopen, rebuild the credits of main's outstanding claims from `claim_open` and
stored op bounds before admitting work or recovery. Recovered uncovered journal bytes plus
their terminal frame bounds must fit the journal limit, or open refuses with
`Full(Journal(c))`. The exact recovered Memory charge plus claim-row padding and terminal
reserves must fit the Memory-row allowance left by the recovered writer plan, or open refuses
with `Full(Resident(c))`. Price each reserve at the full resident limit. The allowance
subtracts the cache, dirty allowance, pager task grant and cut-pin grant whenever the pager
runs, including for an all-Memory catalog with deferred frees. A refusal's capacity `c` gives
the required total and the available bytes. Subsequent admissions use the same allowance
(core/programs/store/STORE-SPEC.md, "Outstanding keyed claims at writable open").

### K-8: Crash recovery and the recovery queue

The durable admission retains the arguments. The claim key supplies the Caller at recovery.
On open, enqueue each `claim_open` claim. A commit refused for room (`NoRoom`) also makes a
claim eligible. Maintain one membership per ownerless claim in this open and at most one
FIFO entry per member. A duplicate enqueue has no effect. A successful terminal commit by
any worker retires membership and queue entry. The refusal count survives dequeue,
re-enqueue and client workers. Only the next open resets it.

For `n = Σ keys_max` over active and retired op records the head reserves both membership
and FIFO storage at open. For an `omap` with key/value slot widths x, y and p owned bytes
per entry, the charge bound is `C(n,x,y,p) = 2 ceil(n/16) × (104 + 32 × (x+y)) + n × p`. The
two bounds use (24,24,round8(q)) and (8,24,round8(q)) respectively. Add one timer
(`T(0) + timer allowance`) and an inbox tick slot. Refund when the head ends. Price the
fixed writer limit from the declarations. A stored quota mismatch gives
`KeyedOpQuotaChanged(op, declared, stored)` at open before any recovery write.

After a group and at each [`place.keyed.recover_ms`](../operator-settings.md#place-keyed-recover-ms)
tick, if no recovery run is active, take the FIFO front and check that it is still Admitted and has no worker. Skip a held claim without
erasing its refusal count. Recovery needs neither client retries nor unrelated traffic. Use
the stored arguments, entry key, byte and step bounds and deadline. A matching arriving send
joins the run. A retired or missing entry receives the reserved control-only `Failed(Gone)`.

After a refused commit by **any** worker, raise the count and re-enqueue at the back. At
[`place.keyed.recover_max`](../operator-settings.md#place-keyed-recover-max) refusals in the
open, commit the reserved
`Failed(OutOfBytes(Room{requested, available}))`, using the Capacity of the refusal that
reached the threshold. This makes progress even when one front claim cannot fit its
application writes. A crash after the terminal commit but before delivery yields `Duplicate`
on a live retry. K-4 and K-6 also make reply, effects, indexes and reclaim crash-atomic.

### K-9: Removing a keyed op

Keep a `Retired` binding while an op has live claims. Its method, claim function, header
names, quota and capture set must pass K-1 and K-8. Both its route and alias run K-2. The
record supplies fields, schemas and statuses. A retry can still render the original reply
through any number of deploys, including a deploy changing the entry's result type.

`prepare_retired` checks the op's attenuation and assembles arguments in declaration order
from the record's schema, defaults and mapping, using B-4 (alias Path fields come from the
query). Schema failure gives 400 with `Bad.kind`. The gone decoder and its `via` validator
do not run. Equal canonical bytes reproduce the original digest using the recorded entry
key. Check byte budget and deadline against arrival. The prepared send carries the claim
identity, entry, bytes, digest, budget and deadline.

At main's last committed `at`, apply K-5's liveness then digest checks. A live mismatch
gives 422. A matching reply is a duplicate under the op's saved statuses. A matching
Admitted claim joins recovery as a gone entry. An absent claim gives `Failed(Gone)` (500),
without committing or executing.

At open, after rebuilding reserves but before admission, recovery or sweep, an op record
with no binding requires a commit on main to persist the time floor used by the check, even
with no row edits. If it cannot fit, refuse open with `Capacity(reserved)`. A live row
refuses open with `KeyedOpDropped(op, last_expiry_ms)`, using `Never` for Admitted or
non-expiring rows. When every row is expired the binding can be removed. K-6 owns cleanup.
The persisted floor prevents a later rollback from stranding a live claim.

An install, whether cold or resident, applies the same checks, together with the K-1 and
K-8 comparisons of active and retired bindings, to the Store state it replaces before its
activation commits. The time floor the check used commits with the activation itself. A
refusal reports the open error and leaves the prior activation and Store head unchanged.

### K-10: What keyed operations are not

B-3 defines eligible entries. K-4 and K-5 own all durable deduplication state. HTTP keeps no
separate result cache.

## 5. Outside inputs

HTTP obtains outside inputs through granted Net, Clock and Random operations (CAP-8).
Recording is an explicit operator diagnostic (CAP-9). Only Store commits recover durable
request state. Routine logs identify sessions by Caller and exclude Hello and Welcome
bodies, token headers and Random deliveries. The
[recording contract](../recording.md#credentials) governs tape access.

| Input | Observation point |
|---|---|
| Net | Listener bind address, accepted peer, receive bytes with fragmentation, sends with offered buffers and deadline at issue and accepted count at delivery, and each readiness or deadline wake |
| Monotonic clock, setting time | Accept, HTTP-5 phase and output start, refusal and finish, B-2 arrival, B-8 send timer, stream commit and timer arms, upstream relay read and K-8 recovery timer arm |
| Monotonic clock, checking time | Between successful operations under one deadline, after a handler wait, at each stream owner event and at relay Ask acceptance |
| Wall clock | Once per response head (Date), the binding-expiry checks and wall alarm (B-9), and the Store run's keyed time (K-4) |
| Application grant | K-2's optional freshness read and secret verification |
| Random | Fresh anonymous Caller subject |

A read to set or check a deadline is a fresh provider read. Check reads occur between
operations, at most one more check than operations in a phase. A stream handover carries its
deadline without another set read. Store time and Date are independent. A maximum keyed time
does not imply an invalid Date.

Scheduling inputs include the ready-batch cancellation point, admission outcomes, channel
offers and receives, retirement wakes and sweeps, and the recovery queue's starts. Request
views, framing, routing, JSON, digest, SSE bytes, credit and timer decisions, byte charges
and step accounting are computed from the run. Serving a built asset adds no file read.

### B-13: Freshness and positions

A one-shot read (B-11) and a B-9 subscription of a state query may carry one request header,
following [RUNNER-SPEC §16](../../core/programs/runner/RUNNER-SPEC.md#16-readers):

    Hirsel-Freshness: primary | stale=<ms> | at-least=<position>[,<position>]…

A reader that receives an unbound request, or whose credential binding answers
`Anonymous`, relays the whole exchange to the holder before sending a response head.
It forwards the original credential and freshness headers, including SSE's
`Last-Event-ID`. The holder binds the request and owns its session under §3 of
RUNNER-SPEC. Loss of the relay ends the exchange.

- `primary`: the holder answers. A reader forwards the request.
- `stale=<ms>`: 1–20 decimal digits whose value fits u64. Answered from a state whose head
  observation began at most `min(ms, the entry's max_stale_ms)` before the read was taken.
  The holder always meets it.
- `at-least=<p>,…`: answered at or above the highest listed position of this store and
  branch. This HTTP list can contain positions from several domains. Only positions of
  the requested domain constrain it. Wire Hello carries a single bookmark under §16.3 R2. The
  holder answers below the bound with a Reset (§16.3 R5): 503 `{"refused":"reset"}` on a
  one-shot read or before the B-9 head, the `reset` event after it. A reader that cannot
  cover an SSE reconnect bookmark after one observation relays the whole request under
  its remaining deadline (HTTP-5). Other bounded reads follow RUNNER-SPEC §16.2. If a
  reader must forward a behind read and cannot reach the holder, it
  answers 503 `{"refused":"behind","applied":"<position>"}`.
- absent: `stale=<max_stale_ms>` on an entry declared `Reads.Follower(max_stale_ms)`,
  `primary` on every other entry. The header only tightens the declaration; on an entry
  declared `Primary` every mode is served by the holder.

A repeated header, an unknown mode, an empty or non-decimal `ms`, a value above u64, an
empty list item and a malformed position each give 400 `{"refused":"freshness"}` before any
read. So does the header on any entry that is not a state query.

**Positions.** A position is opaque to clients: they keep it, send it back and compare
nothing. Its text is the unpadded base64url (RFC 4648 §5) of 28 bytes: the store id's `hi`
and `lo` (u64 LE each), the branch (u32 LE) and the version (u64 LE). It fits one header
line and one SSE `id` field. Text that does not decode to exactly 28 bytes, padding
included, is malformed.

**Response headers.** Every answered one-shot read carries

    Hirsel-Position: <position>
    Hirsel-Served: holder | reader; age=<ms>

`Hirsel-Position` is the position of the body's content. `age` is the time from the head
observation covering the answer to the moment the read was taken; the holder omits it. A
B-9 head carries `Hirsel-Served` only: its positions travel as `batch` event ids. A released
Stream commit carries `Hirsel-Position` (B-7), so the client can read its own writes.

**Generated client.** The client keeps one bookmark per bound HTTP API: the set of positions
it has received and not yet seen covered. Positions are never compared. Each Query read and
each Query subscription sends the whole set as `at-least`. An answer at position `p` to a
request that sent set `S` covers `S`, so the set becomes `(set − S) ∪ {p}`; concurrent
requests stay sound. A write adds its `Hirsel-Position`. A stream resumes with its newest
batch id as `Last-Event-ID`. The client retries 503 `{"refused":"reset"}` on a subscription
after jittered backoff, as after a Reset.

### Public Front route policy

A group registers an HTTP front with a list of names and a nonempty list of
`EdgePolicy` records. Exact hostnames take precedence over single-label
wildcards. Within the selected hostname the longest matching path prefix wins.
A prefix ends at a segment boundary. The selected group receives the original
target. One policy with `prefix: None` can serve the hostname's remaining
paths. Only the fallback routes the reserved Place and challenge targets.
Duplicate bindings and mixed stream and HTTP bindings for a name refuse registration.

The Front selects Wire for `/hirsel` and paths below that segment, including
`/hirsel/manifest.json`. Other paths select HTTP. `HttpOnly`, `WireOnly`
and `HttpAndWire` admit exactly the named protocols. A disallowed protocol
gets 404 before dispatch, even with an HTTP catch-all. A failed upgrade or
a refused request ends at the selected destination. A private prefix
returns 404 through every alias and ordinary keyed route to that group.

A [published birth](launch.md#front-route) has its own origin,
`https://<birth>.<suffix>`. Dev uses `http://<birth>.localhost:<port>` on
the bound listener. Both protocols use that origin. Its hostname selects
only that birth, and a request there cannot select another Place by key.
A wrong suffix, foreign port or unpublished birth gives 404. On TLS the
birth's authority must match the negotiated name. Routing by authority
applies on HTTP/1.1, HTTP/2 and HTTP/3. A path prefix on a shared host
gives no origin isolation.

The Front checks the authority on each request, including requests on an
existing connection. An unknown authority or a TLS authority different from
the negotiated SNI receives 421. A known hostname with no matching policy
receives 404. A malformed or repeated Host field receives 400. Canonical
origin-form paths begin with a slash. Empty interior segments, dot segments,
backslashes, fragments, encoded separators, escaped unreserved characters
and noncanonical percent escapes receive 400. A route can forbid a query,
including an empty query. A method outside a nonempty allowlist receives 405.

A trusted-peer rule names immediate peer CIDRs and a single client-address
header. The Front accepts one literal IP in that header only from a listed
transport peer. A missing header leaves the socket peer as the client.
Repeated or malformed claims from a trusted peer receive 400. The Place
receives the selected address separately from the request fields. The Front
removes common forwarded-address headers and every identity header that the
dialed site or any site of the destination group configures, whichever path or
key selected the Place.

Rate admission is shared across transports for each group, path binding and
client IP. The configured rate repays one request's debt per
`window_ms / requests`. An idle client may send one request plus its burst
immediately. A new source receives 429 when the route's client table is full.
A full directory rate table also returns 429. Acknowledged, active exchanges
hold a route concurrency slot through completion or cancellation. A full
concurrency limit or unavailable admission service returns 503. Both refusals
carry Retry-After. TLS handshake admission precedes these HTTP decisions.

The route can bound decoded request-body bytes and time to read the body.
An oversized declared or streamed body receives 413 and an expired body read
receives 408 while a response can still start. Once response bytes have been
sent, the Front ends the exchange on a body refusal. Bodies stream under the
transport's existing credit.

Each route can replace named response fields, including isolation headers.
The Front removes cookies in both directions on an anonymous static route.
Requests carrying Authorization or a retained Cookie, and responses carrying
Set-Cookie or an upstream no-store directive, receive Cache-Control: no-store.
A static cache header cannot override that decision.


### B-14: Dynamic reply content coding

On HTTP/1.1, HTTP/2 and HTTP/3, the Front can stream gzip for a dynamic reply relayed from a
Place. `std.http1.dynamic_coding` decides every reply under HTTP-19, so compression is denied
unless the Place declares the reply secret-free.

- **Declaration.** A handler calls `std.http.declare_secret_free(mut response)`. The Place's
  serving connection sends the exchange's `SecretFreeReply` decision on the exchange's own
  channel before the reply head, and the Front marks that exchange `SecretFree`. Each exchange
  starts `Undeclared` and the mark never outlives it. No request or reply field sets it,
  including `Cache-Control: public`, Cookie, Authorization and `Sec-Fetch-*`.
- **Eligibility.** The reply carries exactly one Content-Type, and it is `application/json`,
  `application/javascript`, `application/xml`, `image/svg+xml`, `application/wasm`, or a
  `text/*` type other than `text/event-stream`. Its body is at least 512 bytes or of unknown
  length. A 304 without Content-Type is eligible, as it stands for its 200.
- **Vetoes read before the rewrite.** The Front reads `no-transform`, `private`, `no-store`,
  Set-Cookie and a Vary naming `Cookie`, `Authorization` or `*` from the Place's own head
  before a route policy (HTTP-18) replaces or strips any field. A veto in the Place's head or
  the rewritten head holds. When a route policy replaces Cache-Control, the Front keeps the
  Place's `no-transform` (RFC 9111 §5.2.2.6).
- **Passthrough.** 1xx, 204, 205 and 206 replies, and replies carrying Content-Encoding,
  Content-Range, Trailer or `Accept-Ranges: bytes`, pass through unchanged. So does every
  undeclared or vetoed reply, without an added Vary.

HTTP-14 controls static representations.

Negotiation follows HTTP-19's `std.http1.negotiate` over identity and gzip. A declared
eligible reply varies on Accept-Encoding even when it is sent as identity. The gzip
representation carries `Content-Encoding: gzip` and weakens a strong ETag once.
HTTP/1.1 carries it as chunked and HTTP/2 and HTTP/3 carry it in DATA frames, without
Content-Length. A HEAD reply carries the head its GET would, with no body, no encoder and no
invented Content-Length. A 304 carries its 200's Vary, weakened ETag and cache policy, with or
without Content-Type. The Front streams bounded chunks. A successful decode yields the exact
body bytes written by the Place. SSE events pass through as the Place writes them.

Each encoder takes one 32 KiB grant. If the grant does not fit, or an HTTP/2 or HTTP/3
connection's one encoder slot is busy, the reply goes out as identity with its
`Vary: Accept-Encoding`.

### B-15: Edge Front HTTP/3, `Alt-Svc`, priorities and `GOAWAY` drain

When the Edge Front holds a public UDP 443 socket alongside HTTPS on TCP 443, it serves
HTTP/3 over QUIC v1 (`hirsel.ai/h3` and `hirsel.ai/quic`) into the same Place router and
Front directory as HTTP/1.1 and HTTP/2:

- **Multi-SNI certificates and key confinement:** the QUIC endpoint synchronizes its
  SNI identities from the Edge's `std.https.Server` (`certs@1` rows unwrapped with
  `tls_serve` alone; QUIC `CertificateVerify` signs only through `secret.sign_tls_server_verify`).
  No fallback identity is installed at the edge, so an absent or unrouted server name is
  declined with `unrecognized_name`.
- **Work-bounded stream credit (A4):** `hirsel.ai/h3` holds each admitted client
  bidirectional request stream's QUIC credit until the Place handler's work finishes and
  releases its exchange. A client stream reset or `STOP_SENDING`, or a server-initiated
  stream reset, never returns `MAX_STREAMS` credit early, keeping live handler work at or
  below the configured concurrency cap.
- **`Alt-Svc` advertisement:** while HTTP/3 is active on the Edge Front, final HTTP/1.1
  and HTTP/2 responses on TCP 443 carry `Alt-Svc: h3=":<port>"; ma=86400` unless the
  response already carries an `Alt-Svc` field. The connection's TLS server name must have a
  QUIC identity, its own or its wildcard's, so a name whose only certificate has an RSA key
  is never advertised. A certificate or route change updates the advertisement on open
  connections. When HTTP/3 is absent or draining under `Stop(D)`, and on plain port 80,
  `Alt-Svc` is omitted.
- **RFC 9218 priorities:** HTTP/2 and HTTP/3 apply the same route urgency defaults
  (document `u=1`, script/style/wasm `u=2`, calls `u=3`, SSE `u=3, i`, images/fonts/media
  `u=5, i`), overridden by a request's `Priority` field. On HTTP/3, an early
  `PRIORITY_UPDATE` frame received before `HEADERS` is preserved rather than overwritten by
  the route default, and any later `PRIORITY_UPDATE` frame updates the QUIC stream's
  urgency immediately.
- **RFC 9114 §5.2 graceful `GOAWAY` on `Stop(D)`:** when the edge receives `Stop(D)`, it
  clears `Alt-Svc`, refuses new HTTP/3 connections, and sends Phase 1
  `GOAWAY(2^62 - 4)` on every live HTTP/3 connection. After one PTO (bounded to half the
  remaining drain budget and at most 1 s), Phase 2 sends `GOAWAY(cutoff)` where `cutoff`
  is the next stream identifier above the highest accepted request. Streams below `cutoff`
  complete normally; streams at or above `cutoff` are refused `H3_REQUEST_REJECTED`
  without entering a handler. Each connection closes once quiescent, and anything left
  closes at `D`.
- **Explicit rejections:** `SETTINGS_ENABLE_CONNECT_PROTOCOL` is `0` (WebSocket over
  HTTP/3 is rejected), plain `CONNECT` returns 501, 0-RTT writes are not accepted, and
  kTLS is not used.

## Law references

| Laws | Owning contract |
|---|---|
| L1, L2, L2p | HTTP-3 and HTTP-4 |
| L3–L6, L11a | HTTP-1, HTTP-5–9 and HTTP-15 |
| L-route, L-asset | HTTP-11 and HTTP-14 |
| L7, L7r, L7o, L8, L9 | HTTP-10, HTTP-13 and §2 |
| FE1–FE16 | HTTP-18 |
| FE17–FE19 | HTTP-18 client identity |
| L10, L10j, L11–L14, L-op | B-2–7, B-12 and B-13 |
| L15, L16, L9p | B-8, B-9, B-11, B-13 and §2 |
| L17–L20, L19r, L20t, L21k, L21r, L-retire, L-claim | K-1–9 |
| L22 | HTTP-10 upgrade |
| L-connect | HTTP-4(8) and HTTP-10 CONNECT |
| L23, L23k | §5 and K-4–9 |
| `http_content_coding:content_coding_negotiation`, `http_content_coding:dynamic_compression_safety`, `http_content_coding:dynamic_field_rewrites` | HTTP-19 |
| `runner@1/runner/front_dynamic_gzip_round_trip`, `runner@1/runner/front_dynamic_gzip_preserves_identity`, `runner@1/runner/front_dynamic_coding_survives_edge_rewrite`, `runner@1/runner/front_h3_dynamic_coding_follows_place_declaration` | B-14 and HTTP-19 |
