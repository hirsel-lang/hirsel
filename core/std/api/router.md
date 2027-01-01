# Router

[HTTP](http.md). [Specification](../../../docs/spec/http.md#http-11-router-and-raw-handlers).

`builder` starts a route table. `add(mut builder, method, pattern, take route)`
adds a route with an HTTP method and path pattern. `raw(handler)` supplies
a route with the server's body limit. Set a route's `body_max` to override it.
The limit applies to the total decoded bytes of a chunked body.
Set `upgrade_bytes` to declare how many bytes an upgraded protocol on
the route may reserve. Set `stream_bytes` to bound a stream group's
reservation on the route. `raw(handler)` creates an ordinary response route.
Set `steps` to bound the handler's source steps. Exhaustion closes that
connection and releases the request region and responder.

Use `direct(handler, steps)` for a whole reply that cannot wait. It runs in
the connection task. `direct_if_buffered(handler, steps, fallback)` does
this only when `http.inline_body(req)` contains the complete body and
`body_ms` is nonzero. A request without an inline body, including a split
body, chunked framing or `Expect: 100-continue`, uses the raw fallback.
Give both handlers the same semantics, since the wire can split at any byte.
The direct step limit applies only to the direct call. Set `route.steps`
separately for the fallback. The route's body limit applies to both.

`set_admission(mut builder, method, pattern, admission)` sets limits on an
existing registration and returns false if the method and pattern are absent.
`RouteAdmission.requests_max` counts handlers through reply and drain, including
connections promoted from the route until they close. `upgrades_max` counts
successfully promoted upgrades until they close. `None` uses the server-wide
limits. `Some(0)` refuses the corresponding work on this route.
`chunk_work` sets the initial control-octet allowance and the credit earned
per decoded payload byte for the selected request. A route starts with
`http.DEFAULT_CHUNK_WORK`.

`request_key(index, method, raw_path)` returns a registration index or
`None` for a published table. Use `dispatch(router, method, raw_path,
mut allowed)` to also obtain the decoded segments on a hit. It returns
`Some((index, path))`. Read segment `i` with `part(path, i)` for
`0 <= i < path_len(path)`. The path may borrow the request bytes. On a
miss it returns `None` and appends the matching methods to `allowed`.
An empty addition means 404. Both operations take a validated method
and the path without a query. They check the entire path, even after
a miss. Malformed input gives `BadTarget` and refused storage gives
`TargetCapacity`. Handle CONNECT authorities and OPTIONS * separately.

For an already decoded list, `route_key(index, method, path)` returns the
registration index and `select(router, method, path)` returns the entry.
`request_segments(mut out, raw_path)` splits a raw request path at slashes,
percent-decodes each segment and appends the segments to `out`. An error
leaves `out` at its entry length. `allow(router, mut out, path, all)` appends
the Allow value for `path`, or for every route when `all` is set.
Patterns match decoded path segments. A literal can contain percent escapes.
`{name}` captures a single nonempty segment. Final `{name...}` captures
the remaining segments after the preceding slash. Use `http.capture` and
`http.capture_tail` to read those values during the handler.

`build(take builder)` refuses overlapping patterns for the same method
unless one matches a strict subset of the other's paths. The final table
is immutable. It indexes literal paths by method and decoded segments.
A literal hit takes precedence over parameter routes for that method. The
most specific matching parameter route wins regardless of order.

HEAD selects an explicit HEAD route if one matches, then falls back to GET.
Both HEAD responses omit the body. Register `CONNECT` with an authority such
as `example.com:443` or `[::1]:8443`, or use `*` as a fallback. An exact
authority wins regardless of registration order. Host letters ignore ASCII
case. Supply the authority as one segment to `select` and `route_key`.
An invalid authority or missing port returns `InvalidPattern`. A valid
CONNECT with no match gets 501.

An unrouted path gives 404. A path with routes
for other methods gives 405 with Allow. OPTIONS * gives 204 with the server's
Allow. Allow includes HEAD wherever GET is available.
