# Fixed-width gateway records

The [parse specification](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/specs/exchange.md#parse-n)
defines a 24-byte little-endian record. This row generates one million records,
corrupts the prescribed fields and checksums, and validates every record. It
counts accepted new and cancel messages separately and folds all seven fields
of each accepted message into a 64-bit checksum.

Unlike the HTTP and RESP rows, this exercises fixed-stride byte loads and stores
and a 20-byte FNV-1a loop on both encode and decode. The Hirsel implementation
uses checked `list.word_le` and `list.set_word_le`. The C++ driver uses
raw pointers into the buffer. The [safe Rust control](peer.rs) uses
24-byte chunks and checked slices. It adapts the parser and generator from
[upstream Rust](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/rust/src/main_safe.rs)
under the [MIT license](LICENSE).

[Shared setup](../../tradebench.mk) checks all three executables at 1, 1,000 and
1,000,000 messages. The first is a single valid cancel. The other answers
come from the [upstream reference](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/reference/expected_exchange.json)
at the MIT-licensed revision linked above. Every measured sample is checked
against the full answer, including the work count. The [laws](hirsel/laws.hirsel)
also reject invalid fields with correctly recomputed checksums.

Epoch 2 measures the whole process, including allocation, generation, parsing,
reporting and exit. It uses the portable runner's five samples and single warmup
on a pinned CPU. The internal `kernel_ns` value is diagnostic. Compare equivalent
local runs, since the upstream sample counts and machine differ.
