# HTTPS identities

[Standard library](../API.md). [Operations](../https.hirsel).
[Specification](../../../docs/spec/http.md#http-1-the-server-its-task-group-and-its-limits).

An `Identity` is one certificate a TLS server presents: the DNS names it
answers, its DER chain leaf first, and its private key, whose policy must
hold `tls_serve`. `server(take identities)` gathers them, the first being the
default, and gives `None` for no identities, an empty chain, or a name that is
empty or ends with a dot.

`http.TlsListeners(take listeners, terminator(take server), None)` serves HTTP/1.1
over TLS without a per-head source policy. The third argument has type
`Option[Arc[http.SourcePolicy]]`. A `Terminator` holds the server and the share
and handshake functions each connection runs. Binding them with `terminator`
keeps TLS keys out of servers over plain sockets or Front sessions.

`handshake(take socket, server, until)` runs the TLS 1.3 server handshake
(TLS-9) offering `http/1.1`. It chooses the identity whose names hold the
client's server name, compared without regard to ASCII case, and otherwise the
first. A client that sent no name, or an IP literal, gets the first.
`share(server)` makes another holder of every key, for one connection.

`with_tickets(take server, random, clock)` gives the server session tickets: a client
that returns resumes its session without the certificate and signature of a full
handshake. The keys live in this process. A restarted process, or another one behind
the same name, answers an old ticket with a full handshake. A terminator draws a new
key every 11 hours and keeps an old one until it is 24 hours old. An accept loop of
your own calls `renew_tickets(mut server)` before each `share`. A virtual Random gives
no ticket key, and then no client gets a ticket.

`edge(take keks)` starts with no certificates and declines a client whose
name no certificate covers. `install` adds a proven row or replaces the row
for the same name. On either kind of server, `remove(server, name)` drops
every certificate listing that name, ignoring ASCII case. This also removes
the certificate's other names.

`version(server)` starts at zero for an edge and one for a server built from
identities. Across all shares, each successful install and each remove advances
the revision exactly once, even when updates overlap or a remove finds no
match. A refused install leaves the set and revision unchanged. An in-flight
handshake keeps the chain and key it selected.

`ticket_keys(server, rows)` unwraps each wrapped `TicketRow`
under the edge KEK matching its `kek_gen` for `tls_ticket`, preserving `rows`'s
order and omitting entries whose KEK is absent or fail to unwrap.
`accept_with_tickets(take hello, server, alpn, tickets, until)` runs the
TLS 1.3 server handshake (TLS-9) using `tickets` for stateless session
resumption with early data disabled, falling back to a full handshake with no
tickets issued when `tickets` is empty. `accept` passes the keys of
`with_tickets`. Both return the halves and the index in `alpn` of the chosen
protocol: `accept` alone, and `accept_with_tickets` as `protocol` in a
`tls.PeerEvidence`, whose `resumed` says whether the connection resumed a
session. For both, a scripted Net must stage the receipt that
[profiled handshakes](tls.md#profiled-handshakes) describe. `serving_identities(server)` snapshots the installed certificates
with each key confined to `tls_serve` for transports such as QUIC / HTTP/3
that select SNI identities dynamically.

A wildcard SAN such as `*.example.com` covers `api.example.com` but neither
`example.com` nor `one.api.example.com`. `wildcard_covers(pattern, name)`
requires a suffix of at least two labels and a single concrete leftmost label.
Exact names take precedence. An SNI name containing `*` is refused, even when
it equals a wildcard SAN; `install` accepts a concrete DNS name or a valid
wildcard row name (such as `*.example.com`) when covered by the leaf's SANs.

`install` accepts at most eight certificates fitting a 65,535-byte TLS 1.3
Certificate body, including framing. The leaf must be valid at `now_ns`.
The earlier of the leaf expiry and the row expiry controls admission.

`run_ca(random, common_name, not_before, not_after)` mints a P-256 key that
signs only and a self-signed CA certificate for it. Both validity endpoints
are rounded down to whole seconds for DER. `issue(mut ca, random,
common_name, names)` issues a leaf for `names`, a list of
`x509_build.San`: a fresh P-256 key whose policy is `tls_serve` alone, the
leaf signed by the CA with the CA's validity and the next serial, and the DNS
names among `names` as the identity's names. `push_roots(mut out, ca)` appends
the CA certificate as one public PEM block via [pem.write](pem.md). The client passes
those bytes as `Roots` and pins them in its `Tls` rule. `certificate(ca)`
gives the DER. The CA key never leaves the
run's provider, so a run's certificates are trusted only by clients handed
that run's roots.
