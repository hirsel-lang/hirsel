# HTTP connection fields

[HTTP server](http.md). [HTTP head parser](http1.md).

`reserved_field` recognizes only `Content-Length`, `Transfer-Encoding`,
`Connection` and `Trailer`, ignoring ASCII case. Applications may set
`Hirsel-*` and `Idempotent-Outcome`.

`is_hop_by_hop` reports whether a field name is an HTTP hop-by-hop header
(ASCII case-insensitive). `valid_authority` checks a Host field for an HTTP authority with an optional
numeric port. `relay_fields(mut out, input, head)` appends end-to-end fields from the source bytes
and their complete parsed request head in receipt order. It uses the same
field policy as `http.relay_fields`.
