# `formats_scan_aho_corasick`

Portable benchmark comparing pure-Hirsel multi-literal scanning in `hirsel.ai/scan@1` (`hirsel-lang/formats` `packages/scan/scan.hirsel`, source rev `7b1ee14286d7727817c2ef7b70d870e117c0a555`, vendored locally in `package/scan.hpkg`) against `BurntSushi/aho-corasick` v1.1.5 (`5178060ce73d91938f8582d0360e3be031380440`, built with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`).

## Corpus & Oracle

Deterministic byte haystacks (~48.03 MiB total) and multi-literal pattern sets generated from SplitMix64 seed `0x5343414e`:

1. **Small rare-literal sets (`first`)**: 16 pattern sets (4..16 literals, 4..24 B each) over 16 x 1 MiB English prose and HTTP/JSON log haystacks (16 MiB total) stressing SIMD byte prefiltering (`scan/strides` / `scan/nibbles` vs AVX2 Teddy).
2. **Whole-word boundary-filtered search (`first_where`)**: 16 pattern sets (4..16 keyword literals) over 16 x 1 MiB identifier-heavy haystacks (16 MiB total), invoking `scan.first_where` with a `scoped fn(Hit) -> bool noalloc` ASCII word-boundary predicate closure that rejects partial identifier matches and continues scanning.
3. **Overlapping dictionary extraction (`all`)**: 3 dictionary tiers (64, 256 and 1,024 literals including shared prefixes and nested substrings) over 6 x ~2.67 MiB haystacks (~16 MiB total, 136,866 hits per pass) stressing dense/sparse Aho-Corasick failure links (`scan/sparse`, `scan/dense`, `scan/longest`).
4. **Negative & limit boundary cases (`verify`)**: 128 boundary/limit cases covering empty pattern sets, duplicate literals, and limit enforcement (`max_patterns`, `max_pattern_bytes`, `max_hits`, `max_input_bytes`).

### Frozen Corpus SHA-256 (`corpus.sha256`)

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `small_patterns.bin` | 2,596 | `147d52d39c49c00cbfb7b23e5e3566a12185ee72ffb8e79b126ee508dfd933d6` |
| `small_haystacks.bin` | 16,777,284 | `fdd13e26e5e73c31baa47ef1cf58001c17fd5b15091c7261b9d2cae50b03164c` |
| `word_patterns.bin` | 2,288 | `8a777ad8545c0605f734e13f3f8e32c41a1457de2ca5e926a6f6e2d49a5d2c86` |
| `word_haystacks.bin` | 16,777,284 | `c9b541cd6534979adc2df593382829f15bdc8933ecaf65611dd24162dc7aced9` |
| `dict_patterns.bin` | 18,995 | `0c6553924628394a751ee81e515e67dec4b890a83e519cb3319d565c316ba0f9` |
| `dict_haystacks.bin` | 16,777,240 | `a0b15b43581516b65cd64c70e9b8e06c72be9e24131daa24f6089d197a4d5ff2` |
| `negative_cases.bin` | 33,877 | `4d9da40fd9e99f5cc975459a9965e52899acc3b8eadcb16c13f0c7d85c866c04` |

### Oracle Parity (`answers.txt` / `answers.sha256`)

Both engines emit byte-identical verdict files (`cmp peer.verdicts hirsel.verdicts` = 0, `answers.sha256` = `fb894f4d70423b6a062a7d1e336f559bd643fed4adfc324875f678190ee88a55`). In `verify`, the Rust peer also verifies that its AVX2 Teddy fast-path (`MatchKind::LeftmostFirst`) produces identical `(pattern, start, end)` hit tuples to `MatchKind::Standard` (`AhoCorasick::find` / `find_overlapping_iter`) across all `first` and `first_where` cases.

- `compile`: 35 sets, `63b90462ddedd03d91c8836c1d3fbffccc0688f8b8f19ba7d5a0510700ed9cae`
- `first`: 16 haystacks, `3b70b06272b295c0b8ca2528268f02166e4bcc60ddd9ed0f59ff0adea1c46fb3`
- `first_where`: 16 haystacks, `a5a4872ad713d39934255daa2bbcf9dcb2360ecf21a9ecf5a57f44c082cdf42b`
- `all`: 136,866 hits, `ff31cfb26dcd251ffbcaee512fab305f7eea4ca3564cb9f8211b1e2115a2fe4e`
- `negative`: 128 cases, `149766f8eb45d05c37cb0e180b5ce3f4dd988f1fb017940fea97f96707e589e3`

## Measurement Receipt (`measurements.tsv`)

- **Host / CPU**: `bazelbox-03`, Intel 13th Gen Core i9-13900, pinned P-core `0` (`cpu_core` 100.00% running, `cpu_atom` `<not counted>`), `performance` governor during measurement (restored to `powersave` on exit).
- **Toolchains**: Hirsel shared kit rev `243a7f4e4a1d802670a5996f8b933bb875595ead` (`--release --frozen --target-cpu x86-64-v3`); `rustc 1.99.0 (b940084d7 2026-09-28)` (`-C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`).
- **Release / Evidence Twin SHA-256 Parity**: identical binary SHA-256 `892c2f9afbd9344473ac2b2e4a50f751ae3c63b10b923e44092ae241ce90e8f6` (and `c745450de2926bd10de8c5520be624f3e0261ffce8d95d648453e202cb7721bc` pre-`hirsel fmt`).

Median across pairs 1..5 (pair 0 warmup, interleaved alternating order):

| Row | Units | Hirsel insns | Peer insns | Insns H/P | Hirsel cycles | Peer cycles | Cycles H/P | Bmiss H/P | Kernel ns H/P |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `compile` | 2,100 sets | 294,739,129 | 1,434,654,088 | **0.205x** | 65,512,994 | 450,421,639 | **0.145x** | 0.085x | 0.147x |
| `first` | 536,870,912 B | 708,226,727 | 1,272,430,143 | **0.557x** | 214,294,529 | 312,184,893 | **0.686x** | 1.219x | 0.683x |
| `first_where` | 335,544,320 B | 211,126,910 | 642,145,365 | **0.329x** | 95,200,274 | 282,178,571 | **0.337x** | 0.286x | 0.340x |
| `all` | 67,108,848 B | 2,022,972,850 | 2,339,823,270 | **0.865x** | 903,366,182 | 1,123,198,202 | **0.804x** | 0.917x | 0.794x |

## Mined Compiler Veins

Profiling and disassembly of the hot loops in `hirsel.ai/scan@1` exposed two new compiler veins and two confirmed origins on existing open veins:

- **`x64-avx2-simd-any-branch`** (new, `2.024x` insns / `1.557x` cycles vs GCC `-O3 -march=x86-64-v3`, site `hirsel.ai/scan@1/scan/nibbles:907`): `Simd[u8, 32]` nibble swizzle followed by `if simd.any(p)` gating a returning branch splits into 16-byte `vpshufb %xmm` halves and lowers `simd.any` through `vmovq` / `vpshufd $0xee` / `vmovq` / `or` instead of 256-bit `vpshufb %ymm` + `vptest %ymm`.
- **`x64-scoped-closure-dispatch`** (new, `1.820x` insns / `3.469x` cycles vs GCC `-O3 -march=x86-64-v3`, site `hirsel.ai/scan@1/scan/dense:1429` & `hirsel.ai/scan@1/scan/offer:1196`): a scanner taking a `scoped fn` callback called from two call sites spills its 24-byte hit tuple to the stack and dispatches via a runtime closure-tag `cmp` chain plus out-of-line `call` on every match instead of specializing each caller.
- **`x64-avx2-mask-exit`** (existing open vein extended, site `hirsel.ai/scan@1/scan/strides:700`): 128-byte anchor stride loop splits `Simd[u8, 32]` equality masks into 16-byte XMM halves.
- **`x64-unchanged-spill-rewritten`** (existing open vein extended, site `hirsel.ai/scan@1/scan/sparse:1404`): reloads and writes back an unchanged spill slot (`mov -0xf0(%rbp),%rdi; mov %rdi,-0xf0(%rbp)`).
