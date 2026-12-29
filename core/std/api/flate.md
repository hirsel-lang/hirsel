# Flate, zlib and gzip

[API overview](../API.md). [Operations and contracts](../flate.hirsel). [CRC-32](crc32.md).
[Zstandard](zstd.md).

`std.flate` is DEFLATE (RFC 1951) in three framings, `pub type Format = Raw | Zlib | Gzip`,
for zlib (RFC 1950) and gzip (RFC 1952). Go splits these into `compress/flate`,
`compress/zlib` and `compress/gzip`. Here one module and one `Format` serve all three,
because they share every block and differ only in header and trailer.

Streaming calls keep a 32 KiB history ring and a bit reservoir for partial symbols.
Whole-buffer calls read history directly from the bytes appended to the output.
Both check gzip header fields and header CRCs.

## Whole buffers

```
pub type FlateError = Truncated | Corrupt(u64) | Header | Checksum | TooLarge | TrailingData(u64)
pub type Error = Data(FlateError)
pub fn flate.checked_level(value: u8) -> Option[Level] noalloc
pub fn flate.huffman_only() -> Level noalloc
pub fn flate.decode(mut out: Bytes, format: Format, data: Bytes, max_output: u64) -> Result[(), Error]
pub fn flate.decode_with(mut d: Decoder, mut out: Bytes, format: Format, data: Bytes, max_output: u64) -> Result[(), Error]
pub fn flate.encode(mut out: Bytes, format: Format, data: Bytes, level: Level)
```

All three operations append to `out`. Both decoders read exactly one gzip member,
one zlib stream or one raw stream up to its final block. `max_output` bounds the
number of bytes appended. Exceeding it gives `TooLarge`, and incomplete input gives
`Truncated`. Any error leaves `out` at its entry length. Bytes after
the stream give `TrailingData(offset)`, where Go would ignore them. A gzip file of several
members is decoded one member at a time with the streaming decoder. `Corrupt(offset)`
gives the input offset of the bad unit. `Checksum` is a CRC-32 (gzip) or Adler-32 (zlib)
mismatch, and `Header` is an invalid header or reserved flag.

For many small members, create one `decoder` and call `decode_with` for each member.
It resets the decoder to the requested format on entry, even after an error.
Only growing `out` can allocate. On success a subsequent `decode_step` reports
`Done` and consumes nothing until the next reset.

`checked_level` accepts 0 through 9 and returns `None` for every other value.
`encode`, `encoder`, `compact_encoder` and `reset` take the opaque `Level`, so a
refused level cannot start a stream, drop an active stream, or touch the output.
Level 0 writes stored blocks. Levels 1 through 9 search for matches, with 1 favouring
speed, 6 the usual default and 9 searching most thoroughly.

`flate.huffman_only()` skips match search. Use it for data with uneven byte frequencies
and few repeated strings, such as a column of small integers. Each block uses the
smallest of dynamic Huffman codes, fixed codes and stored bytes. Coded blocks contain
only literals and the end-of-block symbol. The zlib header has FLEVEL 0.

A gzip header has no name, comment or modification time (MTIME 0) and OS 255, so the
output depends only on `data` and `level`. The contract is that `decode` appends `data`.
The exact bytes may change between releases.

## Streaming

```
pub type Stop = NeedInput | NeedOutput | Done
pub type Step { consumed: u64, produced: u64, stop: Stop }
pub fn flate.decoder(format: Format) -> Decoder
pub fn flate.reset_decoder(mut d: Decoder, format: Format) noalloc
pub fn flate.decode_step(mut d: Decoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> Result[Step, FlateError]
pub fn flate.decode_step_bounded(mut d: Decoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64, max: u64) -> Result[Step, FlateError]
pub fn flate.next_member(mut d: Decoder) noalloc
pub fn flate.encoder(format: Format, level: Level) -> Encoder
pub fn flate.compact_encoder(format: Format, level: Level) -> Encoder
pub fn flate.reset(mut e: Encoder, format: Format, requested: Level)
pub fn flate.encode_step(mut e: Encoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> Step
pub fn flate.flush_step(mut e: Encoder, mut out: Bytes) -> Step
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
  `NeedOutput` until then. `flush_step` returns `Done` once everything taken so far is
  written.

`decode_step_bounded` also limits the bytes appended in that call to `max`.
If another byte is needed at that limit, it returns `TooLarge`.

`reset_decoder` discards any partial stream and error, then starts a stream in
the requested format. It keeps the window and Huffman tables without allocating.
Matches can only refer to bytes decoded in the new stream. `next_member` resets
to the same format after `Done` and otherwise does nothing.

`reset` starts another stream on an encoder and keeps its buffers, so a caller that writes
many short streams makes one encoder and resets it for each. Reset drops any unfinished
stream, and the new stream's bytes are those of a fresh encoder of the same kind with the
same format and level, so no match reaches back into an earlier stream.

Matches reach back across block boundaries over a sliding history: 32 KiB for `encoder`,
and 4 KiB with smaller match tables for `compact_encoder`, which serves callers with a
smaller byte grant. Both write the same stream formats, use the same step operations,
and give the same bytes however the input and output are split across steps.

At levels 1 through 9, a block ends at 16,384 literals or 8,192 matches for `encoder` and at 2,048
or 512 for `compact_encoder`, so repetitive input makes blocks of up to about 2 MiB or
132 KiB. Each is written as stored bytes, fixed codes or dynamic codes, whichever is
smallest. At level 0 every block is stored and holds up to 16 KiB or 1 KiB. A block's bytes
reach `out` when it closes, so before then a step writes only the gzip or zlib header.
Huffman-only blocks hold up to 16,384 literals for `encoder` and 2,048 for `compact_encoder`.
From level 5 up, `compact_encoder` gives the same bytes at every level: a deeper search of
4 KiB gains less than it costs.

No block is longer than its stored form, its input plus 5 bytes. Every block but the last
covers at least 16,384 input bytes for `encoder` and, above level 0, 1,536 for
`compact_encoder`, 1,024 at level 0. So a stream of n bytes is at most
n + 5 × (n / 16,384 + 1) or n + 5 × (n / 1,024 + 1) bytes, plus 18 bytes of gzip or 6 of
zlib framing. Each flush may add 10 bytes more.

A caller branches on `stop`, never on `consumed` or `produced` being zero: a step can
consume header bytes and still need output room, and a full `out` is not the end of input.

### Flushing

`flush_step` writes out all input taken so far and leaves the stream open. It closes the open
block, then writes an empty stored block that is not final (RFC 1951, section 3.2.3), so the
output ends on a byte boundary, as after zlib's `Z_SYNC_FLUSH`. A decoder given those bytes
returns all of the input. The caller repeats it until it returns `Done`, and then goes on with
`encode_step`, `flush_step` or `finish_step`. A flush without new input since the last one writes
nothing. Later matches may still reach back across a flush. Frequent flushes cost size, since
each ends a block early. On an encoder whose `finish_step` has begun, it is `finish_step`.

### Joining parts

```
pub fn flate.adler32(sum: u32, input: Bytes, lo: u64, hi: u64) -> u32
pub fn flate.adler32_combine(first: u32, second: u32, second_len: u64) -> u32
```

Parts compressed apart, for example on several cores, join into one stream:

1. Cut the data into parts. Compress each with its own `Raw` encoder, new or `reset`. Call
   `encode_step` over the part, then `flush_step` until `Done`, and for the last part
   `finish_step` until `Done` instead. Only the last part may be finished, since that marks its
   last block final and a decoder stops there.
2. Append the compressed parts in order, with nothing between them. That is a valid `Raw`
   stream of the whole data. An empty part other than the last is fine too.
3. For zlib, put the two bytes `78 01` in front and the Adler-32 of the whole data behind, most
   significant byte first (`list.put_word_be`). For gzip, put the ten bytes
   `1f 8b 08 00 00 00 00 00 00 ff` in front and the CRC-32 of the whole data and then its length
   modulo 2^32 behind, both `u32` and least significant byte first (`list.put_word_le`).

The checksum of the whole comes from the parts' own: `adler32(1, part, 0, len)` for each, folded
from the left with `sum = adler32_combine(sum, part_sum, part_len)` from `sum = 1`, or
`crc32.hash` and [`crc32.combine`](crc32.md) from `sum = 0`. The length is always the uncompressed
length of the part on the right. A part starts with an empty history, so smaller parts
compress less well.

- **Authority.** None. Compression is pure computation over bytes the caller holds.
- **Charging.** `decoder` admits its 32 KiB window plus its code tables. At level 0,
  `encoder` and `compact_encoder` need only their input windows (16,384 B and 1,024 B).
  Huffman-only encoders use the literal buffer as the window and need at most 21,504 B
  and 6,656 B respectively. Levels 1 through 9 also use history, hash chains and match
  buffers, for totals of 266,752 B and 27,016 B. The step operations admit nothing.
  `reset` allocates code tables on first use of compression and match storage on first
  use of a matching level. `decode` allocates tables only for dynamic blocks.
  Whole-buffer output grows by GROWTH. A reusable decoder keeps its buffers
  through errors and refunds them when dropped.
  Steps are O(input + output).
- **Failures.** A refused allocation raises `Capacity`. A decoder that reports a
  data error returns it on later steps until `reset_decoder` or `decode_with`.
- **Replay.** These operations pass no replay point. A replay recomputes them from the
  bytes that reached the run.
