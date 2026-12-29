# `public_crypto_xxhash64`

Non-cryptographic XXH64 and fused multi-seed TwoX64/TwoX128/TwoX256 hashing in
`hirsel.ai/public_crypto` (`src/xxhash.hirsel`, revision `e5f42d9db677179ffd45159a815d9d9acd6e10e6`)
measured against `Cyan4973/xxHash` `v0.8.4` (`c87183a77d67f7d37e3d2d1b7eaac5e7c695e4f0`).

## Peer and build

- **Hirsel**: `hirsel build tools/perf/portable/workloads/public_crypto_xxhash64/hirsel --release --frozen --package-store core/vendor --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout --dir <setup> -o <setup>/hirsel`.
  Package `hirsel.ai/public_crypto@0.1.0` is pinned locally in `package/public_crypto.hpkg` (`min_hirsel: 0.5.1`); its transitive dependency `hirsel.ai/encodings@1` resolves from `core/vendor`.
- **Peer (`xxhash-c`)**: `Cyan4973/xxHash` `v0.8.4` (`xxhash.c`, `xxhash.h`) built with `clang -std=c11 -O3 -march=x86-64-v3 -flto` (`Ubuntu clang version 21.1.8 (6ubuntu1)`). `twox128` calls `XXH64` with seeds `0` and `1`; `twox256` calls `XXH64` with seeds `0..3` and packs little-endian 64-bit lanes.

## Corpus and oracle

Deterministic byte corpora (~127.87 MiB payload, 659,470 inputs total) are generated from SplitMix64 seed `0x58584836`:

| Tier | File | Inputs | Sizes | Payload bytes | Corpus SHA-256 | Answers SHA-256 |
|---|---|---:|---|---:|---|---|
| Short keys | `short.bin` | 524,288 | `0..31 B` | 8,135,435 | `72d8f70a1add2870…` | `658feea645f1e4ff…` |
| Medium records | `medium.bin` | 131,072 | `32..512 B` (all `len % 32` remainders, unaligned offsets) | 35,603,826 | `178c2a0d559bf384…` | `0dc10ee2e50ab7e4…` |
| Page blocks | `page.bin` | 4,096 | `4 KiB..16 KiB` | 35,289,927 | `187355889ea33c27…` | `ccf0050aa80f7b0c…` |
| Bulk buffers | `bulk.bin` | 14 | `256 KiB..16 MiB` | 55,050,291 | `7d5cd771c9ac3e91…` | `a8316a81be5c3f74…` |

Full digests live in `corpus.sha256` and `answers.sha256`. `make check` verifies exact bit-for-bit equality of every 64-bit `xxh64(seed, input)` digest and every 8/16/32-byte `twox64`/`twox128`/`twox256` output across all 659,470 inputs (`cmp` on every `peer.<tier>.answers` vs `hirsel.<tier>.answers`, summary SHA-256 `411bb57dca1be280f8ed36bcaf36ac20659fe6c79b53f747de4844e6b17926b0`).

Per-tier XOR summaries:

- `short`: `xxh64=e5f6a4f8d7232151`, `twox64=74609d5be8c0442d`, `twox128=74609d5be8c0442d6e07d020fa990dd8`, `twox256=74609d5be8c0442d6e07d020fa990dd82a697cf11c3133dd9c5b335e1e6db28c`
- `medium`: `xxh64=20134421b4d2cdcb`, `twox64=8f57ca2069a84c5c`, `twox128=8f57ca2069a84c5ce2fbf1c999c5b821`, `twox256=8f57ca2069a84c5ce2fbf1c999c5b821f626e375068c7cbda9ef88640c124c91`
- `page`: `xxh64=f733650c180582fb`, `twox64=0abd4a26e7817132`, `twox128=0abd4a26e78171325f28b4a3d25b63d2`, `twox256=0abd4a26e78171325f28b4a3d25b63d2b5d739a0fd8869efa9190898c9849052`
- `bulk`: `xxh64=27db3fbfe8e6c70c`, `twox64=6ce10385ed7f0eb2`, `twox128=6ce10385ed7f0eb2eebadc61ad81b672`, `twox256=6ce10385ed7f0eb2eebadc61ad81b6721da8e8d1932e780800d308c47d4bfb6e`

## Initial readings

Measured on `bazelbox-03` (`13th Gen Intel(R) Core(TM) i9-13900`, Linux `7.0.0-22-generic`, pinned P-core `8`, `cpu_core` `100.00%` running, `cpu_atom` `<not counted>`, governor `performance`, compiler kit `243a7f4e4a1d802670a5996f8b933bb875595ead`, `clang 21.1.8`, `x86-64-v3`). Release and evidence twin (`--prof-markers --emit-evidence --json`) produced identical digests on all 6 rows. Medians of interleaved pairs 1..5 (`measurements.tsv`):

| Row | Units | Hirsel insn/unit | Peer insn/unit | H/Peer insn | Hirsel cyc/unit | Peer cyc/unit | H/Peer cyc | H/Peer branches |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `xxh64-short` | 8,388,608 keys | 134.548 | 103.177 | 1.304x | 91.361 | 82.978 | 1.101x | 1.421x |
| `xxh64-medium` | 569,661,216 B | 1.902 | 1.323 | 1.438x | 0.864 | 0.733 | 1.179x | 3.285x |
| `xxh64-page` | 536,870,912 B | 1.288 | 0.867 | 1.485x | 0.603 | 0.574 | 1.051x | 5.696x |
| `xxh64-bulk` | 536,870,912 B | 1.250 | 0.844 | 1.482x | 0.449 | 0.420 | 1.069x | 5.999x |
| `twox128` | 284,830,608 B | 2.887 | 2.650 | 1.090x | 1.059 | 1.148 | 0.922x | 1.658x |
| `twox256` | 284,830,608 B | 5.203 | 5.288 | 0.984x | 1.951 | 2.464 | 0.792x | 0.851x |

## Hot gaps and compiler veins

Inside the 4-stripe `while at + 32 <= n` loop of `public_crypto.xxhash.xxh64`, Hirsel emits 40 instructions and 6 branches per 32-byte stripe vs Clang's 27 instructions and 1 branch (`40/27 = 1.481x`, `6/1 = 6.00x`, matching `xxh64-bulk` and `xxh64-page`):

1. **`stripe-word-loop-bounds` (new open vein)**: Although `while at + 32 <= n` proves `at`, `at + 8`, `at + 16`, and `at + 24` are all `<= n - 8`, Hirsel emits four `cmp (n - 8); ja trap` bounds checks and three `lea`/`add` offset calculations per stripe (11 extra instructions and 4 extra branches per 32-byte stripe).
2. **`list-length-guard-overflow` (extended open vein)**: `while at + 32 <= n` (plus tail `while at + 8 <= n` and `if at + 4 <= n`) tests the cursor increment for unsigned overflow (`add $0x20; jb trap`) on every turn (+1 instruction and +1 branch per stripe).
3. **`slice-header-stores` (extended open vein)**: On `xxh64-short`, passing `list.slice(raw, e.off, e.end)` to `xxh64` spills a 24-byte slice header to the stack on every key.

In fused `twox128` and `twox256`, sharing the 32-byte stripe loads and input loop across 2 and 4 seeds lets Hirsel beat multi-pass `XXH64` on cycles (`0.922x` and `0.792x`, with `0.37x` branch misses on `twox256`).
