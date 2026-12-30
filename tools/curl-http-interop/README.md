# curl HTTP interoperability suite

The Hirsel test driver runs curl's HTTP cases against `std.http_client`. curl is pinned at
`2f5c65743b4af7f8cc0bd0305740237bd054774c`. The inventory is every `tests/data/testN` whose
keywords include `HTTP`, and each ID gets exactly one status:

| Status | Meaning |
|---|---|
| passed | the case ran and every comparison matched |
| failed | the case ran and at least one comparison differed, or a recorded difference changed |
| differs | the case ran and differed from curl exactly as its row records, on purpose |
| inapplicable | the case tests curl itself rather than an HTTP exchange: CLI presentation, curl's tool input or libcurl's C API |
| unsupported | the case needs a client feature `std.http_client` lacks, which the reason names |
| blocked | the case needs infrastructure the harness lacks, which the reason names |

Passed, failed and differs are the supported cases. The summary reports `passed/supported` as the
supported coverage, and the status counts, which add up to the total inventory.

Nightly runs the full snapshot on Linux x86-64. The driver requires 1,074 cases,
including 149 supported, 55 blocked, 465 unsupported and 405 inapplicable. Update
these counts in the [driver](../../runtime/tests/driver/curl.hirsel) when changing
the snapshot. The `curl-http-interop` artifact retains both reports and failed
request captures for 30 days, including when a negative control fails.

The suite is a conformance report. It is not a benchmark, it is separate from
`hirsel-perf` (`tools/perf`), and it does not count toward any speed score.

## Running

Build the [runtime test driver](../../runtime/README.md#runtime-test-driver) on Linux
x86-64. From the repository root, use the same shell and run

```sh
"$runner/host" "$runner/driver" curl-http "$HIRSEL" target/curl-http-interop
```

Append one or more numeric test IDs for a focused run. The output directory receives
`cases.json` with per-case results and `summary.json` with counts, reason totals and
negative controls. Each failed comparison saves the fixture's received bytes in
`work/<id>/server.input`. Unknown IDs, malformed fixtures, a peer that fails to run,
incomplete accounting, missed controls and failed cases fail the command.

`std.http_client` is stricter than curl in places. For such a case, the row's `differs`
holds the exact comparison result and `reason` says what the client does instead. If the
result changes, or starts to match curl, the case fails until the row is updated.

## How a case runs

[The fixture data](cases.jsonl) is an offline snapshot of the pinned curl tests,
under [curl's license](COPYING). It records a reason for each excluded test. Each
runnable row contains curl's request options and inputs, raw reply parts, delivery
timing, expected protocol, output and file checks, and accepted exit codes. The
expected bytes come from curl's test definitions. The fixture contains no measured
client results. Updating curl requires updating the inventory and the case data together.

The `request` fields are deadline in milliseconds, redirect count or `return`, decode
flag, body limit, stop-on-failure flag, comma-separated trailer names or `-`, method,
URL, body and alternating header names and values. Byte fields use hex. In wire
and expected values a leading `z` indicates a Zstandard frame encoded as hex.
`%PORT` and `%CLOSED` expand to the hex digits of the two decimal loopback ports.

Each case starts a fresh [Hirsel process](driver) with a loopback listener. The client
gets only the two connection ports. A peer task selects the reply part from the request
target, honours bounce, close and delay instructions, and writes pieces of at most
20 bytes. The client uses `std.http_client.fetch` with a `PublicWeb1` pool. Single-hop
cases with declared trailers use `watch_trailers` before reading and `take_trailers`
after EOF to keep trailers separate from the body.

Exclusions in the snapshot take the first match in this order:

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

The fixture incorporates curl’s expected-output transformations. The peer applies the
corresponding request header rules to the bytes it receives.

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

Full and focused runs repeat eligible passed cases after altering the reply. The
driver selects single-request, single-response 200 cases with a body and a
non-framing header. For unencoded Content-Length replies marked for controls,
it changes one body byte, the status code and a non-framing header value in
three separate runs. For chunked replies with captured trailers it changes
one chunk payload byte, the status code, a non-framing header value and a
trailer value in four separate runs. Every altered comparison must fail.
The driver exits 1 if any change goes undetected or a full run has no controls.
