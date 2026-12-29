# gRPC HTTP/2 framing and metadata codecs

This workload measures `hirsel.ai/grpc@3` from source commit
`6058ae9cd7fd437a26b8e70038d71497624941d2`. The pinned package archive is
`package/grpc.hpkg` with lock root
`sha256:e572876ba95fe216135f8c11387069e6e51ea11617ba612adf111e8fa2cfe0f8`.
The tonic peer is 0.14.5 at commit
`3f7caf3171393734ef19e12d010bd9c945c9e242`.

The peer uses tonic `Streaming` and `EncodeBody` over an in-memory body with a
no-op waker. Network I/O, HTTP/2 transport, process startup, corpus generation,
and answer hashing are outside each timed interval.

## Corpus

`peer generate` uses SplitMix64 seed `0x47525043`. The four generated files are
excluded from Git. Their digests are in `corpus.sha256`. The checked-in source
digests cover the packed grpc archive, its exact h2 and http_wire closure, and
the license files.

* `small-16k` deframes 100,000 messages of 16..256 bytes packed into 16 KiB
  chunks.
* `small-frag` deframes the same 100,000 messages after deterministic 3..511
  byte fragmentation.
* `decode-owned` is the ownership control for the small stream.
* `large` deframes 1,024 messages of 4 KiB..64 KiB with one frame per chunk.
* `frame-small` and `frame-large` encode the two message sets.
* `timeouts`, `status`, `bin`, and `metadata` each run 131,072 deterministic
  batches.
* `negative` checks 256 malformed compression, size, truncation, and metadata
  cases.

The four generated files total 100,374,678 bytes, which is 95.7 MiB. All
eleven rows compare the complete ordered answer digest and unit count.

## Equality and deliberate differences

Deframed FNV digests, encoded stream bytes, timeout parser values, status values,
decoded status messages, binary values, metadata booleans, refusal booleans,
and unit counts match exactly. Tonic rounds timeout values down when it formats
`grpc-timeout`, while Hirsel rounds up. The timeout row checks the common parser
inputs and both encoder rules independently. Tonic percent-escapes a few
protocol-permitted `grpc-message` bytes that Hirsel leaves visible. The status
row decodes each side's own encoding before comparison.

The consumer imports `grpc.wire` from the packed public package. The copied
`grpc.hirsel` and `wire.hirsel` files were removed.

## Measurements on 2026-12-29

`pick-box` selected `bazelbox-03`. It is an Intel Core i9-13900 running Linux
7.0.0-22-generic. The selected P-core was CPU 11 from the allowed P-core set
`0-3,8-11`. The load average at selection was 8.30, 7.82, and 7.78. CPU 11
was idle in the one-second per-CPU sample before the run. The governor was
`powersave`, so these readings are marked `smoke`. The run used six alternating
pairs per row, CPU 11 pinning, `perf stat` for `instructions:u` and `cycles:u`,
and 100% `cpu_core` counter coverage. `cpu_atom` was `<not counted>` for every
sample. Values below are medians over the six pairs and are per reported unit.

| Row | Hirsel instructions | Tonic instructions | Hirsel cycles | Tonic cycles | Hirsel ns | Tonic ns |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `small-16k` | 1,295.4 | 788.9 | 622.0 | 591.1 | 138.1 | 133.0 |
| `small-frag` | 1,367.8 | 937.7 | 628.9 | 698.0 | 139.6 | 155.3 |
| `decode-owned` | 1,295.4 | 874.8 | 623.9 | 735.9 | 136.9 | 163.3 |
| `large` | 213,940.8 | 119,155.1 | 152,232.5 | 150,358.9 | 33,064.6 | 34,040.9 |
| `frame-small` | 111.7 | 2,581.8 | 112.7 | 498.1 | 83.7 | 156.7 |
| `frame-large` | 2,974.6 | 561,827.2 | 13,083.5 | 137,128.1 | 16,784.9 | 52,210.9 |
| `timeouts` | 6,347.0 | 13,605.0 | 1,998.1 | 5,316.8 | 622.8 | 1,658.7 |
| `status` | 9,103.2 | 49,771.0 | 2,371.7 | 20,034.8 | 909.0 | 5,719.7 |
| `bin` | 4,228.2 | 3,996.0 | 1,490.1 | 1,021.0 | 377.4 | 237.4 |
| `metadata` | 2,792.0 | 217.0 | 977.7 | 40.7 | 343.3 | 9.3 |
| `negative` | 427.4 | 1,097.8 | 223.5 | 433.3 | 43.0 | 106.1 |

## Where the time goes

`perf record -D -1 --control=fifo:... -g --call-graph dwarf` and `perf annotate`
ran around the same acknowledged timed window for every row where Hirsel used
more instructions or cycles and for the two most expensive winning rows,
`timeouts` and `status`. The profiles were taken for both engines.

* `small-16k` is dominated by Hirsel `hash_message` and `move_bytes`, while
  Tonic is dominated by `HashDecoder::decode`, `StreamingInner::decode_chunk`,
  and `BytesMut::advance_unchecked`. `small-frag` adds the Hirsel
  `grpc.wire.feed` loop and Tonic remains dominated by its decoder.
  `decode-owned` is 87.8% Hirsel `hash_message`, with the rest in `wire.feed`
  and release. Tonic spends 56.2% in `HashDecoder::decode`, 14.6% in
  `StreamingInner::decode_chunk`, and 12.8% copying into owned bytes. The extra
  Hirsel instructions are owned-message and list work, while Tonic's borrowed
  decoder avoids some of it.
* `large` is 96.8% Hirsel `hash_message`, with the remainder in `move_bytes`.
  Tonic is 88.2% `HashDecoder::decode` and 8.9% its bytes path. Hirsel is
  slightly faster in wall time despite more instructions.
* `bin` is dominated by Hirsel list reserve/release and
  `std.base64.decode_alphabet`/`decode_rest`, with `wire.encode_value` below
  those. Tonic spends its samples in `HeaderValue::from_shared`, the binary
  value encoder/decoder, and allocation. The library path is correct, and no
  compiler defect was reproduced.
* `metadata` is dominated by `list_one_block` and list release, then
  `wire.check_metadata`, `metadata_good`, `metadata_bad_value`, and
  `wire.is_reserved`. Tonic spends the short window in `HeaderName::from_bytes`
  and the ASCII value validator. This is a workload-shape difference in
  repeated construction and validation, with no compiler or library fault found.
* `timeouts` spends Hirsel samples in decimal digit conversion,
  `wire.encode_timeout`, `wire.parse_timeout`, string append, and output list
  growth. Tonic spends more time in `Request::set_timeout`, header lookup,
  formatting, and allocation. `status` has the same Hirsel list and SHA work
  around `wire.encode_message` and `wire.decode_message`, while Tonic spends
  its time in HeaderMap insertion, hashing, percent encoding, and allocation.

No library repair or compiler vein was justified. The inspected machine loops
match the source algorithms and the equality laws remain green.

## Changed sections

The package migration changed `hirsel/hirsel.hdata`, `hirsel.lock`, the package
archives, and `hirsel/main.hirsel` imports. The corpus counts changed in
`peer.rs`, `hirsel/main.hirsel`, the candidate, and `workload.json`. The corpus
and answer digests were regenerated. The two drivers now accept acknowledged
`--perf-fifo` windows, and `measurements.tsv` contains six alternating pairs
for both engines on every row.

Unchecked scope includes a quiet-governor qualified run on an idle box, a
compiler or standard-library repair, and a fresh remote full perf-suite sweep.
