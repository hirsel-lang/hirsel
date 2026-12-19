# curl HTTP interoperability suite

`interop.py` runs curl's own HTTP test cases against `std.http_client`. curl is pinned at
`2f5c65743b4af7f8cc0bd0305740237bd054774c`. The inventory is every `tests/data/testN` whose
keywords include `HTTP`, and each ID gets exactly one status:

| Status | Meaning |
|---|---|
| passed | the case ran and every comparison matched |
| failed | the case ran and at least one comparison differed |
| inapplicable | the case tests curl itself rather than an HTTP exchange: CLI presentation, curl's tool input or libcurl's C API |
| unsupported | the case needs a client feature `std.http_client` lacks, which the reason names |
| blocked | the case needs infrastructure the harness lacks, which the reason names |

Passed plus failed are the supported cases. The summary reports `passed/supported` as the
supported coverage, and the status counts, which add up to the total inventory.

The suite is a conformance report. It is not a benchmark, it is separate from
`hirsel-perf` (`tools/perf`), and it does not count toward any speed score.

## Running

Build the repro toolchain, then run the suite from the repository root:

```sh
.buck2/bin/buck2 build //:hirsel-repro --show-full-output
TMPDIR=/dev/shm/curl-interop python3 tools/curl-http-interop/interop.py \
  --hirsel <the printed install directory>/hirsel
```

The first run fetches curl's `tests/data` into `$HIRSEL_CACHE_DIR/curl-tests-2f5c657` with a
sparse clone. Pass `--curl-tests DIR` to use a checkout of the pinned commit elsewhere.
`--only N ...` runs some IDs. A run writes `cases.json` (one entry per ID, with its reason or
failures) and `summary.json` (counts, reason totals and negative controls) under `--out`,
which defaults to `target/curl-http-interop`. A failed case keeps its work directory there,
with `server.input` holding the requests the fixture received.

The run exits 1 if the statuses do not account for every ID exactly once, or if a negative
control is not detected. Failed cases do not fail the run, because they are the result being
reported.

## How a case runs

`driver/` is a Hirsel program that reads one case per line and runs it with
`std.http_client.fetch` over a pool with the `PublicWeb1` trust (or, for single-hop
local cases whose reply head declares `Trailer:` fields, with `std.http_client.dial`,
`finish_request`, `watch_trailers` before the first `read`, and `take_trailers` after
EOF, keeping captured trailers separate from body bytes per `core/std/api/http_client.md`).
Each case gets a new driver process, the way each curl test runs a new curl. The fixture is a
Python reimplementation of curl's `tests/server/sws.c` on an ephemeral 127.0.0.1 port. It
selects reply parts from the request target, honours `servercmd`, writes in 20-byte pieces
and closes as sws does.

`curl_cases.py` preprocesses each test as `runtests.pl` does and maps the curl command line
onto a fetch: URL, method, headers in curl's order with curl's defaults, body (`-d`,
`--data-*`, `--json`, `-T`, `-G`), redirects (`-L`, `--max-redirs`), decoding
(`--compressed`), `--max-filesize`, `-m`, `-f`, `-i`, `-o` and `-D`. Options that only change
curl's presentation are no-ops. Any other option decides the status, using the tables in
`curl_cases.py`.

Classification takes the first match in this order:

1. libcurl test programs, script commands and CLI presentation options or features are
   inapplicable.
2. Servers, options, features, environment, URL schemes and userinfo that need a missing
   client feature are unsupported.
3. Servers, options, features and debug-build hooks that need missing infrastructure are
   blocked. So are several transfers in one command, unexpanded `%include` parts, precheck
   programs, unknown `servercmd` lines, curl exit codes without a mapping, and non-IP
   hostnames expecting exit 0 (raw executables cannot carry a `Net=Resolve` grant under
   NET-11).

## What is compared

The comparisons are those of `runtests.pl`, using the same `<strip>`, `<strippart>` and
`<stripfile>` rules from the test:

- **protocol**: every request the fixture received. The request line and the body are
  compared byte for byte. Header fields are compared as a block ordered by field name,
  keeping the order of fields with the same name, because RFC 9110 gives the order of
  differently named fields no meaning. `Accept-Encoding` members without weights are
  compared as a set, because their order carries no preference (RFC 9110 section 12.5.3).
- **data**, **stdout** and **files**: what curl writes. A head is compared field by field:
  version, status, reason and every name and value, with surrounding whitespace trimmed.
  The body is compared byte for byte. Expected 1xx heads, apart from 101, and the heads of
  redirects that `-L` follows, are dropped first, because the client consumes them.
- **exit code**: a `std.http_client` error must be one that reports curl's exit condition:

  | curl exit | `std.http_client` error kinds |
  |---|---|
  | 1 | Scheme, MalformedHead (a status line curl cannot parse as HTTP/1.x) |
  | 3 | Url |
  | 6 | Resolve, NoAddress |
  | 7 | Connect |
  | 8 | MalformedHead, BodyFraming |
  | 18 | PrematureEof, BodyFraming, MalformedHead |
  | 22 | `-f` and a status of 400 or more |
  | 28 | Deadline |
  | 47 | TooManyRedirects |
  | 52 | PrematureEof, Receive, MalformedHead |
  | 55 | Write |
  | 56 | Receive, PrematureEof, BodyFraming, TooLarge (a head over curl's limit) |
  | 61 | Coding, BodyFraming (an unknown transfer coding) |
  | 63 | TooLarge |

When both clients fail the same way, the output `std.http_client` delivered must be a prefix
of curl's, because how much curl prints before failing depends on how it streams its output.
curl's stderr and trace files are presentation and are not compared.

## Negative controls

After a full run, every passed case whose compared reply is a single response with a head,
Content-Length framing and a body is run three more times. Each time the fixture alters the
response: one body byte, the status code, or the value of a field that does not frame the
message. Passed single-response chunked cases with captured trailers are also run four more
times: one chunk payload byte, the status code, a non-framing header value, or a captured
trailer value. Every altered run must fail. If one passes, the run exits 1.
