# HTTP router matching

Run `bash hirsel-perf/run --rows http-router-match` in a portable bundle.
The driver uses the bundle's `std.router`. Setup checks the crate digest and
the Git revision of [matchit 0.9.2](https://github.com/ibraheemdev/matchit/tree/4b5a2c356022f544187d6e67325d8e98dd7f11ca)
(MIT and BSD-3-Clause). The library and driver use rustc, edition 2021,
`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
Hirsel uses `--release --target-cpu x86-64-v3`. Both use their regular release
bounds checks. Neither driver dispatches to CPU-specific implementations.

## Inputs and comparison

`corpus.rs` generates original REST examples under the repository license.
SplitMix64 starts at `0x524f5554`. Six methods, 16 resource names and 24
operations per resource give 384 registrations. The mix shuffles 196,608 hits,
52,429 misses and 13,107 method mismatches, selecting operation ranks with
weights `floor(10000 / rank)`. Hits include HEAD fallback. Each specialist
stream has 32,768 requests. Static paths recur in shuffled order. Dynamic
identifiers, missing names and bad targets vary independently. The small
stream uses the first eight registrations. The tab-separated streams, table
and one successful probe per route are pinned by `corpus.sha256`.

Both engines read the same method and raw path bytes before enabling counters.
In the dispatch rows they validate the method and path, find a registration,
extract decoded scalar and tail values in pattern order, and produce Allow
on a method mismatch. Hirsel uses `dispatch`, reads the captured segments with
`part` and resolves their positions once per registration. The match row
uses `route_key` on lists prepared with `request_segments`. The peer partitions registrations by method and uses
the original registration index as the value. The peer borrows plain input
and reuses a byte buffer for decoding. A NUL represents an escaped slash
inside matchit only. This alphabet excludes literal and encoded NUL.
The peer uses the winning index to order methods for Allow. The table puts
overlapping GET registrations on the same side of each other method that
can match the path, so this gives the same order as the first matching index.

| Tier | Work |
| --- | --- |
| dispatch | `mix`, `static`, `one`, `many`, `tail`, `miss`, `method` (405), `head` (fallback), `escaped`, `refused`, `small` |
| match | Only the index or miss. Hirsel gets pre-split segments and matchit gets a raw path. This favors Hirsel. |
| raw | Whole Hirsel dispatch versus a lower bound with peer validation and decoding omitted on the unescaped mix. |
| build | Checked `add` and `build`, including handler metadata, versus `Router::insert`. |
| publish | `published_index` accepts a previously checked table. The peer has no separate unchecked insertion operation. |

All tables survive until after timing. Each is probed for every route index.
Pattern syntax translation happens before insertion. Input loading, checks,
the ordered base-31 fold and destruction are outside the counter window.
Each reply appends a little-endian u16 index or status (400, 404 or 405) to
a reserved buffer. Each captured segment and Allow string has a u16 byte
length. A tail ends with 65535. Match and construction emit only indices or
404. Setup compares the complete ordered bytes for every row. Each timed
sample checks the digest, output length and unit count.

## Contract boundaries

| Example | Hirsel | matchit |
| --- | --- | --- |
| `/a/{x}` and `/{y}/b` | Overlap without strict inclusion conflicts in either order. | Accepts both and prefers a static segment. |
| `/a/{id}` and a catch-all under `/a` | The single capture is more specific. | Cannot put both wildcard types at that position. |
| `/a/{rest...}` on `/a/`, or `/{rest...}` on `/` | One empty tail segment, or zero at root. | `{*rest}` requires at least one byte and returns one joined string. |
| `/img-{x}.jpg`, `/{a}/{a}`, `/{1}`, `foo` | Requires a leading slash, whole segments and distinct identifier names. | Allows partial segments, reused or non-identifier names and relative paths. |
| Literal braces and encoded literals | `/%7Bfoo%7D` names a literal. | `/{{foo}}` names the same literal. Percent signs are ordinary bytes. |
| `/%61/b%2Fc` | Split before UTF-8 decoding. The second segment is `b/c`. | Raw text until the driver normalizes it. |
| `/a//b`, `/..`, `/%2e`, `/%zz`, `/%ff` | HTTP-4 refuses them, including after a route miss. | Lookup has no such validation. |
| `HEAD /api/v1/users`, `OPTIONS /api/v1/users`, `G ET` | Prefer explicit HEAD, fall back to GET, supply Allow for 405 and reject malformed methods at HTTP ingress. | No method model. The driver implements these rules. |
| `CONNECT host:443`, `OPTIONS *`, an empty absolute-form path | Authority dispatch, server-wide Allow and root respectively. | No HTTP target forms. Outside this origin-path corpus. |

The timed table is legal in both routers. The path-set law in
`core/std/tests/router_dispatch.hirsel` decides the Hirsel conflict rule
independently of matchit. Empty tails are covered by the workload law.
