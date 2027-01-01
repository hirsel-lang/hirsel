# Zstandard

[API overview](../API.md). [Operations and contracts](../zstd.hirsel). [Flate](flate.md).

`std.zstd` reads and writes RFC 8878 Zstandard frames.

The decoder buffers one compressed block for the reverse bitstream. It
retains entropy tables and match history across blocks in a frame. It checks
each input access against its section and verifies the frame's declared
content size and checksum. In addition to the 11-bit Huffman codes in
[RFC 8878 §4.2.1](https://www.rfc-editor.org/rfc/rfc8878.html#section-4.2.1),
the decoder accepts libzstd's 12-bit trees. A zero-length FSE weight
description, a weight above 12 or a tree deeper than 12 bits gives `Corrupt`.

```
pub type ZstdError = Truncated | BadMagic | ReservedBit | Corrupt | BlockOversize | Checksum | ContentSize | WindowTooLarge(u64) | TooLarge | TrailingData(u64)
pub type Error = Data(ZstdError)
pub fn zstd.dictionary(data: Bytes) -> Result[Dictionary, Error]
pub fn zstd.decode(mut out: Bytes, data: Bytes, max_output: u64, max_window: u64) -> Result[(), Error]
pub fn zstd.decode_with(d: Dictionary, mut out: Bytes, data: Bytes, max_output: u64, max_window: u64) -> Result[(), Error]
pub fn zstd.decoder(max_window: u64, max_output: u64, take dict: Option[Dictionary]) -> Decoder
pub fn zstd.decode_step(mut d: Decoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> Result[flate.Step, ZstdError] noalloc
pub fn zstd.decoder_bytes(window_log: u8, max_output: u64, max_input: u64) -> u64 noalloc
pub fn zstd.try_decoder(window_log: u8, max_output: u64, max_input: u64) -> Result[Decoder, Capacity]
pub fn zstd.reset_decoder(mut d: Decoder, max_output: u64) noalloc
pub fn zstd.decode_frame(mut d: Decoder, mut out: Bytes, data: Bytes) -> Result[(), Error] noalloc
pub type FrameHeader { window: u64, content_size: Option[u64], single_segment: bool, checksum: bool, dictionary_id: Option[u64], header_len: u64 }
pub fn zstd.inspect_header(data: Bytes) -> Result[FrameHeader, ZstdError] noalloc
pub type FrameInfo { window: u64, content_size: Option[u64], single_segment: bool, checksum: bool, dictionary_id: Option[u64], frame_len: u64 }
pub fn zstd.frame_info(data: Bytes) -> Result[FrameInfo, Error] noalloc
pub fn zstd.checked_level(value: u8) -> Option[Level] noalloc
pub type Profile { level: Level, window_log: u8, checksum: bool }
pub type Bounded = Fit | Over
pub fn zstd.encoder(level: Level) -> Encoder
pub fn zstd.encoder_bytes(p: Profile, max_input: u64) -> u64 noalloc
pub fn zstd.encode_bound(p: Profile, input_len: u64) -> Option[u64] noalloc
pub fn zstd.try_encoder(p: Profile, max_input: u64) -> Result[Encoder, Capacity]
pub fn zstd.reset_encoder(mut e: Encoder, input_len: u64) noalloc
pub fn zstd.encode_bounded(mut e: Encoder, mut out: Bytes, input: Bytes, limit: u64) -> Bounded noalloc
pub fn zstd.encode_step(mut e: Encoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> flate.Step noalloc
pub fn zstd.finish_step(mut e: Encoder, mut out: Bytes) -> flate.Step noalloc
pub fn zstd.encode(mut out: Bytes, data: Bytes, level: Level)
```

**Decoding.** `decode` appends to `out` and reads one or more concatenated frames, and skips skippable frames,
as `zstd -d` does. `max_output` bounds the total output (`TooLarge`). Any error leaves `out` at its entry length. `max_window` bounds
the window a frame may demand (`WindowTooLarge(asked)`), because the window is memory the
decoder must hold. RFC 8878 recommends that decoders support 8 MiB, which suits
`max_window`. A frame whose header states a content size must produce exactly that many
bytes (`ContentSize`). A frame with a checksum must match the low 32 bits of its XXH64
(`Checksum`). XXH64 is private to this module. Bytes that are not a frame give
`TrailingData(offset)`. `Dictionary` is a validated dictionary or raw-content prefix,
reused across frames. A frame that names a dictionary ID must match it, while a frame that
omits the ID may still use the supplied dictionary. `decoder` constructs a streaming decoder
bounded by `max_window` and `max_output`, with an optional owned `Dictionary`. `decode_step`
is `flate.decode_step`'s push protocol, with the same [`Step` and stop reasons](flate.md#streaming),
and it reports `Done` after each frame. A block larger than the decoder's block buffer is
`TooLarge`, whatever the chunking of the input.

**Streaming admission.** `inspect_header` reads at most 18 bytes from the start of
an ordinary frame. A matching but incomplete prefix gives `Truncated`. Retain the
prefix and append more bytes unless already at EOF. Any mismatching magic byte
gives `BadMagic`, including for skippable frames. The reserved descriptor bit
gives `ReservedBit`. On success, `header_len` includes the magic. The window is in
bytes, `content_size` is absent for an unknown size, and `dictionary_id` distinguishes
an absent field from an encoded zero. The caller applies its own limits to these
fields. Inspection ignores all bytes following the header.

For a strict single-frame stream, check the header against the caller's profile
before decoding. Check the window in bytes, including the implicit window of a
single segment. Reject a missing checksum if required. If the profile forbids
dictionaries, use a decoder without one and reject any dictionary field, even
`Some(0)`. If the profile requires a declared size, check it against the output
limit and pass it to `reset_decoder`.

Feed the retained prefix from byte zero to `decode_step` exactly once. Count
bytes read, consumed and produced separately. Enforce the cumulative wire limit
on both reads and consumption. Resume at the first unconsumed byte. On
`NeedOutput`, supply fresh output space and the unconsumed input, even if
empty. `NeedInput` at EOF means truncation.

At `Done`, require equal read and consumed counts. Check the exact output count
when known. Probe the underlying source for EOF even at the wire limit.
Reject any further byte, including a second frame. Discard staged output on
any failure, including a late checksum or read error. The general `decode_step`
protocol accepts skippable frames and can continue from one frame to the next.

**Reusable decoders.** `try_decoder` builds a decoder for frames whose window is at most
`2^window_log` (log clamped to 10 through 30) and whose content is at most
`max_output` bytes. `max_input` limits the entire input to `decode_frame`.
For `decode_step` it sizes the payload buffer that bounds each block's wire
payload. `decoder_bytes` is the exact charge for the history ring, block buffers,
header and tables. Store's cold pages decode within
`decoder_bytes(17, 131072, 117964)` (509 KiB).
`decode_frame` decodes `data` as exactly one frame into `out`'s spare
capacity without allocating. A skippable frame is `BadMagic`, bytes after the frame are
`TrailingData(offset)`, and content past `max_output` or the spare capacity is `TooLarge`.
Existing bytes in `out` cannot supply a match. A match can use the current frame or
its dictionary. When a sequence can repeat its own literals, the decoder can append
them and expand the match by copying from the bytes it has already written.
Any error, including a bad checksum after a complete block, restores the entry length.
`reset_decoder` clears a fault and any partial frame and bounds the next frames by
`max_output`, at most the bound the decoder was built for. A reset decoder decodes as a
fresh one does. `frame_info` reads the frame at the start of `data` without decoding it:
its window, content size, Single_Segment and checksum flags, Dictionary_ID field (`Some`
when present, even as 0), and `frame_len`, its length on the wire, found by walking the
block headers. A caller admits a frame from these fields before decoding it.

**Encoding.** `checked_level` accepts 1 through 19 and returns `None` for every
other value. Both `encoder` and `encode` take the opaque `Level`, so a refused
level cannot start a stream or touch the output.
`encoder`, `encode_step` and `finish_step` mirror `std.flate`'s streaming
push protocol (reusing `flate.Step` and `flate.Stop`), compressing blocks with LZ77 bounded
hash chains, repeat offsets, Huffman-coded literals (with treeless reuse across blocks), and
FSE-coded sequences (predefined, RLE, compressed, or repeat mode per block). `encode` is the
one-shot form built on the same streaming encoder, writing one frame at `level` 1 to 19 with
the content size and an XXH64 checksum, and no dictionary. Its contract is that `decode`
appends `data` and that `zstd -d` accepts the frame. Levels 1 through 19 select increasing
window log, hash log, chain depth, search length and target length.

**Reusable encoders.** `try_encoder` builds an encoder for frames of at most `max_input`
bytes under a `Profile`: its level, a window log (clamped to 10 through 30) and whether
frames carry the XXH64 checksum. Store's profile is `{level 1, window_log 17, checksum
false}`. `encoder_bytes` is the exact byte charge `try_encoder` admits, so a caller can
reserve it. [`encode_bound`](zstd_encode.md#output-bound) gives the maximum appended frame
size for a given input length, or `None` on overflow. `encode_bounded` appends one whole
frame of `input` to `out` without allocating, with Single_Segment set when the input fits
the window, the narrowest exact content size, and the checksum flag and trailer only
when the profile asks. It writes into `out`'s spare capacity and at most `limit` bytes; when
the frame would exceed either, it returns `Over` and leaves `out` at its entry length.
`reset_encoder` starts a new frame of `input_len` bytes for the push protocol. Each frame
from a reused encoder equals the one a fresh encoder writes. Reset normally costs O(1).
It clears the position tables when the next frame would exceed their position range.
An input longer than `max_input` is `Over` for `encode_bounded`, and fails
`reset_encoder`.

- **Authority.** None.
- **Charging.** A streaming `decoder` admits its window (at most `min(max_window, max_output)`)
  and its tables up front; one-shot `decode` and `decode_with` size their history and block
  buffers from each parsed frame header within those caps. `try_decoder` admits exactly
  `decoder_bytes`. `encoder` admits its level's
  sliding window, hash/chain tables and per-block scratch up front
  (about 1.0 MiB at level 1, 1.7 MiB at level 3, 3.5 MiB at level 9, and 8.0 MiB at level 19).
  `try_encoder` admits exactly `encoder_bytes`, sized to `max_input`. Store's profile charges
  110,200 bytes at 4 KiB and 956,704 bytes at 128 KiB. Whole-buffer outputs grow by GROWTH
  and are refunded on failure. The step operations, `decode_frame`, `frame_info` and
  `encode_bounded` admit nothing; the caller sizes `out`.
- **Failures.** A refused allocation raises `Capacity`. A decoder that reports a
  data error returns that error on every later `decode_step` until `reset_decoder`, and
  keeps its admitted buffers. `decode_frame` starts every call from a clean state.
- **Replay.** These operations pass no replay point and are recomputed on replay.
