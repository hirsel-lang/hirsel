# zstd_encode

Package-private RFC 8878 Zstandard encoder implementation used by [zstd](zstd.md).
This module exports no public operations.

## Output bound

`zstd.encode_bound(p, input_len)` computes the exact size of a pledged RFC 8878
frame with all blocks stored raw. It allocates nothing and returns `None` if
the size exceeds `u64`. For an encoder built with `p` and `max_input >= input_len`,
that many spare bytes in `out` and the same `limit` suffice for `encode_bounded`.
Compressed and run-length blocks can reduce the actual size.

The frame includes four magic bytes, one descriptor, the narrowest content
size field (1, 2, 4 or 8 bytes), and a window descriptor only when the input
exceeds the window. The window log is clamped to 10 through 30. Each block
holds up to the smaller of the window and 128 KiB and adds a three-byte
header. An empty frame has one empty block. An exact multiple ends with a
full block. The optional checksum adds four bytes.
