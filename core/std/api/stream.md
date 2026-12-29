# HTTP streams

[HTTP](http.md). [Specification](../../../docs/spec/http.md#2-stream-ownership).

`lease(milliseconds)` constructs the positive lifetime used by `http.Config.lease`.
Zero returns `Error(ZeroLease())`. `DEFAULT_LEASE` is 300,000 ms.

`spec(request, status, bounds, state, producer)` encodes the initial state
and reserves a prefix for the response head in one block. `header` adds a
response field. Refusal to enter the byte bound returns Allocation. A refused
allocation in the body raises Capacity. Return `Stream(spec)` from a route with a `stream_bytes`
allowance. The supervisor admits the group before the first response byte.

`spec`, `spec_owned`, `spec_contextual` and `spec_fixed` accept statuses
200 through 599 except 204 and 304. They require a positive `event_max`.
The minimum `producer_bytes` is three times `event_max`, plus the server's
`state_max` for `spec`. A smaller budget returns `ProducerLimit`. Overflow
in that minimum or in `producer_bytes + 288` for the producer task returns
`InvalidStream`. The encoded seed must fit `state_max`. If the complete
head exceeds the reserved prefix, `prepare` returns `HeadTooLarge` even
when the supplied output buffer has more room.

The producer is a function that takes a `Seed` and calls
`produce(take seed, next)`. The `next` function mutates its decoded state
and returns one nonempty event, `None` at EOF, or an error. The producer
starts after the first head byte, decodes the state once in its own task and takes one of two credits
before entering the event's byte and step bounds. The writer releases a
credit after sending the complete event.

Without an explicit length, HTTP/1.1 uses one chunk per event and a
terminating chunk for a complete body. HTTP/1.0
delimits with a close. HEAD sends just the head. A committed
`text/event-stream` gets heartbeat comments while the writer and queue
are idle, and `Cache-Control: no-store` and `X-Accel-Buffering: no` unless
its fields set them. A producer that fails, or returns an empty or oversized
event, ends the stream without the terminating chunk. For streams without an
explicit length, the lease begins at the first response byte and covers the
whole stream. An idle lease can end cleanly after heartbeats. If the lease
cuts off queued or in-flight data, the connection closes without a terminating
chunk. Stop, read failure and excess input also leave the body incomplete.
Expiry and revocation abort ordinary streams. A managed SSE owner can send
its final expiry event with `managed_expired`. The writer reports `EndSent`
only after writing that event and, for chunked HTTP/1.1, the terminating
chunk under the same deadline. A stop or expiry observed before the commit notification
prevents the producer from starting.

While a guarded head or chunk is stalled, the writer checks the guard
every 100 ms. Before the first byte, authorization expiry takes precedence
over an equal head deadline and returns 401 in the request's HTTP version.
If the head deadline comes first, the server returns 503.
`stream_watch.both` registers both keys on the first available desk.
Desk senders cannot be compared, so a paired guard also checks both
readers every 100 ms in case the other authority sweeps a different desk.

For a managed SSE event, the writer checks the release fence after each
authorization probe until it sends the first byte of the chunk prefix or
unchunked payload. If the event was superseded, the owner receives
`UnitDropped` and can send a reset. Once a byte has left, a later fence
change does not split the event.

The observer forwards a failed producer task's cause chain when the owner
receives its join notification. A producer that reports an error through
`next` can end the body without raising a task failure. Cancellation can
also end observation before a cause arrives. The group cancels and joins
its children on exit.

`spec_owned` moves a sendable owning callback into the admitted producer.
The callback receives the stream's clock and the caller's optional directory
grant. It can call `produce_owned` with already-owned state. Each item follows
the same credit, byte and step bounds as `produce`, and a disconnected peer
cancels the producer. The callback may capture plain functions selected by
the route configuration.

`spec_contextual(request, status, bounds)` reserves a regular producer stream
whose state comes from `http.serve_with_promotion_context`. Its `PromotionConfig.make_stream` factory
receives the originating connection's supervisor state after a slot is
available. It can return `None` to refuse promotion. Pass the typed result to
`drive_contextual(take work, take state, producer)` in that server's driver.
The producer `fn(take Seed, Clock, take P) waits` can call `produce_owned`
with a `send` state that holds capabilities or resources. The normal stream
credit, byte, step, lease and cancellation rules apply. Use `needs_context`
to detect offers that require a supervisor factory, including managed streams.

`hold_send_credit(mut spec, take credit)` attaches one `http.SendCredit` to a
stream specification. The spec carries the credit through preparation and
promotion; it returns when the last wire owner settles: a finished stream, a
disconnected peer or a refused promotion. A duplicate attachment refuses and
keeps both credits with their owners.

Proxy bodies use [`http.response_relayed`](http.md), an ordinary reply that does not promote a stream.

`spec_fixed(request, status, length, bounds, take pull, take driver)`
gives a stream an explicit `Content-Length`. The driver receives the pull
endpoint as a resource argument and can call `produce_pieces`. A `Read` on
that endpoint asks for a nonempty prefix of up to `length` bytes at `offset`
and is answered with a `Slice`: `slice(take backing, at, len)` names a range
of a `Shared[Bytes]` backing, and `slice_bytes` reads it in place. A
`produce_pieces` item is a `Piece`, either `Made(b)` or `Lent(slice)`.
Both must be nonempty. For `Made(b)`, `list.capacity(b)` must fit
`event_max` even when the used length is smaller. A lent slice counts
only its length against `event_max`. The writer sends the slice straight
from its backing, which stays charged where it was made. The writer
sends raw bytes, refuses any item that would overrun the length, and
suppresses heartbeat comments. After each completed write, including the head,
the owner allows up to `Config.write_ms` for the next item. Each write has its
own `Config.write_ms` deadline. A timeout, read failure or fence can close
this response before its advertised length is delivered. `content_length`
returns the explicit length when one was set.

## App publication

`stream.publish(host, owner)` declares a hosted Place as the sole destination for an SNI hostname. The checked App plan rejects conflicting HTTP, TURN and stream claims. The host binds a separate loopback stream listener.
