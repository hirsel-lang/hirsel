# HTTP writer

Writes an HTTP head and body under one absolute deadline. Measured and
unmeasured responses reuse the connection's output buffer; `guarded_measured`
with `chunked` frames each non-empty flush as one chunk and ends a complete body
with the last chunk. In the server's trailered response mode, the handler
returns a fully validated terminal block to the writer. Only a successful
producer can write the zero chunk, fields, and final CRLF, under the same
absolute deadline and applicable stop and authorization guards. See
[HTTP/1.1 terminal fields](../../../docs/spec/http1-trailers.md).

The guarded writers take the reply's release gate as `release`. They check it after every
wait and directly before each send until one byte has left, and a blocked first send returns
every 100 ms to check again. A superseded reply returns with `started` false and no byte sent.
A `forwarded` gate is checked until the first send only, and that send sets `started`.

`append_field` validates the field name and value (refusing CR/LF, control bytes,
invalid token names, and leading/trailing whitespace with `HeaderInvalid`) and
appends the formatted header line atomically within `out`'s spare capacity.

`refusal_head(status)` returns the HTTP/1.1 status line for 400, 401, 403, 404,
405, 408, 413, 414, 417, 421, 426, 429, 431, 501 and 503. For 426 it also
includes `Upgrade: websocket` and `Sec-WebSocket-Version: 13`. Every other
value returns the 500 Internal Server Error status line.
`reply_error_until` takes `retry_after_s` after the status. For 429 and 503
it emits `Retry-After` with the supplied seconds or omits it for `None`. `date_cache()` creates a per-connection cache. `append_date` writes the Date
field for the clock's wall time and reuses its bytes until that second ends on
the monotonic clock, so a step of the wall clock shows within a second. `at` is
a recent `host.mono_ns` of the same clock.
