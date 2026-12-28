# std-float-parse

Compares Hirsel's `std.float.parse64` and `std.float.parse32` exact IEEE-754 decimal-to-binary parsers (`short_decimal`, Clinger fast path, 128-bit Eisel-Lemire, and 768-digit stack big-decimal fallback) against `fast_float` 9.0.2 (`fastfloat/fast_float@59cafef0c72a1d341484d89675eb97ef39efb370`, compiled with `c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17`) using `fast_float::from_chars_advanced` with `chars_format::json`, full-slice consumption (`ptr == last`), and matched overflow-to-infinity (`OutOfRange`) vs underflow-to-zero (`Ok`) classification.

## Corpus

4,000,000 frozen ASCII decimal tokens generated deterministically from SplitMix64 seed `0x464c5431` across four profiles, plus 525 overflow and malformed negative tokens:

| Row | Corpus | Tokens (per pass) | Passes | Focus |
|---|---|---:|---:|---|
| `parse64-short` | `short.txt` (9.53 MB) | 1,000,000 | 8 | Short JSON telemetry/coordinates (1–12 digits hitting `short_decimal`/Clinger) |
| `parse64-full64` | `full64.txt` (22.01 MB) | 1,000,000 | 6 | Full-precision scientific `f64` decimals (15–17 digits hitting 128-bit Eisel-Lemire) |
| `parse64-extreme` | `extreme.txt` (44.43 MB) | 1,000,000 | 2 | Subnormals, extreme exponents, and 20–768-digit halfway boundary decimals (big-decimal fallback) |
| `parse32-short` | `short.txt` (9.53 MB) | 1,000,000 | 10 | Short `f32` decimals via `parse32` |
| `parse32-mixed32` | `mixed32.txt` (14.09 MB) | 1,000,000 | 5 | Mixed `f32` normals, scientific decimals, subnormals, and halfway inputs via `parse32` |

## Oracle and Timing

- Both engines preload contiguous ASCII byte buffers and token-span offsets, preallocate equal output `u64`/`u32` bit arrays, and time only the zero-allocation parse loop writing every parsed IEEE-754 bit pattern inside the `perf_window` gate on one pinned P-core (`x86-64-v3`).
- `make check` verifies pinned `fast_float.sha256`, `corpus.sha256`, `answers.txt`, bit-for-bit `cmp` equality of all 5 raw little-endian IEEE-754 bit arrays (`4,000,000` valid tokens including `-0.0` and subnormals), and identical classification (`Ok(bits)` / `OutOfRange` / `Invalid`) across all 525 negative tokens (`negative.txt`).
