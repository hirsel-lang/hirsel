# TOML document parsing

Both rows read the same 256 configuration documents (25,227,418 input bytes).
Each engine preloads the files before enabling the perf FIFO. The inner loop
parses one immutable buffer, observes the resulting tree and drops it before
starting the next document. Both rows disable the counters before reporting.

* `parse` sums root table sizes to keep each result live.
* `lookup` walks every `[[service]]` in array order. It looks up `route`,
  then `zone` and every element of `ports`, folding the integers with
  `h = h * 31 + value` modulo 2⁶⁴. The row sums the document hashes modulo
  2⁶⁴. The portable runner checks both rows against frozen outputs.

Generation, reading, canonicalization, hashing for the oracle and process
startup are outside the measured loops. Neither row serializes the tree.

## Sources and replay

[The vendored parser](hirsel/toml.hirsel) is the unmodified
[`hirsel-lang/formats` source](https://github.com/hirsel-lang/formats/blob/7e36778831c0d8f98b06316e9290d3794ef0524b/packages/toml/toml.hirsel)
at `7e36778831c0d8f98b06316e9290d3794ef0524b`, SHA-256
`3a527896d83135490a9d6fc63b6c1dd6630c735fa7b0c0786cead57a01f397a9`.
The package was unchanged at `47719762a67f`. The driver uses
`toml.parse(input, toml.limits())`, `toml.child` and `toml.value`.
See [the parser license](hirsel/LICENSE-toml).

[The peer](peer.cpp) calls `toml::parse(std::string_view)` from
[toml++ v3.5.2](https://github.com/marzer/tomlplusplus/tree/2a9b0e63044640a395b332620f55a31b0468c055)
at `2a9b0e63044640a395b332620f55a31b0468c055` with `TOML_LANG_MINOR=0`
for TOML 1.0. It builds with `c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17`.
The generator and peer use OpenSSL libcrypto for SHA-256.

Run these commands from this directory. The first command populates
`$HOME/.cache/hirsel-bench-peers/toml-document-parse` with the archive
verified by [tomlplusplus.sha256](tomlplusplus.sha256), headers and binary.
Once cached, the check works offline. The Hirsel build needs only the kit.

```sh
make peer
HIRSEL="$HOME/.cache/hirsel/compiler-kit/hirsel" make check
```

From the portable bundle, use `bash hirsel-perf/run --measure --rows toml-document-parse`.

## Oracle

[vectors.hex](vectors.hex) preserves each original path and the exact bytes
in hex for every `.toml` file in the
[official TOML 1.0 list](https://github.com/toml-lang/toml-test/blob/96fd088448ec0f4d9f061c730ed7854399c46faf/tests/files-toml-1.0.0),
including malformed UTF-8, BOMs and original line endings. See
[LICENSE-vectors](LICENSE-vectors). [corpus.cpp](corpus.cpp) adds five
syntax errors and generates configurations with SplitMix64 seed
`0x544f4d4c`. Dotted keys and nested inline tables cycle through depths
1–24. Service records vary by name, rollout group, ports, flags, retries,
weight and signed integer. They include multiline strings, literal UTF-8,
Unicode escapes, base-prefixed integers with separators, local and offset
dates and times, and comments.

[corpus.sha256](corpus.sha256) pins all 978 documents and the three packs.
A pack begins with a little-endian u64 count, followed by a little-endian
u64 length and the original bytes per document. The zero-based ordinals
in [answers.txt](answers.txt) refer to the order within each pack.
`make check` compares each engine independently with the frozen toml++
answers for 208 official valid inputs, 514 rejections (509 official and
five extra), and 256 generated configurations. A resource limit failure
does not satisfy the syntax rejection check.

Each digest covers a preorder encoding. All numbers occupy eight
little-endian bytes. Strings and keys are a byte length followed by UTF-8.
Tables (`T`) carry a member count and key/value pairs sorted by key bytes.
Arrays (`A`) carry a count and values in input order. Scalar tags are
`S` for text, `I` for two's-complement i64, `F` for unmodified IEEE-754
binary64 bits, and `1` or `0` for booleans. Dates (`D`) store year,
month and day. Times (`t`) store hour, minute, second and nanoseconds.
Local datetimes (`L`) store both groups. Offset datetimes (`O`) append
the negative flag and absolute offset in minutes.

## Profile

A separate `hirsel prof exec` capture at 191 Hz on an Intel Core i9-13900
ranked the inlined [byte reader](hirsel/toml.hirsel#L545) first by self
cycles in both rows. It accounted for 12.84% on parse and 16.95% on lookup.
These are whole-process samples, including preload. The profiler retained
91 and 92 samples respectively with zero lost or unresolved. It marked the
captures degraded because 6 and 11 caller stacks failed to unwind. The
leaf ranking guided inspection of the generated code. It does not measure
the contribution of any one loop to the end-to-end difference.

## Single-core results

On 2026-12-29, the benchmark host (Core i9-13900) ran both release binaries
on P-core CPU 5 with `taskset -c 5 setarch x86_64 -R`. The binaries were
built with compiler kit `de506201b406d9cdf4c83efb5ad59bc731839387`
and GCC 15.2.0, both targeting x86-64-v3. The host was shared. Its
one-minute load went from 5.66 to 6.41 across the two rows.

Each cell is the median of five interleaved pairs after one warm-up pair
per row. `perf stat -D -1 --control=fifo:perf.ctl,perf.ack` measured user
instructions and cycles. Both P-core events had 100% coverage and both
`cpu_atom` events read `<not counted>` on every invocation, including
warm-ups. Both engines returned the expected byte count and checksum.

| Row | Engine | ms | Instructions/B | Cycles/B | ns/B |
|---|---|---:|---:|---:|---:|
| Parse and drop | Hirsel | 220.10 | 130.13 | 34.46 | 8.72 |
| Parse and drop | toml++ | 262.60 | 138.23 | 37.08 | 10.41 |
| Parse and look up routes | Hirsel | 241.74 | 131.92 | 36.25 | 9.58 |
| Parse and look up routes | toml++ | 263.64 | 139.44 | 37.37 | 10.45 |

The [standalone loop](../../../mine/veins/byte-sentinel-loop/) isolates
`horizontal(byte(input, at))`. The native Hirsel loop branches to a zero
value at EOF, compares it against space and tab and checks the cursor
increment for overflow. GCC unrolls the short scan and branches directly
to its exit at EOF. The 16-byte input keeps the scan scalar. In a wider
64-byte probe GCC set up a vector loop and Hirsel took 1.03× its cycles
and 1.51× Clang's.

Seven interleaved triples at 100,003, 4,100,003 and 8,100,003 iterations
on the same CPU produced identical ordered folds. The difference of
outer counter medians divided by 8,000,000 gives the following costs.
Both C compilers used `-O3 -march=x86-64-v3 -ffp-contract=off`. All 63
counter readings had full P-core coverage and uncounted E-core events.

| Scalar scan | Instructions/iteration | Cycles/iteration | Hirsel / peer cycles |
|---|---:|---:|---:|
| Hirsel | 38.44 | 13.07 | 1.00× |
| GCC 15.2.0 | 30.81 | 6.27 | 2.09× |
| Clang 21.1.8 | 29.81 | 8.64 | 1.51× |

Ignoring tabs in the twin changes the first answer from
`10833533879575587978` to `3935230459094544636`.
