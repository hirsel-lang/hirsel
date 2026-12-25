# HTTP writer

Writes an HTTP head and body under one absolute deadline. Measured and
unmeasured responses reuse the connection's output buffer; `guarded_measured`
with `chunked` frames each non-empty flush as one chunk and ends a complete body
with the last chunk. In the server's trailered response mode, the handler
returns a fully validated terminal block to the writer. Only a successful
producer can write the zero chunk, fields, and final CRLF, under the same
absolute deadline and applicable stop and authorization guards. See
[HTTP/1.1 terminal fields](../../../docs/spec/http1-trailers.md).

`refusal_head` returns the HTTP/1.1 status line and standard refusal headers
(`Retry-After`, `Upgrade`) for a refusal status code. `date_cache()` creates a per-connection cache. `append_date` writes the Date
field for the clock's wall time and reuses its bytes until that second ends on
the monotonic clock, so a step of the wall clock shows within a second. `at` is
a recent `host.mono_ns` of the same clock.
