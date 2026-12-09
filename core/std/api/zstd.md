# Zstandard

[API overview](../API.md). [Operations and contracts](../zstd.hirsel). [Flate](flate.md).

`std.zstd` reads and writes RFC 8878 Zstandard frames.

The decoder buffers one compressed block for the reverse bitstream. It
retains entropy tables and match history across blocks in a frame. It checks
each input access against its section and verifies the frame's declared
content size and checksum.

```
pub type ZstdError = Truncated | BadMagic | ReservedBit | Corrupt | BlockOversize | Checksum | ContentSize | WindowTooLarge(u64) | TooLarge | TrailingData(u64)
pub type Error = Data(ZstdError)
pub fn zstd.dictionary(data: Bytes) -> Result[Dictionary, Error]
pub fn zstd.decode(mut out: Bytes, data: Bytes, max_output: u64, max_window: u64) -> Result[(), Error]
pub fn zstd.decode_with(d: Dictionary, mut out: Bytes, data: Bytes, max_output: u64, max_window: u64) -> Result[(), Error]
pub fn zstd.decoder(max_window: u64, max_output: u64, take dict: Option[Dictionary]) -> Decoder
pub fn zstd.decode_step(mut d: Decoder, mut out: Bytes, input: Bytes, lo: u64, hi: u64) -> Result[flate.Step, ZstdError]
pub fn zstd.checked_level(value: u8) -> Option[Level] noalloc
pub type Profile { level: Level, window_log: u8, checksum: bool }
pub type Bounded = Fit | Over
pub fn zstd.encoder(level: Level) -> Encoder
pub fn zstd.encoder_bytes(p: Profile, max_input: u64) -> u64 noalloc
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
and it reports `Done` after each frame.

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
reserve it. `encode_bounded` appends one whole frame of `input` to `out` without allocating:
Single_Segment set, the narrowest exact content size, and the checksum flag and trailer only
when the profile asks. It writes into `out`'s spare capacity and at most `limit` bytes; when
the frame would exceed either, it returns `Over` and leaves `out` at its entry length.
`reset_encoder` starts a new frame of `input_len` bytes for the push protocol. Each frame
from a reused encoder equals the one a fresh encoder writes, and a reset costs O(1): no table
is cleared. An input longer than `max_input` is `Over` for `encode_bounded`, and fails
`reset_encoder`.

- **Authority.** None.
- **Charging.** A streaming `decoder` admits its window (at most `min(max_window, max_output)`)
  and its tables up front; one-shot `decode` and `decode_with` size their history and block
  buffers from each parsed frame header within those caps. `encoder` admits its level's
  sliding window, hash/chain tables and per-block scratch up front
  (about 1.0 MiB at level 1, 1.7 MiB at level 3, 3.7 MiB at level 9, and 8.2 MiB at level 19).
  `try_encoder` admits exactly `encoder_bytes`, sized to `max_input` (109 KiB for Store's
  profile at 4 KiB). Both are under the current limit. Whole-buffer outputs grow by GROWTH
  and are refunded on failure. The step operations and `encode_bounded` admit nothing; the
  caller sizes `out`.
- **Failures.** A refused allocation raises `Capacity`. A decoder that reports a
  data error returns that error on every later call, and keeps its admitted buffers.
- **Replay.** These operations pass no replay point and are recomputed on replay.
