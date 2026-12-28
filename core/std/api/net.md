# Graceful TCP completion

`finish(take write_half, take read_half, clock, deadline_ns)` composes the
existing half releases and recv. It first releases the WriteHalf, which sends
SHUT_WR without closing the descriptor while the ReadHalf is alive. It then
drains raw TCP bytes with an 8192-byte scratch buffer to EOF, Reset or the
unchanged absolute deadline, and finally releases the ReadHalf.

`FinishError` reports `Network(NetError)`. If the deadline expires, the
result is `Network(TimedOut)`, even if the peer keeps sending. A refused
scratch allocation raises `Capacity` and cleanup releases the read half.

The clock is checked between successful reads, so try-first core operations
cannot extend the composite deadline. Cancelled task cleanup still releases
the remaining half. Finishing sends no application protocol frame and does
not acknowledge application delivery. The protocol writer must flush its Close
before calling finish.

This composes the socket half ownership rules with no provider ABI change.
It follows TCP half-close/drain practice in Go and Tokio; ordinary drop alone
cannot prevent unread input from making final close reset the connection.
Goose's hypothetical socket sketch has no graceful completion operation.

## TCP addresses and peer selection

`net.local_addr(socket)` and `net.peer_addr(socket)` return the connection's
local and remote IP address and port. `net.listener_addr(listener)` returns the
listener's bound address, including the port selected from the matching grant after a port-zero
listen. These operations borrow their handles
([socket operations](../../../docs/spec/net.md#net-1-socket-operation-declarations)).

`std.net.accept_from(mut listener, peer, until)` accepts a connection from an
expected IP address and port, closing other accepted connections. It preserves
the original deadline across accepts.

`std.net.read_exact(mut reader, mut out, count, until)` reserves `count` bytes
in `out` and appends `count` bytes from `reader` under one absolute deadline. It
returns `Ok(true)` once all `count` bytes arrive, `Ok(false)` if the stream ends
before `count` bytes, or `Error(NetError)` on failure or timeout. `Ok(false)`
and `Error` leave `out` at its entry length.

## TCP options

`host.connect` and `host.listen` open with `net.tcp_defaults()` (`nodelay: true`,
`notsent_lowat: 0`, no keepalive). The host adds no per-path option of its own: a
server that wants write pacing passes `notsent_lowat` in `host.listen_with`, and every
caller-visible option comes from `TcpOptions` and `host.tcp_set_option`
([NET-1](../../../docs/spec/net.md#net-1-socket-operation-declarations),
[NET-1a](../../../docs/spec/net.md#net-1a-socket-option-allowance-timestamp-and-info-contract)).
Linux listeners and UDP binds can opt into load distribution with `reuse_port: true`.
Set `cork: true` to hold partial TCP segments and use `Cork(false)` to flush them.
Read the requested and actual socket buffer sizes with `net.tcp_options`,
`net.listener_options` or `net.udp_options`. The kernel may grant less than requested.
UDP options and single-socket group ownership are specified separately in
[NET-16](../../../docs/spec/net.md#net-16-udp-groups).

## Name lookup

`std.net.lookup(n: Net, mut out: List[Ip], name: String, until: Until) -> Result[(), LookupError] waits`
reserves room in `out` for 16 more addresses under the current limit, calls `host.resolve`
([name resolution](../../../docs/spec/net.md#net-11-name-resolution)) and appends the addresses
in resolver order, up to `out`'s spare capacity. `LookupError = Network(NetError) | NoAddress`.
An error leaves `out` at its entry length.
`NoAddress` is a name with no address, which `host.resolve` reports as `Ok(0)`, so callers
of `lookup` do not mistake an empty result for success. That is how Go's `LookupIP` reports
"no such host". Call `host.resolve` directly to choose the bound.

- **Authority.** A `Resolve` rule of `n` must cover `name`. Otherwise the result is
  `Network(Denied)` and no query is sent. Connecting to a result still needs a `Connect`
  rule.
- **Charging.** The list admits room for 16 `Ip` values once, and refunds it on
  failure. The host operation admits nothing.
- **Failures.** `Network(Aborted)` on cancellation while waiting, `Network(TimedOut)` at
  `until`, `Network(Unreachable)` for a temporary resolver failure, and
  `Network(Other(code))`. A refused list allocation raises `Capacity`.
- **Replay.** One `RESOLVE` issue and delivery. A replay returns the recorded addresses
  without a query.

## Numeric addresses and prefixes

`net.parse_ip(text: String) -> Result[Ip, ParseIpError] noalloc` accepts IPv4 dotted
quads and the IPv6 text forms in RFC 4291 §2.2. IPv4 octets are decimal and
forbid leading zeroes. IPv6 allows leading zeroes within a group, one `::` for
one or more zero groups, and a final dotted quad in place of two groups.
`net.parse_addr(text: String) -> Result[Addr, ParseIpError] noalloc` accepts `v4:port`
and `[v6]:port` with a decimal port in `0..=65535`. Both parsers require the
whole input to match and report `Invalid(byte_offset)` on refusal.

`LOCALHOST_V4`, `LOCALHOST_V6`, `UNSPECIFIED_V4`, and `UNSPECIFIED_V6` name
the loopback and wildcard addresses. `localhost(port)`, `localhost_v6(port)`,
`unspecified(port)`, and `unspecified_v6(port)` pair them with a `u16` port.

`v4_bits(ip)` and `v6_bits(ip)` return `Option[u32]` and
`Option[(u64, u64)]`, respectively. Each returns `None` for the other family.
`from_v4_bits(bits)` and `from_v6_bits(high, low)` construct the matching
address. The numbers are in network order, with the high IPv6 half first.

`net.push_ip` appends dotted IPv4 or RFC 5952 IPv6 spelling, including dotted
mapped IPv6.
`net.push_addr` appends the canonical IP and decimal port, using `v4:port` for IPv4
and `[v6]:port` for IPv6. Its output is accepted by `net.parse_addr` and preserves
IPv4-mapped IPv6 as a mapped `Ip`.
`net.parse_canonical_ip` also accepts mapped IPv6 in canonical all-hex
spelling and performs no heap allocation.

`net.prefix(ip, bits)` and `net.parse_prefix(text)` check the length for
the address family and clear host bits. `net.network` and
`net.prefix_length` give the first address and prefix length.
`net.contains` and `net.overlaps` compare addresses only within one
family. `net.push_prefix` appends the canonical network address and
decimal length. `unmap_v4(ip)` returns the IPv4 form of an IPv4-mapped IPv6
address and returns other addresses as supplied. `parse_unmapped_prefix`
requires a canonical address and subtracts 96 from a mapped prefix's length to
produce the IPv4 prefix. A mapped length below 96 is invalid.

## Address refusals

`std.net.push_error(mut out, error, direction, address)` appends the attempted endpoint, for
example `Denied: Connect IPv4 192.0.2.7 port 443`. For a rejected UDP batch,
`net.denials(n).last_missing` identifies the first uncovered destination in that batch
until another missing-rule refusal on the same provider replaces it.

## Shared receive credit

`std.net.shared_add_credit(mut s, take r, key, credit)` registers a read half with a
byte allowance. Each take spends its returned byte count. `std.net.shared_credit(mut s,
key, credit)` replaces the remaining allowance. Set it to zero to pause one member
while other members continue, then set it to the next allowance to resume.
Both operations return `Result[(), NetError]`. [Shared receives](../../../docs/spec/net.md#net-20-shared-receives)

## Selective receive and service-class control

`net.SelectScheduler`, `net.SelectiveSet`, and `net.ClassSetControl` build generic
service-class selection over `host.shared_hints` and `host.shared_take_selected`:

- **Monotonic host keys.** Every admitted member receives an opaque `SelectiveTicket`
  paired with the set's `Unique` identity and a strictly monotonic, never-reused
  `host_key: u64`. Removing a member frees its `logical_id` for immediate reuse while
  retiring its `host_key` permanently so a stale ticket or stale discovery hint never
  reads a replacement socket.
- **Priority with bounded round fairness and exact byte caps.** Up to eight
  `ServiceClass` tiers (0 highest) schedule in priority order up to each class's
  `round_budget_bytes` before yielding to ready lower-priority classes, refilling all
  budgets once every ready class has spent its round budget. `net.select_next`,
  `net.selective_discover_and_select`, `net.selective_take`, and `net.selective_step`
  perform zero heap allocations (`noalloc`), report `HintsOverflow(observed)` rather than
  ranking a truncated prefix, enforce
  `min(out_spare, member.credit, max_take_bytes, class_remaining)` before issuing
  `host.shared_take_selected`, and refuse stale decisions with `StaleDecision` after
  deferral, reclassification, rank or credit changes, or consumption. When `out` has more
  spare room than the cap, the take reads into a pre-allocated staging buffer whose free
  room is exactly the cap, so excess bytes and credit stay on the socket, and the bytes
  read are appended to `out` once. The set reserves one staging buffer per distinct class
  cap (`min(max_take_bytes, round_budget_bytes, 65,536)`) plus one per power of two below
  the largest class cap. If the round budget leaves a nonzero remainder after full
  class-cap takes and that remainder rounds up to the same power of two as the cap,
  the pool also reserves its exact size. Equal sizes share storage across classes.
  A take at the class cap or that remainder needs no padding. Other reduced caps use
  the next power of two or the largest buffer, whichever is smaller. Only the missing
  prefix is filled, always fewer than `cap` bytes.
- **Pre-issue refusals.** Non-credit/unbounded, served, and simulated transports as well as
  recorded runs and zero-room buffers are refused before issuing host discovery or reads.
  Native credit-controlled TLS members surface incomplete-record `TimedOut` as
  `SelectiveWouldBlock` without spending credit or rearming.
- **Explicit park rearm protocol.** `EmptyDiscovery` does not prove a set is drained and
  never rearms its note. `net.selective_prepare_park` requires deferred members to be
  paused (`credit == 0`), drains `host.shared_writable` to `TimedOut` (rearming the note
  without consuming socket bytes under the shared-receive note rule), and re-runs a
  complete `host.shared_hints` check before returning `ReadyToPark` (or `WorkAvailable` if
  a racing arrival landed in the unarmed window).
- **Separate-class-sets control.** `net.ClassSetControl` runs the same monotonic key,
  round-budget, and staging-buffer policy across one `SharedReceive` per class using
  ordinary FIFO takes. `net.class_set_take` tries every class with budget left in priority
  order, each with one host take, so every dry class rearms its note before the caller
  parks. A dry take leaves the next read's allowance unchanged. When every class with
  budget left is dry and some class has spent its round budget, all budgets refill.
  Only the classes that had spent theirs are tried again, in priority order.

## Full writes and exact reads

`send_all(mut w, first, second, until)` sends two byte spans in order using
one absolute deadline. An empty span requires no write of its own. On
failure, `SendError.written` counts the bytes already accepted across the
two spans. The cause is `Network(NetError)` or `ShortWrite` when the
transport returns zero with bytes remaining. Success on a TLS stream means the
ciphertext has reached the socket too. If the deadline passes while the last
record is still held, the result is `Network(TimedOut)` with every byte counted.

`read_exact_to(mut r, mut out, end, until)` fills out to the absolute length
end. A buffer already at or beyond end returns `Complete` without reading.
`EmptyEof` means this call read zero bytes before EOF. `ShortEof` means
some bytes arrived before EOF. Both EOF outcomes and network errors leave
out at its entry length. Every read uses the given deadline.
