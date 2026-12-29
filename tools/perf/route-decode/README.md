# Prepared route selection with path decoding

This standalone workspace measures the path from a request's raw path bytes
to the route ordinal used by the Front. It uses the public
`std.router.request_segments` and `std.router.route_key` calls with a fresh
segment list per request. Request head parsing, queries, handler invocation
and response construction are outside this workload.

Run from this directory on a benchmark host with the shared toolchain.

```sh
export HIRSEL="$HOME/.cache/hirsel/compiler-kit/hirsel" HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
"$HIRSEL" test . --all --release --locked --exact local/route_decode@1/main/decoded_routes_preserve_bindings
"$HIRSEL" build . --release --locked -o "$RUN/route-decode"
taskset -c "$CPU" "$RUN/route-decode" > "$RUN/raw.csv"
```

Set `RUN` to an existing absolute output directory and `CPU` to an allowed core.
The first 258 registrations preserve the core-std route benchmark's keys.
Two more cover explicit HEAD and a nine-segment path with two parameters.
Build and publish once. Before timing, check each spelling against literal
expected segments, the published key and the router's selected entry.
The expected tuple contains the ordinal, application handler tag, `id` and
`rev`. A miss has no entry. The law also covers all 256 literals and 32
nonliteral IDs across GET, HEAD, POST and DELETE in both spellings.

Following [HTTP-4(9) and HTTP-11](../../../docs/spec/http.md), split before
decoding. A slash inside a capture still needs `%2F` in the raw form.
A final empty segment is valid and misses the scalar capture. A literal
plus stays a plus. The UTF-8 rows compare byte strings at the decoder
boundary. Separately, invalid escapes, invalid UTF-8, interior empty
segments and literal or escaped dot segments must return `BadTarget` and
leave earlier output untouched. They never enter the timed miss group.

## Reading the CSV

Each row pairs three batch durations for identical requests, in nanoseconds.
`lookup_ns` uses known segments, `decode_ns` only materializes and drops
segments, and `full_ns` decodes then looks up the key. After a 64-pass warmup
each round runs 2,048 passes per arm. The first arm rotates over nine rounds
and the first spelling alternates. The program checks each batch total after
the clock stops and writes the CSV once all groups finish.

Work columns are batch totals for one arm. `input_bytes` includes separators,
`escapes` counts percent triplets, `segments` includes trailing empties and
`decoded_bytes` excludes separators. `key_sum` adds one per hit plus its
ordinal, with zero for misses. Divide each time by `requests` and take the
median across rounds per case and spelling. Use paired
`(full_ns - lookup_ns) / requests` for the incremental cost and compare with
the independent decoder measurement. The three timings need not add exactly.
