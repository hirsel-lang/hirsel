# Fixed-width gateway parse benchmark

This workload adapts the `parse` kernel from `modern-systems-benchmark` at
pinned revision `5edbfc33b3a870807c45bbb24de893d303fda365` (MIT). It generates
24-byte little-endian gateway records, validates a strict FNV-1a32 checksum and
field ranges, and folds accepted new/cancel records into a u64 checksum.

The row is separate from `tradebench-atomic`. Existing HTTP, RESP, archive,
length-prefixed, and CRC rows exercise related byte handling, while this fixed
record adds unaligned little-endian loads, a 20-byte checksum loop, sparse
corruption rejection, and deterministic accepted/new/cancel accounting.

`fnv.hirsel` is a small reusable fixed-wire helper for little-endian u32 loads,
stores, and FNV-1a32 folding. The C++ peer is an independent implementation.
Setup and laws compare exact JSON fields and work counts before timing. No
upstream implementation is run.
