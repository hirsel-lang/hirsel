# HTTP/1 heads

[API overview](../API.md). [Operations and contracts](../http1.hirsel).

`head` creates fixed storage for 64 header fields. `cursor` creates the fixed
request scan state. `resume(b, mut h, mut cur)` receives the growing buffer,
with its earlier bytes unchanged, beside a head and cursor initialized once
per request. It parses a line only once that line's LF is in view, by walking
back from the end of the buffer to the last LF, so each line is parsed once and
each head byte is read at most twice. A malformed line is `Bad` when its
LF arrives, or `TooLarge` at `HEAD_MAX`. Complete, Bad and TooLarge
are sticky until the caller initializes a new head and cursor.
`line_too_large(cur)` holds when TooLarge stopped inside a request line that
starts the input, with no initial empty lines: that maps to 414; every other
head/field overflow maps to 431.

`request` and `response`
reset that storage and parse one bounded head. `Complete` sets `end` to the
first byte after the head; bytes beyond it remain available to the next
protocol. `Partial` preserves the offsets of complete lines. `Bad` is malformed
input; `TooLarge` means more than `HEAD_MAX` (32768) head bytes or 64 fields.
The server and request reader use configurable byte and field limits.
Start a cursor with `fields()` and call `next_field(input, head, mut cursor)`
until it returns `None`. This visits the 64 inline spans and locates subsequent
fields in the original validated bytes without allocating. Neither standalone parser
allocates, decodes a body, interprets a URL, or gives a request authority.

Strict httparse defaults are preserved: LF-only and CRLF lines, initial empty
lines, token header names, opaque field values, trimmed surrounding optional
whitespace, no folding, no leading header whitespace. Request targets must be
UTF-8. Offsets preserve field spelling, order and duplicates. Body framing and
URL checks in the old Go HTTP adapter are outside this head parser; the
upgrade rejects body framing before interpreting its tail as frames. The HTTP client selects response framing
after the status head parses. [HTTP client](http_client.md)

`std.http.framing` interprets request framing after the head parser completes.
It rejects a non-final `chunked` transfer coding with 400 and close
([RFC 9112 §6.3](https://www.rfc-editor.org/rfc/rfc9112#section-6.3)).
A syntactically valid unknown coding gives 501 and close when no earlier
framing error applies ([§6.1](https://www.rfc-editor.org/rfc/rfc9112#section-6.1)).
Repeated Transfer-Encoding fields retain their order for this check.

The request laws port httparse a0fa552e's 29 request vectors and the empty-input
control from revision 64d4d617. The Go ebe2feefc400 heads retain their raw
inputs and parsed fields; expectations for the old adapter's URL and body
policies are intentionally excluded. Response coverage includes the upstream
101 with a tab in its reason. References are in each test.

`token(c)` reports whether a byte is permitted in an HTTP field name.

`decode_body` delegates to `http.decode`. The decoder owns its framing state.
Read `decoder.used` for the consumed prefix of each fragment.
The same segmented scanner validates the terminal section whether it is discarded
or captured. See [HTTP/1.1 terminal fields](../../../docs/spec/http1-trailers.md)
for combined bounds, forbidden names, and the framed EOF boundary.

`accepts_event_stream` checks one Accept field for explicit `text/event-stream`,
ignoring ASCII case and optional whitespace around the range and weight. A
range qualifies only with no parameters other than an optional valid, positive
`q` weight. Quoted parameter values do not split the list at internal commas.
Wildcards never qualify. With repeated Accept fields, any qualifying field is
sufficient. The scan allocates nothing.

`encoding_weights` starts with all content codings absent. Call
`accept_encoding` with each Accept-Encoding field to collect the highest
valid weight for identity, gzip, zstd, Brotli (`br`) and the wildcard.
Codings ignore ASCII case, `x-gzip` counts as gzip, and a member with an
invalid weight is ignored. Weights are in thousandths; an unweighted coding
has weight 1000. `trim_ows` returns the view after removing leading and
trailing spaces and horizontal tabs.

`negotiate(q, available)` selects the coding to send from the `Codings` a
responder can produce (`codings(identity, gzip, zstd, brotli)`), following
[RFC 9110 §12.5.3](https://www.rfc-editor.org/rfc/rfc9110#section-12.5.3):

- An explicit weight overrides `*`, and `*` covers every coding the field
  does not name, identity included.
- Identity named by neither is the fallback: acceptable, but ranked below
  every positive weight. `identity;q=0`, or `*;q=0` without a positive
  `identity`, refuses it.
- The greatest positive weight wins. Ties prefer `br`, then `zstd`, `gzip`
  and identity.
- No Accept-Encoding field, or an empty one, selects identity.
- `None` means nothing available is acceptable. A static origin answers
  406; a front passes identity through.

`coding_name` gives the Content-Encoding token.

`dynamic_coding` decides whether a front may encode a dynamic response, and
denies by default. The front collects `dynamic_request_field` over the
request and `dynamic_response_field` over the origin's response head before
it rewrites or adds any field. It passes its own media and size policy as
`eligible`. The response is encodable only when all of these hold:

- The trusted origin declared the body `SecretFree` through its own channel.
  No request or response field declares it, and `Cache-Control: public`
  alone never does.
- The response carries none of these hard vetoes: `Cache-Control`
  `no-transform`, `private` or `no-store`; `Set-Cookie`; or a Vary naming
  `Cookie` or `Authorization`, or `*`.
- The status is not 1xx, 204, 205 or 206, and the response carries no
  Content-Encoding, Content-Range, Trailer or `Accept-Ranges: bytes`.

Otherwise the result is `Pass`, and the front forwards the response
unchanged, `no-transform` included. Cookie, Authorization, `Sec-Fetch-*`
and every other request field are ignored, so request metadata, whether
missing, repeated or forged, neither grants nor vetoes encoding. For an
encodable response, a request `Cache-Control: no-transform` or a negotiation
that selects identity or nothing gives `VaryOnly`: the identity body with
Vary. Otherwise the result is `Encode(c)`, or `Revalidate` for a 304.

A HEAD reply decides as GET and sends the same head with no body. A 304 has
no body, so a front passes `eligible` from the fields it has and treats an
absent Content-Type as eligible. `dynamic_vary` reports whether the front
adds Accept-Encoding to Vary: on every result but `Pass`, unless the origin's
Vary already names it. `dynamic_field` rewrites each origin field. Under
`Encode` and `Revalidate`, a strong ETag is weakened once (`Weaken`: write
`W/` before it), a weak one is kept, and Content-Length is dropped, so a HEAD
or 304 never carries an invented or identity length. `Encode` also drops
Transfer-Encoding, because the front reframes the body. Cache-Control, Vary
and every other field are kept.
