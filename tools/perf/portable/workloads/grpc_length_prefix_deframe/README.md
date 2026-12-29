# gRPC HTTP/2 framing and metadata codecs

This workload measures `wire.hirsel` from `hirsel-lang/grpc` at commit
`6058ae9cd7fd437a26b8e70038d71497624941d2` against tonic 0.14.5 at
`3f7caf3171393734ef19e12d010bd9c945c9e242`. The tonic peer is built offline
from the pinned checkout and is driven through its public `Streaming` and
`EncodeBody` paths with an in-memory body and a no-op waker. No network
runtime, HTTP/2 transport, process startup, or corpus generation is timed.

## Corpus

`peer generate` makes the corpus at run time from SplitMix64 seed `0x47525043`.
The four generated files are intentionally left out of Git. `corpus.sha256`
records their digests.

* `small-16k` deframes 524,288 messages of 16..256 bytes, packed back-to-back
  into 16 KiB body chunks.
* `small-frag` deframes the same stream after deterministic 3..511-byte
  fragmentation, stressing prefix assembly and incremental `feed`.
* `decode-owned` is the like-for-like ownership control. Hirsel `feed` already
  returns an owned `Bytes`, and the tonic decoder copies each `DecodeBuf` before
  hashing. The borrowed tonic decoder is represented by `small-16k` and
  `small-frag`.
* `large` deframes 8,192 messages of 4 KiB..64 KiB, one frame per body chunk.
* `frame-small` and `frame-large` encode the two message sets.
* `timeouts`, `status`, `bin` and `metadata` run 131,072 deterministic batches
  covering timeout parsing and formatting, HTTP fallback status mapping plus
  `grpc-message`, binary metadata base64, and metadata key and value checks.
* `negative` checks 256 malformed compression, size, truncation and metadata
  cases. It compares refusal booleans and never compares error text.

The peer and Hirsel outputs use SHA-256 over the complete ordered answer. Laws
in `hirsel/laws.hirsel` use hand-derived gRPC protocol vectors for empty and
boundary frames, compression refusal, UTF-8 replacement, timeout parsing and
metadata refusal.

## Equality and deliberate differences

Deframed per-message FNV digests, encoded stream bytes, parsed timeout values,
status values, decoded status messages, binary values, metadata booleans,
refusal booleans and unit counts match exactly. Tonic rounds timeout values
down to a whole unit when it formats `grpc-timeout`, while Hirsel rounds up so
a caller does not expire early. The timeout row compares the parser on common
values and checks the two encoder rules independently. Tonic's `grpc-message`
encoder escapes space and selected punctuation that the protocol permits Hirsel
to leave visible. The status row decodes each side's own encoding before
comparison.

Tonic uses the `http` header-name rules and Hirsel also refuses its explicit
reserved names. The metadata row uses a pseudo-header that both sides refuse.
Binary values are compared after each side's standard base64 decoder.

`feed` reserves a message once and copies input into an owned `Bytes`. Tonic
collects body chunks in `BytesMut`, then passes a `DecodeBuf` view to the
custom decoder. A borrowing `feed` API is a proposal only and is not part of
this workload. Tonic's `Streaming` body and trailer polling are inside the
deframe window. There is no runtime or transport I/O.

## Smoke readings

No idle i9 performance box was available for this implementation pass. Timing
is therefore smoke only and is not a qualified performance verdict. The
portable runner should perform six alternating pairs per row on a pinned
performance core when a suitable box is available.
