# `encodings_base58_codec`

Base58 encoding, decoding, and malformed-input refusal for `hirsel.ai/encodings` (`base58.hirsel`) against two Rust reference crates compiled for the same `x86-64-v3` target (`rustc 1.99.1`, `-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`):

- **`bs58` 0.5.1** (`Nullus157/bs58-rs`, commit `7d3c9282d2595612e5474df93dd0e017db9b684f`, `std` + `alloc`): general-purpose Bitcoin & Flickr variable-length codec (allocating `into_string` / `into_vec` and caller-buffer `onto` control rows).
- **`five8` 1.0.0** (`firedancer-io/five8`, commit `311279fb81461df36e730458a0463a6a322042d7`, `five8` + `five8_core`): fixed-width 32-byte and 64-byte Bitcoin-only SIMD/scalar codec writing directly into caller stack buffers (`encode_32`, `decode_32`, `encode_64`, `decode_64`).

## Corpus and Oracle

The deterministic corpus (`SplitMix64` seed `0x42353831`, verified by [`corpus.sha256`](corpus.sha256)) preloads:

1. **Short cryptographic payloads (262,144 items):**
   - `short20.bin` / `short20.b58`: 65,536 × 20 B payloads (Bitcoin addresses) with 0..6 leading zero bytes.
   - `short32.bin` / `short32.b58`: 131,072 × 32 B payloads (Ed25519 keys / SHA-256 digests) with 0..6 leading zero bytes.
   - `short64.bin` / `short64.b58`: 65,536 × 64 B payloads (Ed25519 signatures) with 0..6 leading zero bytes.
2. **Medium-to-large multi-limb payloads (`large.bin` / `large.b58`):** 16,384 payloads spanning 128 B..2 KiB (11,832,867 raw bytes) mixing Bitcoin and Flickr alphabets, stressing both `encode_small`/`decode_small` (<=160 B / <=240 digits) and `encode_large`/`decode_large`.
3. **Boundary & pathological cases (`boundary.bin`, verified in `check`):** lengths 158..167 B, 238..242 digits, 0..6 leading zeros, all-zero and all-`0xFF` buffers.
4. **Malformed inputs (`invalid.bin`, `nonutf8.bin`):** 4,096 invalid UTF-8 Base58 strings (ambiguous `0`/`O`/`I`/`l`, whitespace, control bytes, non-ASCII UTF-8 at early/mid/late offsets across short and long inputs, run for 16 passes = 65,536 refusal calls) plus 64 non-UTF-8 byte sequences.

`make check` verifies byte-identical answers (`cmp peer.answers hirsel.answers`, [`answers.sha256`](answers.sha256)) and verdict tables ([`verdicts.tsv`](verdicts.tsv)) across `hirsel`, `bs58`, and (for 32 B / 64 B Bitcoin) `five8`.

## Work Only One Side Does

- **Heap allocation vs caller buffer:** `hirsel.ai/encodings` `base58.encode` returns a newly allocated `String` and `base58.decode` returns a newly allocated `Result[Bytes, Error]`. `bs58::into_string` / `into_vec` match this contract, while `bs58::onto` and `five8::encode_32`/`decode_32`/`encode_64`/`decode_64` write into a reused caller stack buffer with zero heap allocation. The `encode-32-onto` and `decode-32-onto` rows isolate that gap directly (`bs58` drops from 936.5 M to 897.7 M insns on encode-32 and 649.0 M to 620.2 M insns on decode-32).
- **UTF-8 validation on encode:** `base58.encode` builds its `String` with `string.from_utf8`, which checks bytes that came from an ASCII table. In a cycle profile of `encode-32` that check is about a tenth of the time, and allocating and freeing the string is nearly a fifth. `bs58` uses `String::from_utf8_unchecked`, and `five8` writes to `&mut [u8; 44]`/`[u8; 88]`, so neither pays for the check.
- **SIMD width and scope (`five8`):** `five8::encode_32` and `encode_64` use AVX2 (`_mm256_mul_epu32`, `_mm256_shuffle_epi8`) specialized to fixed 32-byte and 64-byte Bitcoin-alphabet inputs. `base58.encode` does its arithmetic in scalar code and handles arbitrary lengths and both Bitcoin and Flickr alphabets.
- **Refusal handling:** `base58.decode` takes a validated `String` (so non-UTF-8 sequences are refused at `string.from_utf8` before `base58.decode`) and rejects invalid digits without allocating an output buffer; `bs58::decode::into_vec` accepts `&[u8]` and pre-allocates an output vector before scanning digits.

## Measurements

Library `79e861e`, built with Hirsel `09747eb3e85`, on an i9-13900 (`bazelbox-03`). Every sample ran on one P-core with `cpu_core` at 100% and `cpu_atom` `<not counted>`. The host was shared (load 17..22), so these are **smoke** timings; instruction counts repeat to within a few hundred. The table gives medians of the six alternating pairs in [`measurements.tsv`](measurements.tsv). `encode-large`, `decode-large` and the short rows ran at the same time on separate physical cores. The first column is the previous library, `4e85593`, as measured with Hirsel `ee5e65555f6`.

| Row | `4e85593` Minsn | Hirsel Minsn / ms / Mcyc | `bs58` 0.5.1 Minsn / ms / Mcyc | `five8` 1.0.0 Minsn / ms / Mcyc |
|---|---:|---:|---:|---:|
| `encode-20` (65,536) | 58.99 | **53.28** / 4.64 ms / 16.11 | 209.35 / 22.12 ms / 78.58 | — |
| `decode-20` (65,536) | 48.82 | **48.82** / 3.71 ms / 13.40 | 153.31 / 11.93 ms / 43.01 | — |
| `encode-32` (131,072) | 142.73 | **125.57** / 10.49 ms / 38.52 | 936.50 / 99.83 ms / 373.88 | 47.19 / 5.55 ms / 20.64 |
| `decode-32` (131,072) | 127.01 | **127.01** / 6.05 ms / 24.66 | 649.04 / 37.04 ms / 148.93 | 131.33 / 9.06 ms / 36.38 |
| `encode-64` (65,536) | 122.22 | **108.32** / 7.15 ms / 29.20 | 1709.52 / 189.05 ms / 778.34 | 61.48 / 5.29 ms / 21.86 |
| `decode-64` (65,536) | 109.75 | **109.75** / 4.95 ms / 20.39 | 1124.02 / 69.91 ms / 291.39 | 147.54 / 8.78 ms / 36.28 |
| `encode-large` (11.83 MB) | 2556.09 | **2555.71** / 120.40 ms / 486.35 | 71892.37 / 10898.04 ms / 46292.75 | — |
| `decode-large` (11.83 MB) | 944.70 | **944.70** / 69.53 ms / 288.34 | 44363.46 / 4145.06 ms / 17145.82 | — |
| `refuse` (65,536) | 186.70 | **186.70** / 15.26 ms / 55.73 | 6913.61 / 740.76 ms / 2720.81 | — |
| `encode-32-onto` (131,072) | 142.73 | **125.57** / 7.69 ms / 31.25 | 897.66* / 76.33 ms / 311.64 | 47.19 / 4.87 ms / 19.71 |
| `decode-32-onto` (131,072) | 127.01 | **127.01** / 6.61 ms / 26.53 | 620.20* / 34.09 ms / 138.36 | 131.33 / 6.66 ms / 26.67 |

`*` `bs58-onto` uses `bs58::encode/decode::onto` into a reused stack buffer.

`five8` still encodes faster: Hirsel takes 1.59 to 1.87 times its cycles on 32-byte keys and 1.34 times on 64-byte signatures. The Hirsel call in `encode-32` and `encode-32-onto` is the same, so the spread between those two rows is host noise.

## Landed Improvements (`hirsel-lang/encodings` `79e861e`)

The short encoder used to test each limb for leading zeros and move its write position to match. That branch mispredicted about once in six 32-byte keys. `emit_base58_5_limbs` now writes five digits for every limb at a fixed offset and finds the first digit that is not a `1` with a 16-lane compare. `load_be_u256` loads whole words whatever the leading zeros, and `encode` counts leading zero bytes a word at a time. With the same compiler on both sides, `encode-32` lost 12% of its instructions and about 13% of its cycles, and its branch misses fell from about 20,000 to under 500 per 131,072 keys. `encode-64` lost 11% and 8%.

## Earlier Improvements (`4e85593`)

1. **Eliminated per-call 256 B / 58 B constant-table copies:** passing `BITCOIN_*`/`FLICKR_*` directly from each `match kind` arm into `encode_with`/`decode_with` eliminated `move_bytes` (256 B) in `decode` and 4× `vmovdqu` in `encode` (largest win on `decode-20`/`decode-32`/`refuse`).
2. **Direct base-$2^{32} \to 58^5$ constant-matrix encoders (`encode_u256`, `encode_u512`):** replaced iterative 7-byte big-integer division for `<=32` B (with a 20 B / 5-word fast path) and `33..64` B payloads, paired with a 2-digit pair LUT (`Inline[u16, 3364]`) and `put_10_digits` (`u64` + `u16` writes, skipping whole-buffer `'1'` prefill). Cut `encode-32` by -26% insns and `encode-64` by -35% insns.
3. **Scalar 5-limb `decode_u256` (`<=44` digits) and fused 20-digit `decode_small` (`<=240` digits):** eliminated stack-array indexing on 20 B / 32 B decodes and halved limb sweeps on 64 B..175 B decodes; rewrote `read_ten` with `word_le[u64]` + `word_le[u16]` (2 bounds checks instead of 10) and `INVALID_TEN` sentinel. Hirsel uses fewer instructions than `five8` on both `decode-32` and `decode-64`.
4. **Fused 2×7-byte sweeps in `encode_small` / `encode_large`:** halved limb-array passes and replaced branchy remainder reduction with branchless `cmovb`.

## Compiler & Stdlib Findings

- **New vein [`const-inline-match-copies`](../../../mine/veins/const-inline-match-copies/):** `let lut = match kind { A => CONST_A, B => CONST_B }` copies the entire immutable `const Inline[u8, 256]` onto the stack via `move_bytes` on every call instead of selecting a `.rodata` pointer (5.18× instructions, 2.83× cycles vs `gcc -O3`). Root cause in `compiler/hirsel-compiler/lower_core.hirsel:399-410` (`inline_home` only recognizes direct `static_constant` expressions) and `compiler/hirsel-compiler/lower_text.hirsel:2393-2425` (`static_constant`/`static_field` do not propagate through `Match`/`If` expressions whose arms are static constants). Registered with probe in `tools/perf/mine/defect_probes.hirsel`.
- **Existing veins observed in `4e85593` on `ee5e65555f6`:** `short-row-versioning` (the leading-zero scan then in `emit_base58_5_limbs` emitted a `<8` branch on 6- and 9-limb fixed arrays) and `x64-u64-divmod-narrow-check` (`put_10_digits` re-checks `d0 < 58` on every limb even though `hi < 58^5`). Both now list `encodings_base58_codec` in their `origins`.
- **Stdlib note:** `string.from_utf8` checks the whole buffer even when every byte is known to be ASCII. Hirsel `655b364e1e8` made that check use AVX2, but a 44-byte string gains little from it.

## Proposed Future API (Not Added Here)

To close the remaining allocation gap against caller-buffer codecs (`bs58::onto` and `five8`) on fixed-size keys and signatures without changing existing signatures:

```hirsel
pub fn encode_into(mut out: Bytes, data: Bytes, kind: Alphabet) -> u64
pub fn decode_into(mut out: Bytes, text: String, kind: Alphabet) -> Result[u64, Error]
```

Both would append into a caller-reusable `Bytes` buffer and return the number of bytes written, eliminating per-call heap allocation and post-encode UTF-8 re-validation for ASCII wire protocols.
