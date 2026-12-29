# `encodings_base58_codec`

Base58 encoding, decoding, and malformed-input refusal for `hirsel.ai/encodings` (`base58.hirsel`) against two Rust reference crates compiled for the same `x86-64-v3` target (`rustc 1.99.0`, `-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`):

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
- **UTF-8 validation on encode:** `hirsel.ai/encodings` constructs the output `String` via `string.from_utf8(take out)` (`core/core/string.hirsel:20`), which rescans every generated ASCII byte through `utf8_valid` even though every byte came from the ASCII `BITCOIN_BYTES`/`FLICKR_BYTES` table. Neither `bs58` (uses `String::from_utf8_unchecked`) nor `five8` (writes `&mut [u8; 44]`/`[u8; 88]`) pays for a post-encode UTF-8 validation pass.
- **SIMD width and scope (`five8`):** `five8::encode_32` and `encode_64` use AVX2 (`_mm256_mul_epu32`, `_mm256_shuffle_epi8`) specialized to fixed 32-byte and 64-byte Bitcoin-alphabet inputs. `base58.encode` is scalar and handles arbitrary lengths and both Bitcoin and Flickr alphabets.
- **Refusal handling:** `base58.decode` takes a validated `String` (so non-UTF-8 sequences are refused at `string.from_utf8` before `base58.decode`) and rejects invalid digits without allocating an output buffer; `bs58::decode::into_vec` accepts `&[u8]` and pre-allocates an output vector before scanning digits.

## Measurements (`ee5e65555f6`, i9-13900 P-core 10, `cpu_core` 100%, `cpu_atom` `<not counted>`)

Both runs below are **smoke** (not qualified) because the shared i9-13900 host load was non-idle (baseline on `bazelbox-03` load 8.43..15.42; final on `bazelbox-05` load 6.28..11.71). Instruction counts (`Minsn`) are deterministic user-space P-core retired instructions across 6 alternating pairs (medians in [`measurements.tsv`](measurements.tsv)):

| Row | Baseline Hirsel (`20f2f5f`) Minsn | Final Hirsel (`4e85593`) Minsn / ms / Mcyc | `bs58` 0.5.1 Minsn / ms / Mcyc | `five8` 1.0.0 Minsn / ms / Mcyc |
|---|---:|---:|---:|---:|
| `encode-20` (65,536) | 70.26 | **58.99** / 5.16 ms / 20.48 | 209.35 / 20.86 ms / 84.94 | — |
| `decode-20` (65,536) | 60.25 | **48.82** / 3.71 ms / 15.32 | 153.31 / 11.99 ms / 49.54 | — |
| `encode-32` (131,072) | 193.17 | **142.73** / 16.59 ms / 35.08 | 936.50 / 141.35 ms / 318.61 | 47.19 / 7.63 ms / 20.09 |
| `decode-32` (131,072) | 158.04 | **127.01** / 9.89 ms / 22.75 | 649.04 / 66.43 ms / 142.99 | 131.33 / 12.78 ms / 26.35 |
| `encode-64` (65,536) | 187.49 | **122.22** / 7.75 ms / 32.02 | 1709.52 / 195.43 ms / 790.40 | 61.48 / 5.55 ms / 23.81 |
| `decode-64` (65,536) | 139.13 | **109.75** / 8.31 ms / 35.17 | 1124.02 / 86.73 ms / 369.75 | 147.54 / 13.73 ms / 56.63 |
| `encode-large` (11.83 MB) | 2616.08 | **2556.09** / 240.53 ms / 717.31 | 71892.37 / 14888.88 ms / 46421.08 | — |
| `decode-large` (11.83 MB) | 968.61 | **944.70** / 104.47 ms / 202.67 | 44363.46 / 9382.49 ms / 17083.77 | — |
| `refuse` (65,536) | 214.11 | **186.70** / 17.79 ms / 38.20 | 6913.61 / 1093.03 ms / 2524.93 | — |
| `encode-32-onto` (131,072) | 193.17 | **142.73** / 12.34 ms / 51.59 | 897.66* / 96.61 ms / 411.78 | 47.19 / 5.65 ms / 23.71 |
| `decode-32-onto` (131,072) | 158.04 | **127.01** / 9.95 ms / 41.06 | 620.20* / 48.06 ms / 199.01 | 131.33 / 11.32 ms / 48.07 |

`*` `bs58-onto` uses `bs58::encode/decode::onto` into a reused stack buffer.

## Landed Improvements (`hirsel-lang/encodings` `4e85593`)

1. **Eliminated per-call 256 B / 58 B constant-table copies:** passing `BITCOIN_*`/`FLICKR_*` directly from each `match kind` arm into `encode_with`/`decode_with` eliminated `move_bytes` (256 B) in `decode` and 4× `vmovdqu` in `encode` (largest win on `decode-20`/`decode-32`/`refuse`).
2. **Direct base-$2^{32} \to 58^5$ constant-matrix encoders (`encode_u256`, `encode_u512`):** replaced iterative 7-byte big-integer division for `<=32` B (with a 20 B / 5-word fast path) and `33..64` B payloads, paired with a 2-digit pair LUT (`Inline[u16, 3364]`) and `put_10_digits` (`u64` + `u16` writes, skipping whole-buffer `'1'` prefill). Cut `encode-32` by -26% insns and `encode-64` by -35% insns.
3. **Scalar 5-limb `decode_u256` (`<=44` digits) and fused 20-digit `decode_small` (`<=240` digits):** eliminated stack-array indexing on 20 B / 32 B decodes and halved limb sweeps on 64 B..175 B decodes; rewrote `read_ten` with `word_le[u64]` + `word_le[u16]` (2 bounds checks instead of 10) and `INVALID_TEN` sentinel. Hirsel now beats `five8` on both `decode-32` (127.0 M vs 131.3 M insns; 22.75 M vs 26.35 M cyc) and `decode-64` (109.8 M vs 147.5 M insns; 35.17 M vs 56.63 M cyc).
4. **Fused 2×7-byte sweeps in `encode_small` / `encode_large`:** halved limb-array passes and replaced branchy remainder reduction with branchless `cmovb`.

## Compiler & Stdlib Findings

- **New vein [`const-inline-match-copies`](../../../mine/veins/const-inline-match-copies/):** `let lut = match kind { A => CONST_A, B => CONST_B }` copies the entire immutable `const Inline[u8, 256]` onto the stack via `move_bytes` on every call instead of selecting a `.rodata` pointer (5.18× instructions, 2.83× cycles vs `gcc -O3`). Root cause in `compiler/hirsel-compiler/lower_core.hirsel:399-410` (`inline_home` only recognizes direct `static_constant` expressions) and `compiler/hirsel-compiler/lower_text.hirsel:2393-2425` (`static_constant`/`static_field` do not propagate through `Match`/`If` expressions whose arms are static constants). Registered with probe in `tools/perf/mine/defect_probes.hirsel`.
- **Existing veins observed on `ee5e65555f6`:** `short-row-versioning` (leading-zero scan in `emit_base58_5_limbs` emits a `<8` branch on 6- and 9-limb fixed arrays) and `x64-u64-divmod-narrow-check` (`put_10_digits` re-checks `d0 < 58` on every limb even though `hi < 58^5`). Both now list `encodings_base58_codec` in their `origins`.
- **Stdlib note (`core/core/string.hirsel:20`):** `string.from_utf8` always runs `utf8_valid` over the entire buffer. Providing an ASCII-proven `String` construction path (or compiler elision when all bytes are provably `< 0x80`) would save ~60–100 instructions per short encode.

## Proposed Future API (Not Added Here)

To close the remaining allocation gap against caller-buffer codecs (`bs58::onto` and `five8`) on fixed-size keys and signatures without changing existing signatures:

```hirsel
pub fn encode_into(mut out: Bytes, data: Bytes, kind: Alphabet) -> u64
pub fn decode_into(mut out: Bytes, text: String, kind: Alphabet) -> Result[u64, Error]
```

Both would append into a caller-reusable `Bytes` buffer and return the number of bytes written, eliminating per-call heap allocation and post-encode UTF-8 re-validation for ASCII wire protocols.
