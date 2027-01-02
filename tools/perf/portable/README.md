# Portable benchmarks

For same-host Hirsel, rustc, Go and GCC builds and edits, use the
[compilation benchmark](../edit-loop/README.md). The [portfolio miner](../README.md)
also runs clean portable comparisons against rustc, Clang or GCC.

One archive measures one Hirsel commit on another machine. It carries the
commit's toolchain, its verified benchmark kits, the runner and the workloads.
The other machine needs no checkout, service, network or fixed directory.

## Make a bundle

On the machine where `hirsel-perf` is installed:

```sh
cd ~/.local/share/hirsel-perf-native
bin/hirsel-perf "--hirsel-exec=exec.policy git,systemctl,ssh,boat,tar,compiler-cycle,toolchain,elf-census,store-stage,rustc,make" \
  bundle [--commit SHA] [--workload /ABSOLUTE/DIR]...
```

`SHA` is a full commit on `main` and defaults to its head. Missing, stale or
damaged kits are built first. A controller whose deployment builds kits on another
host refuses `bundle`; run it on that host. The archive is `bundles/hirsel-perf-SHA10.tar.gz`,
and each workload added by path extends its name with `+ID`. The command prints
the archive's name and what the added workloads need on the other machine.

## Run it

```sh
tar -xzf hirsel-perf-SHA10.tar.gz
bash hirsel-perf/run [--prepare | --measure] [--rows WORKLOAD[/ROW]]... [--workload DIR]... [--baseline RESULT.json]
```

Without `--rows`, every row runs. The machine must be x86-64 Linux with
`/usr/bin/bash` and coreutils. Rows that record `peak_rss` need GNU time at
`/usr/bin/time`, rows that record `peak_memory` need a `systemd-run --user`
that can turn swap off for a scope, and rows that record counters need `perf`
and `setarch` with user-space counting allowed. A workload states anything else it needs, and a row whose need is unmet
is reported as `UNMET`.

| Exit | Meaning |
|---:|---|
| 0 | At least one row ran, and every selected row is ok |
| 1 | A selected row failed, regressed, was inconclusive or could not run |
| 2 | Wrong arguments or an unsupported machine |
| 3 | The bundle is incomplete or changed; unpack the archive again |

Each finished run writes `hirsel-perf/results/UNIX_TIME/result.json` and
`report.md`. An interrupted run writes neither. The next run compares each row
with its newest ok result, or with the file given to `--baseline`. After three ok
results it also compares with the best level the row sustained, the best median of
three runs in a row, so losses too small for one run's limit still add up to a
regression. Each value is the median of its samples, and 20 samples or more also show
their 95th percentile, which decides nothing. A row that failed or whose need
is unmet shows no value of its own, only its last ok value with that value's commit
and time. Results stay when the archive is unpacked again over the directory. Two values compare only
when all of these are equal:

- the machine, by a digest of `/etc/machine-id`; without that file nothing compares
- the processor model, CPU count, allowed CPUs, governor and turbo setting
- every file of the workload except `README.md`, `.git` and `.hirsel`
- the first line that each program in `requires` printed
- the workload's `config_epoch`

The report says how many earlier results it left out.

### Sizes

A row that names an `artifact` has the finished file read after its timer stopped, on a fresh
build, a cache hit and a rebuild of a missing output alike. The report lists its digest, its
length and the length of each class of bytes, and names the other rows with the same digest, so
that a program's compile time, memory, run time and size read as one candidate's. A size the
file's format cannot tell is a dash, not a zero. `without_debug` is a diagnostic; the file
itself is never stripped.

Sizes compare only between files with one format, target, `basis`, symbol policy, debug
information policy and link mode. When a file grew, the report names the sections and functions
that grew most. `results/UNIX_TIME/contents/` keeps what each image holds for later runs.

### Noise

A run never repeats, trims or drops a sample to look steady. It reports what it
saw, with the load average at each row's start, and judges it against the
values that came before:

- A value's noise is taken from the steps between its successive results: the
  spread of their logarithms' differences, without steps beyond five deviations,
  divided by the square root of two. It is never taken below 0.01 %.
- `instructions:u` decides. A change beyond its noise is `significant`, and one
  that also matters in size makes the row `REGRESSED`.
- A flat or improved `instructions:u`, compared and not `Unclear`, with wall
  time, cycles, or any other limited counter past `limit_pct` is `REGRESSED`
  with verdict `uarch-ipc`. Only an `Unclear` deciding count stays
  `inconclusive`. Either word fails the row, and neither is a baseline for a
  later run. A limited output field does not take that path: it is `REGRESSED`
  as a significant change, not `uarch-ipc`.
- A row without counters is judged by `limit_pct` alone.

Wall time is read from the monotonic clock. Counted commands run without address
randomization and, on a processor with two kinds of core, on its performance
cores. A counter that did not run for the whole command fails the row.

For compile workloads, a restored executable has no definition or reachability count.
The compiler can also report a null instruction count for an unmeasured phase. A row
that requests one of those unavailable counts reports `UNMET`. A reported zero remains
a measurement. A missing field or malformed count fails the row.

### Prepare and measure apart

```sh
bash hirsel-perf/run --prepare --rows store
bash hirsel-perf/run --measure --rows store
```

`--prepare` builds the runner, checks each workload's needs, runs its `setup`
and takes one checked sample of every engine. It names every unmet need, writes
no result and exits 0 only when every selected row passed. `--measure` runs no
`setup`. It refuses a row without a passing `--prepare`, or one whose bundle or
files have changed since. The prepared files remain available for profiling.

To prepare on a build machine and measure on another, copy the whole prepared
`hirsel-perf` directory and every `--workload` directory to the same absolute
paths on the measuring machine, then run `--measure` there with the same arguments.

### Inspect every profiled row

The miner runs `hirsel prof exec` after measuring and asks `hirsel prof top`
for cycle and instruction rankings separately. To repeat that phase in the
prepared miner directory, use the same row selection and a full Hirsel kit.

```sh
./portable "--hirsel-exec=runner/portable/exec.policy shell" "$PWD" "$PATH" "$HOME" \
  --phase profile --profile-bin "$HIRSEL" --rows clickbench
jq '.rows[] | {row, error, quality: .cycles.result.quality.verdict,
  top: .cycles.result.result.rows[0].function}' work/runs/clickbench/profile.json
```

Each selected workload writes one `work/runs/WORKLOAD/profile.json` document
with schema `hirsel.perf.profiles/1`. Its `rows` array follows workload order.
Every entry names its `row` and includes `cycles`, `instructions`, `launch` and
`error`. An unavailable row has an error string. Unavailable probes are null.
A withheld ranking still reports its quality and an empty function list.
`primary` names the row used for the workload finding. A ranked row takes
precedence, then the greater capture sample count, then the earlier row.
If no samples were available the primary is null.

Use the event's `result.result.coverage.total.period` as the denominator for
its functions' `self_total`. The capture-wide `result.quality.samples_total`
includes all events. Count the same capture once. Adaptive retries may merge
several rankings. For a merged event, `result.quality.captures` holds each
contributing quality record. A source location survives a merge only when
all observations of that function agree. The row's `.hprof` is the latest
attempt and can have fewer samples than the merged table.

In a mine snapshot, open `VEINS-detail.md` to see per-row event counts,
quality and gaps. `WORKLOAD.profile.json` holds the complete tables.
`WORKLOAD.json` indexes them in `profiles.rows` and binds them by
`profiles.sha256`. Its `profile_case`, `profile_samples` and findings describe
the primary row alone. The peer estimate belongs to that same row if its
timing was clean. The slowest clean query can be a different row.

## Keep the results

`hirsel-perf` records a result directory in its history, where the board, alerts
and `report` read it:

```sh
hirsel-perf ... run portable --evidence results/UNIX_TIME --commit SHA --host HOST
```

`HOST` is a configured measuring machine and must match the recorded processor.
The directory sits under the data directory. A row is recorded only when every
engine ran, and a change to anything in the list above starts a new series.
Workloads outside the catalog, such as your own, stay in `results/`.

## Workloads

The sibling `hirsel-public-benchmarks` repository supplies five paired suites.
Pass the suite directory to `--workload` when making the bundle or running it
in place. For example, select `--rows iteration-koru/fms-hash-opaque`. The
miner stages each selected directory from the sibling repository's `main`.
These rows share whole-process wall time, instructions and cycles. Compare
engines within each row. A literal loop can fold even when it reports the
same logical visit count as a runtime-bound loop.

| Suite | Rows and peer |
|---|---|
| `osprey-compute-kernels` | 22 integer, recursion, allocation and text kernels against C with exact output hashes and peak RSS |
| `iteration-koru` | 13 literal, runtime-bound, array, callback and channel cases against Rust with kernel time |
| `json-koru` | Recognition, tokens, DOM traversal, partial and full typed decoding against Go with parse and batch times |
| `ecs-koru` | 29 component iteration, insertion, fusion, layout, sparse access and churn cases against C. Each row checks the final state and work count and measures kernel time. |
| `temporal-mini` | Seven paired three-step workflow cases against C with zlib. Memory, buffered and fsync modes compare 250 and 1,000 workflows per batch. A 251-workflow case checks the partial final batch. The oracle checks event counts, commits, WAL bytes and the checksum. |
| `netwasm-compute` | Three allocation-free CRC32, sort and NBody kernels against C with exact output, liveness and work-count checks. |

### Built-in workloads

| Name | Measures |
|---|---|
| `runtime` | Moving buffers, starting up to 16,384 outstanding tasks, replies alone and under contention, step bounds, ordered fan-out, async stress kernels (chained spawn, bounded fan-in + cancel, `TaskSet` slot churn, timer ties, fork-join tree, mixed rings), and one child's output read by `exchange` and by `output` |
| `fanin-contention` | Matched Hirsel, Tokio 1.53.2 and Go 1.27.5 bounded fan-out/fan-in, cancellation storm, equal-deadline timer ties and four-hop reply chains at 1, 4, 16 and 64 producers |
| `store` | Inserts, scans, point reads, and reads while other units read, with the reader local or in its own unit |
| `network` | Wire requests over loopback |
| [`collab-writing`](workloads/collab-writing/) | Two Fugue writers editing 100,000 characters in 1,000, 10,000 or one paragraph. Checks incremental drawing against full layout and follows accepted edits through a live Place query over Wire. |
| `app` | Place requests to a running server |
| `loops` | Range and bounds checks in loops |
| `calls` | Registers and spills across calls |
| `dispatch` | Switches and indirect calls |
| `lookup` | One table of six read by a closed sum, by the same sum from another package, and by a raw byte whose check must stay |
| [`std_sha256_sha512_hmac`](workloads/std_sha256_sha512_hmac/README.md) | SHA-256, SHA-512 and HMAC-SHA256 on short messages, irregular chunks and 64 MiB streams against RustCrypto with default dispatch and portable compression |
| [`std_memmem_simd_search`](workloads/std_memmem_simd_search/README.md) | SIMD single-byte forward/reverse scanning, prepared substring search and streaming hit iteration on prose, pathological and short header corpora against BurntSushi/memchr 2.8.4 |
| [`std_hex_simd_codec`](workloads/std_hex_simd_codec/README.md) | Standard library SIMD lowercase/uppercase hex encoding and validating mixed-case decoding across 32-byte digests, odd lengths (1..255 B) and bulk buffers (4 KiB..1 MiB) against `nervosnetwork/faster-hex` v2.2.0 |
| [`vector`](workloads/vector/README.md) | Reductions, scaling and independent loop exits on one core or four with ordered tasks |
| `memory` | Allocation, reuse and pointer chasing |
| `collections` | Original `List` and `Bytes` indexed writes, growing `push`, `push`/`pop`, `Bytes` append (fixed, dynamic, growth/shrink edges), and a held-out framed-log consumer |
| `json.tools` | Reading and writing typed JSON: 4,096 records with `Option` fields, and with `Presence` fields that tell a missing key from `null` |
| `jpeg` | Baseline and progressive JPEG to RGBA against libjpeg-turbo with and without SIMD |
| [`certs-psl-match`](workloads/certs-psl-match/README.md) | Public Suffix List registrable-domain lookup (`registered_offset`, `registered`, `domain_bucket`) with `hirsel.ai/psl` against rockdaboot/libpsl 0.23.3 |
| [`web-cookie-jar-header-codec`](workloads/web-cookie-jar-header-codec/README.md) | HTTP Cookie and Set-Cookie parsing, writing, owned parsing and a domain-indexed jar against cookie-rs 0.18.4 and cookie_store 0.22.1 |
| [`deep-parser`](workloads/deep-parser/README.md) | Full parses and reparses with `hirsel.ai/hgrep` against tree-sitter, plus region and packed storage for parsed identifiers |
| [`cli-dispatch-startup`](workloads/cli-dispatch-startup/README.md) | Cold CLI process startup and in-process flag dispatch with `hirsel.ai/cli` against `clap` 4.6.10 over a frozen 200-vector argv schedule |
| [`allocator-churn`](workloads/allocator-churn/README.md) | Allocating, growing and freeing owned buffers with up to 256, 4,096 and 65,536 of them alive, against mimalloc |
| [`range-alloc`](workloads/range-alloc/README.md) | Aligned buffer, staging and texture ranges retired after three frames, against Rust BTreeMap |
| [`alloc-stress`](workloads/alloc-stress/README.md) | Allocating, handing over and freeing small blocks on one and four cores, against C and Rust with glibc's allocator |
| [`openmetrics_registry_scrape`](workloads/openmetrics_registry_scrape/README.md) | Two million observations on 1, 4 and 8 workers, through held series and between scrapes, plus OpenMetrics and Prometheus scrapes against client_rust and parsing against client_python |
| [`trace_span_queue_ingest`](workloads/trace_span_queue_ingest/README.md) | W3C context parsing and formatting, span and log JSONL, and bounded export with 1, 4 and 8 producers against OpenTelemetry Rust SDK 0.33.1 |
| [`xz_lzma2_decode`](workloads/xz_lzma2_decode/README.md) | XZ decoding with LZMA2 and CRC64 on 32 MiB of generated source, metadata, binary and mixed data against liblzma 5.8.5 |
| [`macho_archive_object_parse`](workloads/macho_archive_object_parse/README.md) | ARM64 Mach-O objects, BSD ranlib indexes and malformed inputs against Goblin 0.10.6 |
| [`bitpack_varint_delta_stream`](workloads/bitpack_varint_delta_stream/README.md) | 16,384 packets against Yojimbo serialize for bits and bounded integers, with plain C++ loops for deltas, quantized floats, smallest-three quaternions and varints |
| [`archive_ar_member_index`](workloads/archive_ar_member_index/README.md) | GNU, BSD and Debian `ar` directory indexing, lookup, extraction and writing over 128 archives and 139,302 members against libarchive 3.8.12 |
| [`grpc_length_prefix_deframe`](workloads/grpc_length_prefix_deframe/README.md) | gRPC HTTP/2 message framing, fragmented deframing, timeout, status-message and metadata codecs against tonic 0.14.5 |
| [`tar_pax_archive_codec`](workloads/tar_pax_archive_codec/README.md) | USTAR and PAX streaming, metadata and reserved-buffer writing over 16,384 members against tar-rs 0.4.47 |
| [`zip_archive_codec`](workloads/zip_archive_codec/README.md) | ZIP listing, extraction, streaming, writing and refusals over 2,048 small members and 16 MiB of Store, Deflate and Zstd data against zip2 9.10.1 |
| [`archive-compress`](workloads/archive-compress/README.md) | Writing and reading a ustar archive of 10,000 files, and zstd and gzip both ways, against C, libzstd and zlib |
| [`llama2`](workloads/llama2/README.md) | Text generation with a small Llama 2 decoder in FP32 and Q8, with the same logits as llama2.c |
| [`resp-kv`](workloads/resp-kv/README.md) | A key-value server for a subset of RESP with one and with 16 commands to a batch, against C |
| [`redis_resp_wire_parse`](workloads/redis_resp_wire_parse/README.md) | RESP2/RESP3 command parsing and reply encoding with the Hirsel Redis parser against redis/hiredis v1.5.1 |
| [`ws-fanout`](workloads/ws-fanout/README.md) | WebSocket messages from one publisher to 50 and 500 subscribers, against C |
| [`dns`](workloads/dns/README.md) | An authoritative DNS server over UDP with `hirsel.ai/dns`, against C |
| [`dns-message-codec`](workloads/dns-message-codec/README.md) | Owned decoding, compressed encoding, refusals, scans and DoH framing of DNS messages with `hirsel.ai/dns` against hickory-proto 0.26.4 |
| [`stun-ice-codec`](workloads/stun-ice-codec/README.md) | RFC 5389/8489 STUN decode, FINGERPRINT CRC-32 and HMAC-SHA1/SHA-256 authentication, Binding request/success serialization, refusals and ICE-Lite checks with `hirsel.ai/stun_ice` against str0m `is` 0.10.0 |
| [`s3-client`](workloads/s3-client/README.md) | Signing, listing, puts, gets, ranges, a multipart upload and TLS with `hirsel.ai/s3`, against `object_store` and `aws-sdk-s3` |
| [`proxy-stream`](workloads/proxy-stream/README.md) | A reverse proxy that streams 64 KiB and 1 MiB bodies, against C |
| [`front-proxy`](workloads/front-proxy/README.md) | Reverse-proxy static assets, range/ETag/gzip, streaming relay, TLS 1.3, rate limiting, and zero-drop live reload with `hirsel.ai/front` against nginx 1.28.3, Caddy 2.10.2, and Pingora 0.9.1 |
| [`wal-commit`](workloads/wal-commit/README.md) | A write-ahead log that syncs one record, or one from each of 16 writers, before it wakes them, against C |
| [`blake3-streaming`](workloads/blake3-streaming/README.md) | BLAKE3 of whole, chunked and short inputs, and long outputs, against its C implementation |
| [`sqlite-engine-read`](workloads/sqlite-engine-read/README.md) | Read-only SQLite queries against SQLite 3.54.1 with separate timings for fresh and reused statements over 100,000 rows |
| [`clickbench`](workloads/clickbench/README.md) | All 43 ClickBench queries over the same generated Parquet file with `hirsel.ai/hits_bench` and DuckDB on one thread |
| [`orderbook`](workloads/orderbook/README.md) | Matching ten million orders by price and time, as a stream and one at a time, against C++ |
| [`tradebench-atomic`](workloads/tradebench-atomic/README.md) | One million messages through the fixed-layout matching engine, settlement ledger and book hashes against upstream C++ |
| [`tradebench-parse`](workloads/tradebench-parse/README.md) | Generate and validate one million 24-byte gateway messages including damaged fields and checksums against C++ |
| [`tradebench-settlement`](workloads/tradebench-settlement/README.md) | Settle five million transfers in batches, with a second row for fees, duplicate IDs and rejected debits, against C++ |
| [`fft-f64`](workloads/fft-f64/README.md) | Planned complex and real Fourier transforms with RustFFT and realfft |
| [`dense-linalg-f64`](workloads/dense-linalg-f64/README.md) | Dense f64 products, factorizations and solves with faer |
| [`http-router-match`](workloads/http-router-match/README.md) | Build HTTP route tables and dispatch method and path pairs with decoded captures against matchit 0.9.2. |
| [`gltf-glb-scene-decode`](workloads/gltf-glb-scene-decode/README.md) | Decoding and refusing GLB scenes with `hirsel.ai/gltf` against cgltf 1.15, and building rigs, clips and hashes |
| [`http1-head-parse`](workloads/http1-head-parse/README.md) | Request and response heads, pipelines, partial feeds and rejections against httparse 1.10.1. |
| [`sfv-priority`](workloads/sfv-priority/README.md) | RFC 9218 HTTP Priority Structured Fields dictionary parsing and canonical formatting with `hirsel.ai/http_wire` against `ngtcp2/sfparse`. |
| [`jsonschema-2020-validate`](workloads/jsonschema-2020-validate/README.md) | Compile, check, traverse deep references and drop validators with `hirsel.ai/jsonschema`, over the draft 2020-12 keywords that `jsonschema-validate` leaves out, against Rust jsonschema 0.68.0. |
| [`jsonschema-validate`](workloads/jsonschema-validate/README.md) | Checking and refusing instances and compiling and dropping schemas with `hirsel.ai/jsonschema` against the Rust jsonschema crate 0.68.0. |
| [`ssh-openssh-sig-verify`](workloads/ssh-openssh-sig-verify/README.md) | OpenSSH key lines and blobs, fingerprints and detached SSHSIG verification with `hirsel.ai/ssh` against the Rust ssh-key crate 0.7.1. |
| [`ristretto255-msm-sr25519`](workloads/ristretto255-msm-sr25519/README.md) | Ristretto255 encoding, products and multi-scalar sums, and sr25519 verification, with `hirsel.ai/public_crypto` against curve25519-dalek 4.2.0 and schnorrkel 0.11.5. |
| [`keccak-sha3`](workloads/keccak-sha3/README.md) | Keccak-f[1600], SHA3-256, SHA3-512 and Keccak-256 on short messages, irregular slices and 64 MiB, with `hirsel.ai/public_crypto` against XKCP's plain 64-bit C and its AVX2 assembly. |
| [`blake2b-hash`](workloads/blake2b-hash/README.md) | BLAKE2b-256 and BLAKE2b-512, plain and keyed, on short messages, irregular slices and 1 MiB, with `hirsel.ai/public_crypto` against the Rust blake2b_simd crate 1.0.5. |
| [`public_crypto_xxhash64`](workloads/public_crypto_xxhash64/README.md) | XXH64 across short-key, medium-record, 4 KiB page and 1 MiB bulk tiers, plus fused TwoX128 and TwoX256, with `hirsel.ai/public_crypto` against Cyan4973/xxHash 0.8.4. |
| [`proxy_protocol_v2_codec`](workloads/proxy_protocol_v2_codec/README.md) | PROXY Protocol v1/v2 parsing and encoding with nested SSL/TLV and CRC-32C headers against misalcedo/ppp 2.3.0. |
| [`doc_json_patch_merge`](workloads/doc_json_patch_merge/README.md) | Store document RFC 6902 JSON Patch and RFC 7396 JSON Merge Patch over overlay trees with `hirsel.ai/doc` against idubrov/json-patch 5.0.0. |
| [`formats_scan_aho_corasick`](workloads/formats_scan_aho_corasick/README.md) | Multi-literal Aho-Corasick compilation, SIMD prefiltered `first`, closure-predicated `first_where` and overlapping `all` scanning with `hirsel.ai/scan` against BurntSushi/aho-corasick 1.1.5. |
| [`mime-multipart`](workloads/mime-multipart/README.md) | Flat multipart and streaming, nested messages and transfer decoding against mail-parser 0.11.1. |
| [`unicode-grapheme-width-scan`](workloads/unicode-grapheme-width-scan/README.md) | Unicode 18 grapheme iteration, byte-offset recovery and terminal cell widths against Rust unicode-segmentation 1.14.0 and a UCD width oracle. |
| [`semver-req-resolve`](workloads/semver-req-resolve/README.md) | Strict SemVer parsing, sorting and package resolution against dtolnay/semver 1.0.28. |
| [`cron-schedule-next-iter`](workloads/cron-schedule-next-iter/README.md) | Five-field cron parsing, refusal, next occurrence and 64-step iteration in UTC against croner 5.1.3. |
| [`shared-table`](workloads/shared-table/README.md) | Reading and updating one live table from one, two, four and eight cores, against Rust |
| [`simdjson`](workloads/simdjson/README.md) | Parsing, walking and writing three JSON documents with `std.json`, against simdjson |
| [`uuid-rfc9562-codec`](workloads/uuid-rfc9562-codec/README.md) | RFC 9562 UUID parsing and formatting against uuid-rs 1.30.0 |
| [`std-argon2id-kdf`](workloads/std-argon2id-kdf/README.md) | Argon2id v19 derivation at 19 and 64 MiB with one or four lanes against phc-winner-argon2, with raw tag, PHC and verification checks |
| [`std-base64`](workloads/std-base64/README.md) | RFC 4648 standard padded and URL-safe unpadded Base64 encode and strict decode with `std.base64` on 1 KiB, 64 KiB and 16 MiB payloads against `simdutf 7.3.0` (`haswell` / `x86-64-v3`) |
| [`decimal-fixed128-arith`](workloads/decimal-fixed128-arith/README.md) | Parsing, printing, exact arithmetic, rounding and comparison against rust-decimal 1.43.0, with a separate signed 128-bit oracle |
| [`intx-u256-arith`](workloads/intx-u256-arith/README.md) | Fixed-width 128-bit and 256-bit multiplication, division, rounded products and decimal conversion against chfast/intx 0.16.1 |
| [`ip-cidr-lpm-trie`](workloads/ip-cidr-lpm-trie/README.md) | Build, remove and query IPv4 and IPv6 routes against Rust `prefix-trie` 0.10.2, and parse and format literals against `std::net` |
| [`wide-arith`](workloads/wide-arith/README.md) | Saturating `u64` arithmetic and wide multiply with constant `1e9`/`1e18` divisors, against C |
| [`length-prefixed-scan`](workloads/length-prefixed-scan/README.md) | Compact length-prefixed byte-buffer scanning over valid 16B/64B and truncated 16B inputs, against C |
| [`spatial-rtree`](workloads/spatial-rtree/README.md) | Nearest-point and radius searches of `hirsel.ai/spatial_rtree` in two and three dimensions, against nanoflann |
| [Flex layout](workloads/flex-layout/) | Full layout and root width changes at two nesting depths against Yoga |
| [`aws-sigv4-sign`](workloads/aws-sigv4-sign/README.md) | AWS Signature Version 4 canonicalization, cold/cached signing, presigned URLs and verification with `hirsel.ai/aws_sigv4` against `aws-c-auth` 1.2.1 |
| [`git-line-diff`](workloads/git-line-diff/README.md) | Myers and Histogram line comparison with `hirsel.ai/git` on short, source-like, large and repeat-heavy inputs against a C twin |
| [`git-pack-delta`](workloads/git-pack-delta/README.md) | Git pack delta application on small and large objects and 16-hop chains against gitoxide 0.62.0 |
| [`hbat-syntax-render-startup`](workloads/hbat-syntax-render-startup/README.md) | 501 fresh numbered CLI launches and 12 MiB of seven-language ANSI rendering with `hbat` and bat 0.27.0 |
| [`hfd-walk-startup`](workloads/hfd-walk-startup/README.md) | First-byte and exit latency over 501 launches, full 16,384-file walks and filtered emission with `hfd` against `fd 10.5.2` on one core |
| [`hgrep-dir-search`](workloads/hgrep-dir-search/README.md) | Cold-start recursive directory search, `.gitignore` pruning, buffered I/O, line/word/regex/glob/JSON reporting with pinned `hirsel-lang/hgrep` against `ripgrep 16.0.0` (`--threads 1`, `x86-64-v3`) |
| [`hfzf-fuzzy-filter-startup`](workloads/hfzf-fuzzy-filter-startup/README.md) | Cold filtering of 64 path lists and warm top-eight ranking over 200,000 paths and symbols with `hfzf` and skim 5.9.0, using 32 queries in each case mode |
| [`hloc-code-count-startup`](workloads/hloc-code-count-startup/README.md) | Cold JSON CLI startup over 32 files and warm scans of 1,024 files across eight languages with `hloc` against tokei 15.0.0 |
| [`hsd-stream-replace-startup`](workloads/hsd-stream-replace-startup/README.md) | Cold 4 KiB replacement startup, warm 16 MiB literal and regex rewrites, and 64 B / 4 KiB / 64 KiB feeds with `hsd` against `sd` 1.1.0 |
| [`hsed-stream-script-startup`](workloads/hsed-stream-script-startup/README.md) | Cold script-editor startup over 64 inputs, exact POSIX/ERE script oracles, and warm compile/execute passes over 200,000 structured lines with `hsed` against uutils/sed 0.3.0 |
| [`hwc-small-input-startup`](workloads/hwc-small-input-startup/README.md) | Cold-start process launch (first-byte and exit latency) and small-input stdin counting (`0 B`, `64 B`, `4096 B`, plus `1 MiB` streaming control) with pinned `hirsel-lang/htools` `hwc` against `uutils/coreutils 0.8.0` `wc` (`-l`, `-w`, `-c`, `LC_ALL=C`, `x86-64-v3`) |
| [`runner-subscription-retain`](workloads/runner-subscription-retain/README.md) | Three coupled `list.retain` passes from Runner `refuse_unfit_completes` (owned rows, mutable-capture generation stamps, due IDs) against pinned `rustc 1.94.0` `Vec::retain` and explicit-loop controls |
| [`std-omap-cow-btree`](workloads/std-omap-cow-btree/README.md) | Unique edits, retained snapshots, point reads and bounded scans on flat and heap-owned entries in `std.omap` and `imbl::OrdMap` 7.1.0 |
| [`sse-event-stream`](workloads/sse-event-stream/README.md) | WHATWG Server-Sent Events decoding, chunk framing and callback dispatch against `sse-core` 0.3.0 and `eventsource-stream` 0.2.3 |
| [`tls-chacha20-poly1305`](workloads/tls-chacha20-poly1305/README.md) | Sealing and opening ChaCha20-Poly1305 packets from 0 bytes to 1 MiB with the runtime AEAD of TLS and QUIC and with `std.tls_aead`, and Poly1305 alone, against libsodium 1.0.23 |
| `flate` | DEFLATE, zlib and gzip decompress and compress against pinned `libdeflate 1.26` and `zlib` on real Git pack objects and standard payload sizes |
| `join-index` | Out-of-L3 (>170 MiB RSS) hash join (`Map` and 16-lane SWAR/SIMD SwissTable), mutable ordered B-tree index, and multi-level LSM-BTree with tombstones and k-way compaction against canonical native Rust and C peers |
| [`bigint`](workloads/bigint/README.md) | Integer arithmetic, modular powers and decimal text of `hirsel.ai/bigint` from 64 to 4,096 bits against libtommath |
| [`joint-palette`](workloads/joint-palette/README.md) | Model matrices from skeleton local poses, for one rig, crowds and a large hierarchy, against ozz-animation |
| [`masked-occlusion`](workloads/masked-occlusion/README.md) | Occluder triangles drawn into a masked depth buffer and rectangles tested against it, against Intel's Masked Occlusion Culling |
| `regex` | Lazy DFA, capture, backtracking and public regex searches against regex-automata and PCRE2 |
| `sat` | A CDCL SAT solver that takes the same search steps as MiniSat 2.2, on random, pigeonhole, multiplier, colouring and planning formulas |
| [`tantivy-bm25`](workloads/tantivy-bm25/README.md) | Building and querying the in-memory full-text index of `hirsel.ai/search` against Tantivy, on site pages and a larger corpus made from them |
| [`vector-ann`](workloads/vector-ann/README.md) | IVF-RaBitQ, bitset filters, exact scan, index build and compaction against USearch |
| [`hybrid-search`](workloads/hybrid-search/README.md) | BM25 and vector search in one Store transaction, fused by reciprocal rank, against Tantivy and USearch |
| [`graph`](workloads/graph/README.md) | Graph construction, paths, components and topological order from `hirsel.ai/graph` on tiny, uniform and Kronecker graphs |
| [`nav-field`](workloads/nav-field/README.md) | Full navigation-field rebuild versus incremental repair over 4k/16k/65k/262k nodes, edits and queries, with counters, p100 steps, RSS and crossovers |
| [`sparse`](workloads/sparse/README.md) | CSR matrix products, PageRank, direction-switching BFS, sorted intersections and graph construction on uniform and Kronecker graphs |
| `wasm-interp` | Scalar WebAssembly execution and translation of the same modules with Hirsel and wasm3 |
| [`js-bytecode-vm-exec`](workloads/js-bytecode-vm-exec/README.md) | Pure ES2023 JavaScript compile plus execution and precompiled VM execution against quickjs-ng v0.19.0, with exact 48-valid and 32-negative parity |
| [`awk-bytecode-vm`](workloads/awk-bytecode-vm/README.md) | Six frozen POSIX AWK programs compiled and run by the `hirsel.ai/awk` bytecode VM on 16 MiB inputs against `mawk 1.3.4-20261228` |
| [Audio PCM](workloads/audio-pcm/) | Resampling, biquads and PCM16 conversion with the `audio_pcm` package against SciPy's loops in C, built for AVX2 and for SSE2 |
| [Mustache templates](workloads/mustache-template-render/) | Compile 128 reports and render 1,000-row tables as HTML and text with `hirsel.ai/template` and kainjow/Mustache 4.1 |
| [Mesh vertex order](workloads/mesh-fetch/) | Vertex deduplication and vertex-fetch order with the `mesh` package against meshoptimizer |
| [Sound](workloads/sound/) | Stereo mixer and graph against miniaudio, and spatial FIR and reverb against scalar and AVX2 references |
| [`object-elf-parse`](workloads/object-elf-parse/README.md) | ELF64 full parse and header, section and symbol scans on x86-64 and AArch64 images against gimli-rs/object 0.41.1 |
| [`odiff`](workloads/odiff/) | RGBA comparison, antialiasing and complete PNG and JPEG file jobs against odiff |
| [`image-resize`](workloads/image-resize/README.md) | Separable RGBA8 image resampling with `hirsel.ai/image_core` (`Encoded` 8-bit and `Linear` 16-bit light, reused and new plans, opaque and premultiplied alpha) against `fast_image_resize` 6.2.0 (`AVX2`, single-threaded) |
| [`yaml-tree-drop`](workloads/yaml-tree-drop/) | YAML 1.2 Core Schema owned `Value` parse, prune, replace and recursive teardown with `hirsel.ai/yaml` against rapidyaml and an owned C++ tree |
| [`std-float-parse`](workloads/std-float-parse/README.md) | Exact IEEE-754 decimal `f64` and `f32` parsing (`std.float.parse64` / `parse32`) across 4,000,000 frozen tokens against `fast_float` 9.0.2 |
| [`std-float-format-shortest`](workloads/std-float-format-shortest/README.md) | Shortest IEEE-754 `f64`/`f32` extraction and ASCII formatting (`std.float.shortest64` / `shortest32` / `push_f64` / `push_json_f64`) across 1,048,576 deterministic bit patterns per width against Dragonbox 1.1.3 |
| [`key-projection-rollup`](workloads/key-projection-rollup/README.md) | Sales projection, unique indexing, stable grouping and ordered sums in `hirsel.ai/collections`, direct Hirsel and C++20 with `unordered_dense` |
| [`columnar-last-seen`](workloads/columnar-last-seen/README.md) | Active-user replay, borrowed timestamp scans, retained IDs and churn in `hirsel.ai/collections` against Map, interner and two C++20 `unordered_dense` layouts |
| [`tensor-autograd`](workloads/tensor-autograd/README.md) | FP32 view gradients, batched products, reductions and MNIST training against TorchNim, OpenBLAS and strict C, with optional PyTorch CPU. |
| [`tensor-gpu`](workloads/tensor-gpu/README.md) | Opt-in FP32 matrix product, chain, reductions and carried state with every-step or final-only readback on Vulkan hardware and the same CPU. |
| [`lru-cache-generic`](workloads/lru-cache-generic/README.md) | The generic `Lru` of `hirsel.ai/collections` on frozen 2,000,000-operation Zipf and scan traces, at 256, 4,096 and 65,536 entries over `(u64, u64)`, `(String, u64)` and `(String, Bytes)`, against `lru-rs` 0.19.3 |
| [`radix-trie-prefix-scan`](workloads/radix-trie-prefix-scan/README.md) | Building and updating a byte trie and scanning full or bounded prefixes with `hirsel.ai/collections` and Rust `radix_trie` |
| [`std-float-transcendentals`](workloads/std-float-transcendentals/README.md) | `std.float` `exp`, `exp2`, `ln`, `log2` and `pow` over 1,048,576 frozen `f64` inputs each against Arm optimized-routines v26.07 |
| [`math-dist-cdf-quantile`](workloads/math-dist-cdf-quantile/README.md) | Normal PDF/CDF/survival/quantile, binomial PMF/CDF and Poisson PMF/CDF over 524,288 frozen double queries against Boost.Math 1.93.0 |
| [`strsim-edit-distance`](workloads/strsim-edit-distance/README.md) | Unicode Levenshtein, OSA, unrestricted Damerau and Jaro–Winkler on 16,384 pairs against RapidFuzz C++ 4.2.0, with ranked suggestions over four 4,096-candidate dictionaries |
| [`brotli-codec`](workloads/brotli-codec/README.md) | RFC 7932 Brotli decode and encode (q1, q4, q6, `lgwin=22`) with `hirsel.ai/brotli` across four 8 MiB profiles against `google/brotli` |
| [`lz4-block-codec`](workloads/lz4-block-codec/README.md) | Raw LZ4 blocks at the default and highest level, dependent 64 KiB blocks and safe decoding with `hirsel.ai/lz4` across four 8 MiB profiles against liblz4 1.10.0 |
| [`hjq-query-eval`](workloads/hjq-query-eval/README.md) | Seventeen frozen jq filter compilation, JSON parsing, streaming/tree evaluation and compact output workloads with `hirsel-lang/hjq` against `jaq` 3.2.0 |
| [`globset-path-match`](workloads/globset-path-match/README.md) | Compile 256 glob patterns and scan 16,384 repository paths plus eight repeated-star cases with `hirsel-lang/glob` and ripgrep `globset` 0.4.21 |
| [`hsort-keyed-batches`](workloads/hsort-keyed-batches/README.md) | Sub-128-row field-2 keyed TSV batch sorting (`hirsel.ai/sort.sorted`, 4,096 batches × 8/32/96/127 rows, ascending and reverse) against Rust `slice::sort_unstable_by` (`x86-64-v3`) |
| [`bdd-robdd-ite-solver`](workloads/bdd-robdd-ite-solver/README.md) | Compiler ROBDD construction, symbolic arithmetic proofs and satisfying assignments against OxiDD 0.13.0 |
| [`bvh-sah-ray-traverse`](workloads/bvh-sah-ray-traverse/README.md) | Static SAH construction, closest and all-hit rays and AABB overlap in math3d against svenstaro/bvh 0.13.0 |
| [`primes-drag-race`](workloads/primes-drag-race/README.md) | Faithful odd-only Sieve of Eratosthenes with packed and byte flags against C17 and Rust |
| [`gif_lzw_frame_decode`](workloads/gif_lzw_frame_decode/README.md) | High-entropy, interlaced and animated GIFs to composited RGBA8 with `hirsel.ai/image_core` against image-gif 0.14.2, with 64 rejected streams |
| [`voxel-greedy-mesh-chunk`](workloads/voxel-greedy-mesh-chunk/README.md) | 32×32×32 voxel greedy meshing across isolated, 26-neighbor world, terrain, noisy and transparent chunks in `hirsel.ai/voxel` against `bonsairobo/block-mesh-rs` 0.2.0 |
| [`qoi-image-codec`](workloads/qoi-image-codec/README.md) | QOI 1.0 lossless RGBA8/RGB8 encode and decode across UI, gradient, noisy and sprite tiers in `hirsel.ai/image_core` against `phoboslab/qoi` 1.0, with 64 rejected streams |
| [`thumbhash-dct-codec`](workloads/thumbhash-dct-codec/README.md) | ThumbHash 2D DCT compact placeholder encode and decode across opaque, alpha and low-res avatar tiers in `hirsel.ai/image_core` against `evanw/thumbhash`, with 128 rejected streams |
| [`qr-reed-solomon-codec`](workloads/qr-reed-solomon-codec/README.md) | ISO/IEC 18004 QR Code Versions 1–40 encoding, GF(2^8) Reed-Solomon interleaving and 8-mask selection with `hirsel.ai/qr` against nayuki/QR-Code-generator 1.8.0 |
| [`crdt-fugue-text-replay`](workloads/crdt-fugue-text-replay/README.md) | Fugue collaborative text CRDT 259k-op local replay, 64k-op 4-author remote merge, full materialization and binary snapshots with `hirsel-lang/crdt` against `y-crdt` 0.28.2 |
| [`ogg_page_crc_demux`](workloads/ogg_page_crc_demux/README.md) | RFC 3533 Ogg page CRC-32 scan, small-page and multi-page continued/multiplexed packet demux and page mux with `hirsel.ai/media_container` against xiph/ogg libogg 1.3.6, with 128 rejected streams |
| [`h264_nal_rbsp_parse`](workloads/h264_nal_rbsp_parse/README.md) | H.264 SPS, PPS and slice-start parsing with `hirsel.ai/media_bits` against h264-reader 0.10.0, RTP payload headers against a hand-written reference, and 6,144 rejected units |
| [`webm_ebml_cluster_demux`](workloads/webm_ebml_cluster_demux/README.md) | WebM/EBML header and Cues probing, multi-track Opus + VP8/VP9/AV1 laced cluster demuxing and interleaved muxing with `hirsel.ai/media_container` against libwebm 1.0.0.32, with 128 rejected streams |
| [`mp4_isobmff_box_demux`](workloads/mp4_isobmff_box_demux/README.md) | ISO BMFF / MP4 VOD probing, dense sample-table indexing, faststart parity, CMAF/fMP4 SIDX + fragment demuxing and muxing with `hirsel.ai/media_container` against Bento4 v1.6.0-641, with 128 rejected streams |
| [`encodings-streaming-text-decode`](workloads/encodings-streaming-text-decode/README.md) | One-shot and streaming UTF-8, UTF-16LE/BE and Windows-1252 decoding against encoding_rs 0.8.44, with additional UTF-32 and Latin-1 checks |
| [`encodings_base58_codec`](workloads/encodings_base58_codec/README.md) | Base58 Bitcoin and Flickr encoding, decoding and refusal across 20B/32B/64B keys and 128 B..2 KiB multi-limb payloads with `hirsel.ai/encodings` against bs58 0.5.1 and five8 1.0.0 |
| [`csv-streaming`](workloads/csv-streaming/README.md) | RFC 4180 reading into flat columns and quoted writing with `hirsel.ai/csv` across four 4 MiB profiles, one of them fed 4096 bytes at a time, against csv-core |
| [`xml-pull-dom`](workloads/xml-pull-dom/README.md) | XML 1.0 trees and serialization with `hirsel.ai/xml` across S3 listings, SVG and Atom/RSS feeds against pugixml, and the pull reader on the same documents |
| [`cbor-canonical-codec`](workloads/cbor-canonical-codec/README.md) | RFC 8949 decoding, deterministic encoding and validation of 2,048 telemetry documents with `hirsel.ai/cbor` against libcbor 0.15.2 |
| [`toml-document-parse`](workloads/toml-document-parse/README.md) | TOML 1.0 tree construction and teardown, with a second row that looks up service routes across 256 configurations, against toml++ 3.5.2 |
| [`ini-config-parse-codec`](workloads/ini-config-parse-codec/README.md) | INI configuration parse, canonical serialization and table teardown across 4,096 documents (~32.4 MiB) plus 256 rejected malformed inputs with `hirsel.ai/ini` against `zonyitoo/rust-ini` 0.21.3 |
| [`hcsv-query-startup`](workloads/hcsv-query-startup/README.md) | Pure-Hirsel hcsv CSV cold startup and streaming select/filter/stats against medialab/xan 0.61.0 over 64 small fixtures, a 23.9 MB table, and 32 negative cases |
| `opus-dsp` | CELT transforms, pitch, comb and LPC, SILK resampling and PVQ decoding against scalar and x86 libopus |
| [GPT-2 training](workloads/gpt2-training/) | GPT-2 FP32 forward and training steps with `hirsel.ai/math`, bit-equal to llm.c built strict and with OpenMP |
| `pinned` | Libraries at fixed revisions: DEFLATE, Zstd, vector search, HTTP/2, QUIC frames and recovery, protobuf and JPEG |
| [`natural`](workloads/natural/README.md) | Three ordinary whole programs (weblog aggregation, expression AST, inverted index) against Rust (std and FxHash) |
| [`json-tree`](workloads/json-tree/README.md) | Ordinary JSON tree parse, transform and print against Rust (std and FxHash) |
| [`interp`](workloads/interp/README.md) | Ordinary lexically scoped AST interpreter against Rust (std and FxHash) |
| [`eventlog`](workloads/eventlog/README.md) | Ordinary structured event-log aggregation pipeline against Rust (std and FxHash) |
| [`graph-paths`](workloads/graph-paths/README.md) | Ordinary zone-weighted graph analysis and Dijkstra shortest paths against Rust (std and FxHash) |
| [`pretty`](workloads/pretty/README.md) | Ordinary Wadler-style document pretty printer against Rust (std and FxHash) |

In `runtime`, the engines of these rows are variants of one loop or fan-out, so they take turns:

| Row | Engines |
|---|---|
| `steps-sum` | The sum of 0 through 65,535 in a plain loop: `none` without a step bound, `fixed` with room to spare, `exact` with just enough steps, `short` with one too few, and `setup` for the part every engine pays before its loop |
| `steps-codec` | The same, with a record encoded and decoded for each number |
| `fanout` | `std.task.map` over 4,096 items at widths 1, 4 and 8 |
| `fanout-stop` | Collect 2,048 items with `std.task.map`, then use `std.task.all` to cancel the next batch on its first error |
| `async-chained` | Nested spawn-join chains (`local` depth 256 vs `unit` depth 64) |
| `async-fanin` | Bounded MPSC channel backpressure (`clean` full drain vs `cancel` mid-flight cancellation of blocked producers with linear-token conservation) |
| `async-slot-churn` | `TaskSet` sliding-window slot reuse and stale-ID ABA removal checks |
| `async-timer-ties` | Virtual-clock tied deadline buckets with mid-tie cancellation and drop witnesses |
| `async-fork-join` | Binary fork-join task tree (`2^10 - 1` nodes per round) |
| `async-mixed-ring-time` | Concurrent token rings over `conn` plus background CPU units on four CPUs |
| `async-stress-heavy` | Combined 8-kernel async stress campaign on four CPUs (companion smoke row `async-stress-smoke`; see [`workloads/runtime/async_stress/README.md`](workloads/runtime/async_stress/README.md) for sources and replay) |
| `async-prim-task` | Task lifetime controls: synchronous `create`, zero-spawn `park-wake`, pre-completed `join-ready`, and sequential `spawn-join` (companion smoke `async-prim-smoke`, refusal check `async-prim-refusal`; see [`workloads/runtime/async_primitives/README.md`](workloads/runtime/async_primitives/README.md)) |
| `async-prim-waves` | Fixed total local tasks (`16,384`) varying live task high-water (`live-1` through `live-1024`), separating cold first wave from warm later waves and spawn vs join phases |
| `async-prim-channel` | Bounded cap-4 channel handoff controls: `plain` `u64`, `token-clone` (`AccountedToken` per-message `Sender` clone/drop), isolated `clone-drop`, and `cancel-drain` |
| `async-prim-timer` | Virtual-clock timer controls: `register` (spawn + arm), `wake-tied` (advance + wake already-armed), and `cancel-armed` (cancel already-armed timers) |
| `async-prim-handoff` | Same-payload 64-byte handoff across `local-channel`, `unit-conn-copy`, and zero-copy `unit-conn-shared` (`async-prim-handoff-4k` repeats at 4,096 bytes) |

A change that moves `steps-sum` and not `steps-codec` is in the code of the loop. These rows
count `instructions:u` on one CPU, and the same names with `-time` measure wall time. The
fan-outs of `fanout-time` and `fanout-stop-time` have four CPUs. The separate rows
`steps-check`, `fanout-check` and `fanout-stop-check` measure nothing: they find where a refused
loop stopped and how each item ended.

The first two programs of `json.tools` differ only in the type of two fields, so `typed` shows what a
change costs programs that use typed JSON without `Presence`, and `patch` what a patch costs. Each
engine is one direction, and `setup` is the part both pay before the first round. A round checks
the records' sums or the text byte for byte. The document is spelled out by the program, not by the
writer under test.

The `sums-` rows price a sum type's value codec (`read`, `write`, `resolve`, `schema`) and its typed
JSON. `sums-plain` has a variant whose fields have no names, `sums-named` names them, and
`sums-moved` reads what a writer with the same names in another order wrote.

`pinned` builds the same source with each bundle's compiler. Its `frozen-SHA`
engines are the standard library's DEFLATE and Zstd as they were at that commit,
and `std` is the bundle's own. Compare one frozen engine across bundles for the
compiler's effect, and two engines within a bundle for the source's. The
`-damaged`, `-changed`, `-short` and `vector-l2` rows do the same work and must
give another answer.

[`mixed/`](mixed/README.md) defines traffic for transports that share one
connection among many streams, and judges what a driver records.

## Your own workload

A workload is a directory with a `workload.json`. It can live anywhere and is
never added to this repository. Give it to `bundle` to pack a copy, or to `run`
to use it in place. [`example/`](example/workload.json) is complete:

```sh
# packed
hirsel-perf ... bundle --workload /srv/bench/example
bash hirsel-perf/run --rows example-sort
# in place
bash hirsel-perf/run --workload /srv/bench/example --rows example-sort
```

A packed directory may hold regular files of up to 256 MiB each and no links.
Use larger inputs in place. The commands in a workload run with your account's
rights, so run only workloads you trust. An archive holds every file of the
workloads packed in it, so share it only with people who may see them.

```json
{
  "schema": "hirsel.perf.workload/1",
  "id": "my-service",
  "title": "One line for people",
  "commit": "SHA of the measured code (optional)",
  "landed_at": "2026-01-31T12:00:00Z (optional, needs commit)",
  "requires": [{"name": "Node", "argv": ["node", "--version"], "expect": "v24."}],
  "setup": [["{workload}/bin/prepare", "{setup}/input"]],
  "rows": [{
    "id": "decode",
    "samples": 5, "warmup": 1, "timeout_s": 600,
    "server": {"argv": ["{workload}/bin/serve"], "ready": "listening on "},
    "engines": [
      {"engine": "candidate", "argv": ["{workload}/bin/new", "{setup}/input", "{port}"]},
      {"engine": "reference", "argv": ["{workload}/bin/old", "{setup}/input", "{port}"]}
    ],
    "metrics": [
      {"name": "wall_ns", "unit": "ns", "better": "lower", "from": "wall", "limit_pct": 10},
      {"name": "p99_ns", "unit": "ns", "better": "lower", "from": "output",
       "path": "/latency_ns", "percentile": 99}
    ],
    "checks": {
      "expect": {"/failed": 0},
      "equal": [["/finished", "/requested"]],
      "same": ["/output_sha256"],
      "verify": ["{workload}/bin/same-answer", "{workload}/expected", "{output}"]
    }
  }]
}
```

- Commands get your `PATH` and `HOME`, `LC_ALL=C` and no other variable.
- `requires`: the command must exit 0 and print `expect`. Its first line should name
  the version and nothing that varies between runs.
- `setup` runs once before the rows. `server` starts before every sample. The
  word after its `ready` line becomes `{port}`.
- Engines take turns within each sample. The starting engine rotates each round.
  Ratios in the report compare the first
  engine with the others.
- An engine's `before` is a list of commands. They run in order before each of its
  samples, in the sample's working directory and outside the measurement.
  Set `refusal_before` to the one-based index of a step that must exit 1 during
  recovery testing. Every other step must succeed.
  For a Hirsel resident edit, set `resident_before` to the one-based index of the
  initial build. The runner keeps one shell session open through the measured
  command. It enables `HIRSEL_RESIDENT_TRACE=1` on both builds and requires the
  same resident PID for each. The runner records that PID as `resident_pid` in
  compiler samples. The initial build and its resident stay outside the measured
  command's cgroup and process counters. Wall time includes the wait for the resident.
- An engine's command must end with the status `exit`, 0 unless given. A compiler
  that should refuse a broken program is measured this way.
- `from` names where a metric comes from:

  | `from` | Value |
  |---|---|
  | `wall` | Monotonic time from start to exit |
  | `peak_rss` | The largest resident set of any one process, by GNU time |
  | `peak_memory` | The peak of the whole process tree, by its cgroup's `memory.peak`; not with `server` |
  | `lower_codegen` | Elapsed nanoseconds for the compiler walk, from the combined phase or the sum of its separate lower and codegen phases |
  | `counter` | `path` names one of `instructions:u`, `cycles:u`, `branch-misses`, `cache-misses` and `faults:u` |
  | `section` | `path` names one size of the row's `artifact`: `total`, `text`, `rodata`, `data`, `unwind`, `symbols`, `debug`, `headers`, `padding`, `other`, `zero_fill`, `without_debug` or `companions` |
  | `output` | A number in the JSON object on the last line of stdout, at the JSON pointer `path` |

  `percentile` takes that rank of an output array, and `per` divides by another
  output field. In a path, the step `name=lower` takes the element of a list whose
  `name` is `lower`.
- `limit_pct` makes a larger loss against the baseline a regression, or
  inconclusive where `instructions:u` disagrees.
- `zero` admits a metric whose value may be zero.
- `tier` on a row groups it for the report's geometric means. Tiers are never
  averaged together.
- `scale` on a row, `{"series": "enum", "n": 1024}`, places it in a series. A
  series of four or more sizes fails when `instructions:u` strays from a straight
  line in `n` by more than 5 % of its largest value.
- `config_epoch` on the workload is a number to raise when the way it measures
  changes and earlier values no longer compare.
- `profile_stack_bytes` sets the user stack copy per CPU sample during profiling.
  Leave it out to use the profiler default. Use a multiple of eight between 8
  and 65,408 bytes when truncated stacks hide callers. Larger copies put more
  pressure on the recording buffers. Check sample losses before using a ranking.
- `checks` needs at least one entry. `expect` fixes output fields, `at_most`
  bounds them, `equal` compares two of them, `same` must agree across engines and samples,
  `stdout_sha256` fixes stdout, and `verify` must exit 0 given the file
  `{output}`. A path in `same` may name a whole list or object, and the entry
  `artifact` stands for the bytes of the row's `artifact` file. Use `observation`
  to compare the stdout of the row's untimed `verify` command.
- An engine can have `checks` of its own beside the row's, without `same`. A row that
  measures an incremental build next to a clean one gives only the first a budget,
  and `same` holds both to one image and one set of diagnostics.
- A failed check, a missing field or a metric that is not above its floor fails the
  engine's row, and none of its samples are reported.
- `{bundle}`, `{workload}`, `{toolchain}`, `{setup}`, `{work}` and `{sample}` name
  the bundle, the workload's directory, the bundled `hirsel` directory, the
  setup directory, the sample's empty working directory and its number.
  For Linux CPU selection, use a whole argument in an engine or prerequisite.
  `{cpu}` selects the first allowed CPU. `{cores:4}` selects four allowed CPUs on
  distinct physical cores. `{threads:8}` selects eight hardware threads, taking
  one per core before adding siblings. Both counts are configurable. The
  runner reads Linux thread sibling lists and reports unmet requirements
  when a mask cannot fit. Counter runs on hybrid hosts use performance cores.

Unknown keys are refused.

Compiler rows preserve available phase, stage, work, pass, profile, native, invalidation
and cache records in `compiler_samples`, with the source of each test, including reports
from rejected attempts. A build whose reasons do not add up to the bodies it rechecked
fails. A null phase
instruction count makes an instruction benchmark unavailable. Smoke runs can
still check the profile format. An active build with all counts
zero fails. An executable cache hit need not run a phase. For compiler builds
in the `cache` tier, `--no-remote-cache` identifies the local control. The runner
requires evidence of remote lookups otherwise and compares only matching
lookup outcomes. A partially populated depot has its own `remote-mixed` outcome.
| [`std_int_decimal_codec`](workloads/std_int_decimal_codec/README.md) | Pure-Hirsel decimal u64/i64 parsing, delimiter scanning and formatting against rust-lexical v1.0.6 |
| [`std_http_date_codec`](workloads/std_http_date_codec/README.md) | Pure-Hirsel RFC 9110 IMF-fixdate, RFC 850 and asctime parsing plus formatting against pyfisch/httpdate v1.0.4 |
| [`std_pem_rfc7468_codec`](workloads/std_pem_rfc7468_codec/README.md) | RFC 7468 PEM bundle decoding, single-block parsing, and 64-column encoding against RustCrypto pem-rfc7468 1.0.0 |
| [`std_list_closure_pipeline`](workloads/std_list_closure_pipeline/README.md) | Pure-Hirsel `std.list` higher-order `scoped fn` closure pipelines (`filter_map`, `map`, `sort`, `dedup_by`, `binary_search_by`, `partition_point`, `position`, `find`, `is_sorted_by`, `any`, `all`) against `rust-itertools/itertools` 0.16.1 |
| [`webrtc-sdp-session-codec`](workloads/webrtc-sdp-session-codec/README.md) | WebRTC SDP session parsing and canonical writing against Mozilla `webrtc-sdp` 0.3.18 |
| [`ws-frame-codec`](workloads/ws-frame-codec/README.md) | Pure-Hirsel RFC 6455 WebSocket frame decoding, AVX2 masking, UTF-8 validation and encoding against tungstenite-rs 0.30.0 |
| [`ui-text-bidi-resolve`](workloads/ui-text-bidi-resolve/README.md) | Unicode UAX #9 bidi screening, embedding-level resolution and visual reorder against servo/unicode-bidi 0.3.18 |
| [`htoml-query-startup`](workloads/htoml-query-startup/README.md) | Pure-Hirsel TOML 1.0 CLI cold startup, validation, dotted-path lookup and formatting against tamasfe/taplo 0.9.3 |
