# HTTPS identities

[Standard library](../API.md). [Operations](../https.hirsel).
[Specification](../../../docs/spec/http.md#http-1-the-server-its-task-group-and-its-limits).

An `Identity` is one certificate a TLS server presents: the DNS names it
answers, its DER chain leaf first, and its private key, whose policy must
hold `tls_serve`. `server(take identities)` gathers them, the first being the
default, and gives `None` for no identities, an empty chain, or a name that is
empty or ends with a dot. `http.TlsListeners(listeners, terminator(take server))` is the ingress that serves HTTP/1.1 with a `Server`. A `Terminator` holds the server and the share and handshake each connection runs, bound by `terminator`, so a server over plain sockets or Front sessions never reaches a TLS key.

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

`edge(take keks)` is the host's edge set: it starts empty, `install` adds a
proven certificate row, `remove` drops a name, and `accept` declines a name no
certificate holds. `ticket_keys(server, rows)` unwraps each wrapped `TicketRow`
under the edge KEK matching its `kek_gen` for `tls_ticket`, preserving `rows`'s
order and omitting entries whose KEK is absent or fail to unwrap.
`accept_with_tickets(take hello, server, alpn, tickets, until)` runs the
TLS 1.3 server handshake (TLS-9) using `tickets` for stateless session
resumption with early data disabled, falling back to a full handshake with no
tickets issued when `tickets` is empty. `accept` passes the keys of
`with_tickets`. `version(server)` returns the certificate set's monotonic
revision (incremented on every `install` and `remove`), and `serving_identities(server)`
snapshots the installed certificates with each key confined to `tls_serve` for
transports such as QUIC / HTTP/3 that select SNI identities dynamically.
`wildcard_covers(pattern, name)` says whether a `*.` pattern covers a name by
exactly one leftmost label. Its suffix must contain at least two labels.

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

## Reviewed issuer

`check_site(server, sni, issuer_spki_sha256, clock)` selects and validates the
current chain for an exact DNS name. Supply the reviewed SHA-256 digest of the
direct issuer's DER SubjectPublicKeyInfo as 32 bytes. The issuer certificate
must follow the leaf. The result is a snapshot for a preflight check.

`accept_served(take hello, server, alpn, issuer_spki_sha256, clock, until)`
uses the ClientHello SNI and a single certificate set snapshot. It validates
the SAN and [ordered chain](x509_key.md), then completes a full TLS handshake
without session tickets. A missing issuer, expired certificate, pin mismatch
or invalid chain fails the call. There is no system trust lookup.

`served(stream)` borrows the completed handshake's `ServedEvidence`.
`into_parts(take stream)` returns the reader, writer, ALPN selection and that
evidence. The record carries `sni`, the verified `issuer_spki_sha256`,
`not_after` (earliest chain expiry in Unix milliseconds) and the set
`version`. The `chain_sha256` digest covers every DER certificate in leaf-first
order, each prefixed with its byte length as a big-endian u64. It distinguishes
different chains even when a replacement server reuses the same version,
issuer and expiry. Stream evidence stays fixed during rotation. Before releasing data, check
the current review policy and call `recheck_served(server, bound, clock)`
on the same server. Any set revision, including renewal under the same key,
invalidates the binding. Rotating the issuing key needs a new review.
