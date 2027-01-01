# Standard decimal integer codec (`std_int_decimal_codec`)

Measures pure-Hirsel `core/std/int.hirsel` decimal parsing, delimiter scanning, and formatting against pinned `rust-lexical` v1.0.6 at commit `c37664bb94219505c0007d590454337f72411f70`. Both engines use release optimization, fat LTO, one codegen unit, and x86-64-v3.

## Corpus and oracle

The peer freezes 1,048,576 u64 and i64 values with SplitMix64 seed `0x494e5431`, uniform 1..20 digit buckets, a heavy 1..8 digit telemetry tier, contiguous comma-delimited streams, and 8,192 negative cases. The check compares every parsed value, scan stop offset, formatted byte stream, and `Empty`/`Invalid`/`OutOfRange` classification. Setup verifies the inputs against `corpus.sha256` and the peer outputs against `answers.sha256`. It compares all seven output files byte for byte with Hirsel.

The `parse-*` rows parse each token in place with `std.int.parse_decimal_span`, as the peer parses byte slices. Neither engine validates UTF-8. The check also compares `parse_uint` and `parse_int` on the same tokens, including the negative cases.

Both engines parse slices of the packed input and reserve the output buffer before timing. Each invocation hashes its actual output after the timed window. The runner checks each digest against the manifest and the other engine. Corpus generation, validation, hashing, and startup are outside the timed window. Paired ABAB output records `cpu_atom=<not counted>` and `cpu_core=100%` for every counter sample.


Epoch 3 formats directly into the reserved sink with `std.int.push_u64` and `std.int.push_i64`. Parse and scan rows append each result once with `list.put_word_le`. The stream counters are per parsed integer, using the same 1,048,576-value denominator as before.

## Historical P-core receipt (epoch 1)

These earlier measurements predate the packed Rust input slices, equal output reservation, and verification of each timed Rust output. Use epoch 3 for current comparisons.

Six paired ABAB runs per row were collected on one pinned native core. The counter rows reported `cpu_core` running at `100.00%` and `cpu_atom=<not counted>` on every sample. The host was shared, so compare cycles and nanoseconds only within a pair. Medians are shown as Hirsel versus lexical instructions, cycles, and kernel nanoseconds.

| Row | Hirsel insns | lexical insns | Hirsel cycles | lexical cycles | Hirsel ns | lexical ns |
|---|---:|---:|---:|---:|---:|---:|
| `parse-u64-uniform` | 96,471,863 | 41,949,242 | 30,353,002 | 16,205,969 | 9,790,467 | 6,126,099 |
| `parse-u64-zipf` | 96,559,010 | 60,949,764 | 39,846,756 | 31,137,742 | 13,210,822 | 13,973,315 |
| `parse-i64-uniform` | 103,812,042 | 46,929,189 | 21,600,539 | 11,095,121 | 7,728,621 | 5,120,228 |
| `parse-i64-zipf` | 103,688,407 | 63,863,364 | 37,124,768 | 24,770,478 | 13,522,937 | 9,174,787 |
| `scan-u64-stream` | 137,016,495 | 107,682,499 | 37,223,430 | 46,720,640 | 14,072,673 | 17,097,171 |
| `scan-i64-stream` | 154,685,540 | 110,172,777 | 50,381,128 | 44,467,196 | 20,766,652 | 16,716,494 |
| `format-u64` | 173,539,775 | 84,003,713 | 64,354,301 | 40,153,098 | 27,504,647 | 18,039,046 |
| `format-i64` | 193,744,715 | 85,688,814 | 69,059,960 | 45,858,369 | 24,061,116 | 20,625,425 |
