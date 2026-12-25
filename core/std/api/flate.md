# Flate, zlib and gzip

[API overview](../API.md). [Operations and contracts](../flate.hirsel). [CRC-32](crc32.md).
[Zstandard](zstd.md).

`std.flate` is DEFLATE (RFC 1951) in three framings, `pub type Format = Raw | Zlib | Gzip`,
for zlib (RFC 1950) and gzip (RFC 1952). Go splits these into `compress/flate`,
`compress/zlib` and `compress/gzip`. Here one module and one `Format` serve all three,
because they share every block and differ only in header and trailer.

The decoder uses a 32 KiB history ring, with a bit reservoir that retains a
partial symbol across input calls. The same engine serves whole buffers and
push calls. Gzip header fields and header CRCs are included in the framing checks.

## Whole buffers

```
pub type FlateError = Truncated | Corrupt(u64) | Header | Checksum | TooLarge | TrailingData(u64)
pub type Error = Data(FlateError)
pub fn flate.checked_level(value: u8) -> Option[Level] noalloc
pub fn flate.decode(mut out: Bytes, format: Format, data: Bytes, max_output: u64) -> Result[(), Error]
pub fn flate.encode(mut out: Bytes, format: Format, data: Bytes, level: Level)
```

Both append to `out`. `decode` reads exactly one stream: one gzip member, one zlib stream, or one raw stream up
to its final block. `max_output` bounds the decoded size, and passing it gives `TooLarge`. Any error leaves `out`
at its entry length.
That bound is the defence against decompression bombs, and a caller states it. Bytes after
the stream give `TrailingData(offset)`, where Go would ignore them. A gzip file of several
members is decoded one member at a time with the streaming decoder. `Corrupt(offset)`
gives the input offset of the bad unit. `Checksum` is a CRC-32 (gzip) or Adler-32 (zlib)
mismatch, and `Header` is an invalid header or reserved flag.

`checked_level` accepts 0 through 9 and returns `None` for every other value.
`encode`, `encoder`, `compact_encoder` and `reset` take the opaque `Level`, so a
refused level cannot start a stream, drop an active stream, or touch the output.
Level 0 writes stored blocks, 1 is the
fastest, 6 is the usual default, and 9 is the smallest, as in zlib and Go. A gzip header has
no name, comment or modification time (MTIME 0) and OS 255, so the output depends only on
`data` and `level`. The contract is that `decode` appends `data`. The exact bytes are this
implementation's and may change between releases. They are not a format to compare
against.

## Streaming

```
pub type Stop = NeedInput | NeedOutput | Done
pub type Step { consumed: u64, produced: u64, stop: Stop }
pub fn flate.decoder(format: Format) -> Decoder
pub fn flate.decode_step(mut d: Decoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> Result[Step, FlateError]
pub fn flate.encoder(format: Format, level: Level) -> Encoder
pub fn flate.compact_encoder(format: Format, level: Level) -> Encoder
pub fn flate.reset(mut e: Encoder, format: Format, requested: Level)
pub fn flate.encode_step(mut e: Encoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> Step
pub fn flate.finish_step(mut e: Encoder, mut out: Bytes) -> Step
```

The streaming operations are push-style, like zlib's `inflate`/`deflate` and Rust
`flate2`'s `Decompress::decompress`. Each call consumes from `input[lo, hi)` and appends at
most the spare capacity of `out`, so the caller owns every buffer and chooses its sizes. The
spare capacity is the step's window, the one exception to the
[output-buffer limits rule](../API.md#output-buffers). `stop` says why the call returned:

- `NeedInput`: `input[lo + consumed, hi)` is spent. A decoder keeps its partial unit and
  resumes when the caller supplies the bytes that follow.
- `NeedOutput`: `out` is full. The caller makes room and calls again, with or without new
  input. A step offered no spare room leaves `out` unchanged.
- `Done`: the stream ended. After that, `decode_step` consumes nothing, and the caller reads
  `lo + consumed` to find what follows (the next gzip member, a protocol frame).
  `finish_step` returns `Done` once the final block and trailer are written, and
  `NeedOutput` until then.

`reset` starts another stream on an encoder and keeps its buffers, so a caller that writes
many short streams makes one encoder and resets it for each. Reset drops any unfinished
stream, and the new stream's bytes are those of a fresh encoder of the same kind with the
same format and level, so no match reaches back into an earlier stream.

Matches reach back across block boundaries over a sliding history: 32 KiB for `encoder`,
and 4 KiB with smaller match tables for `compact_encoder`, which serves callers with a
smaller byte grant. Both write the same stream formats, use the same step operations,
and give the same bytes however the input and output are split across steps.

Above level 0, a block ends at 16,384 literals or 8,192 matches for `encoder` and at 2,048
or 512 for `compact_encoder`, so repetitive input makes blocks of up to about 2 MiB or
132 KiB. Each is written as stored bytes, fixed codes or dynamic codes, whichever is
smallest. At level 0 every block is stored and holds up to 16 KiB or 1 KiB. A block's bytes
reach `out` when it closes, so before then a step writes only the gzip or zlib header.
From level 5 up, `compact_encoder` gives the same bytes at every level: a deeper search of
4 KiB gains less than it costs.

No block is longer than its stored form, its input plus 5 bytes. Every block but the last
covers at least 16,384 input bytes for `encoder` and, above level 0, 1,536 for
`compact_encoder`, 1,024 at level 0. So a stream of n bytes is at most
n + 5 × (n / 16,384 + 1) or n + 5 × (n / 1,024 + 1) bytes, plus 18 bytes of gzip or 6 of
zlib framing.

A caller branches on `stop`, never on `consumed` or `produced` being zero: a step can
consume header bytes and still need output room, and a full `out` is not the end of input.

- **Authority.** None. Compression is pure computation over bytes the caller holds.
- **Charging.** `decoder` admits its 32 KiB window plus its code tables, and `encoder` its
  input window and, above level 0, its history, hash chains, literal and match buffers and code tables
  (16,384 B at level 0 and 266,752 B above it). The compact encoder charges 1,024 B at
  level 0 and 27,016 B above level 0. Both constructors
  are under the current limit, and the state is refunded when it is dropped. The step
  operations admit nothing. `reset` admits nothing, except that an encoder made at level 0
  admits the chains, buffers and tables on its first reset to a higher level. The whole-buffer operations admit their state and their
  output, which grows by GROWTH, and on failure they clean and refund it.
  Steps are O(input + output).
- **Failures.** A refused allocation raises `Capacity`. A decoder that reports a
  data error returns that error on every later call.
- **Replay.** These operations pass no replay point. A replay recomputes them from the
  bytes that reached the run.
