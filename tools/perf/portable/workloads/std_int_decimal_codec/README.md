# Standard decimal integer codec (`std_int_decimal_codec`)

Measures pure-Hirsel `core/std/int.hirsel` decimal parsing, delimiter scanning, and formatting against pinned `rust-lexical` v1.0.6 at commit `c37664bb94219505c0007d590454337f72411f70`. Both engines use release optimization, fat LTO, one codegen unit, and x86-64-v3.

## Corpus and oracle

The peer freezes 1,048,576 u64 and i64 values with SplitMix64 seed `0x494e5431`, uniform 1..20 digit buckets, a heavy 1..8 digit telemetry tier, contiguous comma-delimited streams, and 8,192 negative cases. The check compares every parsed value, scan stop offset, formatted byte stream, and `Empty`/`Invalid`/`OutOfRange` classification. `corpus.sha256` records the input files and `oracle.sha256` records the combined oracle bytes.

Timed rows preload token slice tables and reusable output buffers. Corpus generation, oracle work, hashing, and startup are outside the timed window. Paired ABAB output records `cpu_atom=<not counted>` and `cpu_core=100%` for every counter sample.


## Paired P-core ABAB receipt

Six paired ABAB runs per row were collected on one pinned native core. The counter rows reported `cpu_core` running at `100.00%` and `cpu_atom=<not counted>` on every sample. Medians are shown as Hirsel versus lexical instructions, cycles, and kernel nanoseconds.

| Row | Hirsel insns | lexical insns | Hirsel cycles | lexical cycles | Hirsel ns | lexical ns |
|---|---:|---:|---:|---:|---:|---:|
| `parse-u64-uniform` | 139,831,126 | 42,046,973 | 63,924,123 | 22,505,348 | 137,350,118 | 71,243,068 |
| `parse-u64-zipf` | 146,685,606 | 61,048,696 | 68,698,743 | 44,323,810 | 96,931,192 | 81,831,169 |
| `parse-i64-uniform` | 147,339,051 | 47,028,675 | 68,364,865 | 28,289,247 | 108,204,239 | 63,671,054 |
| `parse-i64-zipf` | 153,400,113 | 63,962,872 | 79,012,056 | 45,169,130 | 113,838,258 | 110,242,096 |
| `scan-u64-stream` | 250,771,492 | 107,781,992 | 116,612,030 | 64,353,604 | 138,701,092 | 103,308,164 |
| `scan-i64-stream` | 259,526,816 | 110,271,700 | 106,036,778 | 54,068,144 | 105,810,014 | 64,312,582 |
| `format-u64` | 189,946,684 | 84,101,447 | 90,191,441 | 55,371,158 | 90,064,514 | 63,103,609 |
| `format-i64` | 209,593,534 | 86,710,546 | 99,137,589 | 60,668,686 | 99,227,360 | 83,088,722 |
