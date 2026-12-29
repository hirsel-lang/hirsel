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

The original six-pair pass used `bazelbox-03`, an Intel Core i9-13900 running
Linux 7.0.0-22-generic, with CPU 11 pinning and `powersave`. The five repaired
rows (`timeouts`, `status`, `bin`, `metadata`, and `negative`) were remeasured
with the same six alternating pairs on `bazelbox-05`, the same CPU model and
CPU 11 pinning. Its load average at selection was 10.30, 17.42, and 13.63.
CPU 11 was idle in the one-second per-CPU sample before the repair pass. The
governor was `powersave`, so all readings are marked `smoke`. Both passes used
`perf stat` for `instructions:u` and `cycles:u` with 100% `cpu_core` counter
coverage. `cpu_atom` was `<not counted>` for every sample. Values below are
medians over the six pairs and are per reported unit. Unchanged rows retain
their original `bazelbox-03` readings.

| Row | Hirsel instructions | Tonic instructions | Hirsel cycles | Tonic cycles | Hirsel ns | Tonic ns |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `small-16k` | 1,295.4 | 788.9 | 622.0 | 591.1 | 138.1 | 133.0 |
| `small-frag` | 1,367.8 | 937.7 | 628.9 | 698.0 | 139.6 | 155.3 |
| `decode-owned` | 1,295.4 | 874.8 | 623.9 | 735.9 | 136.9 | 163.3 |
| `large` | 213,940.8 | 119,155.1 | 152,232.5 | 150,358.9 | 33,064.6 | 34,040.9 |
| `frame-small` | 111.7 | 2,581.8 | 112.7 | 498.1 | 83.7 | 156.7 |
| `frame-large` | 2,974.6 | 561,827.2 | 13,083.5 | 137,128.1 | 16,784.9 | 52,210.9 |
| `timeouts` | 5,407.0 | 13,579.0 | 1,080.9 | 3,260.9 | 283.9 | 843.5 |
| `status` | 9,112.2 | 49,761.0 | 1,862.1 | 13,032.0 | 491.4 | 3,303.1 |
| `bin` | 4,244.2 | 3,991.0 | 820.4 | 1,025.4 | 212.7 | 262.6 |
| `metadata` | 768.0 | 2,123.0 | 183.1 | 520.5 | 47.1 | 131.8 |
| `negative` | 289.2 | 1,122.4 | 106.2 | 453.6 | 23.1 | 128.9 |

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
* `bin` uses four prebuilt runtime values and a prebuilt `trace-bin` key on both
  sides. Hirsel's profile shows the encoded and decoded binary-value loop in
  the generated image. Tonic spends its samples in `HeaderValue::from_shared`,
  base64 encode/decode, and allocation. Hirsel uses 6.3% more instructions but
  20.0% fewer cycles in the repair pass. No compiler defect was reproduced.
* `metadata` now checks a two-entry valid list, a reserved `:path` entry, and
  an invalid ASCII value on every Hirsel batch. The peer parses runtime-backed
  `x-a_b.9` and `trace-bin` keys, validates `v ~` and `00 ff`, rejects the
  reserved `:path` key, and rejects `a\nb` on every batch. The three Hirsel
  lists are built before timing and passed by view. The peer's profile is led
  by `calloc`, base64 decode, and the ASCII and binary validators. Hirsel is
  183.1 cycles per batch versus tonic at 520.5, so the 1.3x profiling threshold
  does not apply.
* `timeouts` uses six prebuilt runtime strings on both sides. Each batch parses
  and encodes all six values. Hirsel's profile is the decimal parser and
  timeout formatter in the generated image. Tonic spends its samples in
  `Request::set_timeout`, header lookup, formatting, and allocation.
* `status` uses nine prebuilt status codes and a prebuilt `Hello ?` message on
  both sides. Each batch maps every code and round-trips the message. Tonic's
  profile is led by HeaderMap insertion, cloning, hashing, and allocation.
  Hirsel remains lower in both instructions and cycles.
* `negative` uses five prebuilt malformed frames, an invalid binary value, and
  one reserved metadata list on both sides. Each eight-case cycle reuses those
  inputs. Hirsel runs the wire deframer, binary decoder, and metadata checker.
  Tonic runs its Streaming refusal path and metadata parsers. Hirsel remains
  lower in both instructions and cycles.

No library repair or compiler vein was justified. The repair removes one-sided
input construction from all five changed rows, the equality laws remain green,
and the changed-row profiles show the expected codec and allocation paths.

## Changed sections

The package migration changed `hirsel/hirsel.hdata`, `hirsel.lock`, the package
archives, and `hirsel/main.hirsel` imports. The repair moved timeout, status,
binary, metadata, and negative inputs outside the timed windows, added runtime
input validation and `black_box` use to the peer, and replaced only those five
rows in `measurements.tsv`. The corpus counts changed in `peer.rs`,
`hirsel/main.hirsel`, the candidate, and `workload.json`. The corpus and answer
digests were regenerated. The two drivers now accept acknowledged `--perf-fifo`
windows, and `measurements.tsv` contains six alternating pairs for both engines
on every row.

Unchecked scope includes a quiet-governor qualified run on an idle box, a
compiler or standard-library repair, and a fresh remote full perf-suite sweep.
