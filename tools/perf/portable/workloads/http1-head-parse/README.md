# HTTP/1 head parsing

Run `bash hirsel-perf/run --rows http1-head-parse` from an unpacked bundle.
The engines are the bundle's `std.http1` and the default request and response
parsers of [httparse 1.10.1](https://github.com/seanmonstar/httparse/tree/9f29e79f9832dbd0ae5220acb17c1866745bdecd).
Setup verifies both the crate digest and its upstream commit. It uses rustc
edition 2018, opt-level 3, fat LTO, one codegen unit and the std and SIMD
configuration selected by upstream build.rs for x86-64-v3. This selects AVX2
for targets and values and SWAR for names. Both engines target x86-64-v3.

## Wire inputs

The synthetic fixtures in corpus.rs use SplitMix64 with seed 0x48545031.
Setup checks SHA-256 for each head and for the packed files. A packed record
has a request (0) or response (1) byte, a little-endian u32 length and that
many wire bytes. A pipeline record contains eight consecutive requests.

| Rows | Heads per pass | Input |
| --- | ---: | --- |
| request4, response4 | 768 each | Four short fields in varying order |
| request-browser, response-browser | 768 each | 16 to 48 fields with long cookie, agent, policy and cache values |
| pipeline | 512 | 64 streams, advancing by the returned length |
| malformed | 512 | 64 each for a bad name, fold, bare CR, bad version, 65th field, DEL, space before colon and empty name |
| feed16, feed64, feed256 | 768 each | Every fourth head of each of the first four rows, growing by the indicated byte count |

Only parsing, iteration and a running guard over consumed lengths and field
counts or failure classes are inside the counter window. A single thread
reuses space for 64 fields. The timed commands check the progress at each
feed and return the guard for comparison. Input, setup, full projections and
output are outside that window. Bytes count offered wire bytes once per pass,
including rejected suffixes. A failed parse has no consumed length.

The incremental tier measures different APIs. Hirsel retains its cursor,
while httparse starts again at each prefix. Each nonfinal prefix must be
partial. The full-buffer tier never pays for a second feed. Hirsel also judges
request connection fields while accepting headers. httparse only parses
syntax. A complete head can still fail a caller's framing or Host policy.

## Projection and limits

A zero round count in either driver selects an untimed check. For each
complete head the drivers independently emit little-endian u32 words for the
consumed length, minor version, status (zero for requests), method and target
or reason, field count and each name and value in order. Strings are half-open
offset pairs relative to that head on the same verified bytes. Hirsel walks
the fields with `next_field`. Rejections emit zero and a tag for syntax (1)
or field overflow (2). Setup compares the entire files with `cmp`.

The following boundaries explain the selection. Escapes denote wire bytes.

| Example | Recipient behaviour |
| --- | --- |
| `GET / HTTP/1.1\n\n`, leading `\r\n` | Both tolerate LF and skip empty lines. RFC 9112 §2.2 permits LF and advises ignoring a leading empty request line. |
| `K : v`, `K: v\r\n more`, `K: a\rb` | Both reject with default settings. RFC 9112 §§2.2, 5.1 and 5.2 address bare CR, whitespace and folding. |
| `K: \xff`, `GET /\xff HTTP/1.1` | Both preserve opaque field values and reject invalid UTF-8 targets. Target syntax checks here do not establish URI validity. |
| `HTTP/1.1 200 \r\n`, `HTTP/1.1 200\r\n` | Both expose an empty reason. The second spelling omits the space required of senders by RFC 9112 §4. |
| `HTTP/1.1 200 a\xff\r\n` | Section 4 permits obs-text. Hirsel preserves its span, httparse exposes an empty string. Excluded from exact projections. |
| `GET / HTTP/1.1\r\nB@d` | Hirsel waits for LF, httparse reports the fault. Negative rows include the terminated faulty line. |
| A 32,769-byte head with one long value | Hirsel enforces a 32 KiB head limit. The peer has only the supplied field limit. Excluded from the paired corpus. |
