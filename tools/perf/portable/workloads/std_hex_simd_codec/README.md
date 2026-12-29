# Standard SIMD Hex Codec (`std_hex_simd_codec`)

Measures Hirsel's pure-Hirsel standard library hexadecimal encoder and validating decoder (`core/std/hex.hirsel`) against `nervosnetwork/faster-hex` `v2.2.0` (`4faf3e65811acb25cacba75a70a9400e2c936d03`) compiled with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`, matching Hirsel's `--release --target-cpu x86-64-v3` build.

## Corpus and Oracle

Generated deterministically from SplitMix64 seed `0x48455831` (`corpus.sha256`, ~64 MiB total across binary and ASCII hex tiers):

1. **`fixed32`** — 524,288 fixed 32-byte digest/key payloads (16 MiB raw, 32 MiB lower/upper/mixed ASCII hex), stressing `decode_fixed32` and 32-byte `short_digits` prologues.
2. **`odd`** — 65,536 unaligned odd-length payloads (1..255 bytes, 8,401,378 B raw, 16,802,756 B lower/upper/mixed ASCII hex), stressing scalar tail fallbacks and short-buffer stack setup.
3. **`bulk`** — 9 contiguous buffers (3 × 4 KiB, 3 × 64 KiB, 3 × 1 MiB = 3,354,624 B raw, 6,709,248 B hex) spanning lowercase, uppercase, and mixed-case ASCII hex across L1, L2, and LLC working sets.
4. **`invalid`** — 4,096 negative invalid-hex cases (odd lengths, ASCII boundary bytes `'/'`, `':'`, `'@'`, `'G'`, ``'`'``, `'g'`, control bytes, and high-bit UTF-8 / raw bytes placed at first, middle, and last lanes).

Before any timing runs, `make check` verifies exact byte-for-byte parity (`cmp`) across all 10 answer files (`answers.sha256`): lowercase encoded hex, uppercase encoded hex, decoded raw bytes for all three positive tiers, and identical rejection status across all 4,096 negative inputs (`decode`, `decode_string`, `decode_fixed32` against `faster_hex::hex_decode` / `hex_check`).

> Note: Lowercase encoding uses `std.hex.append` into a pre-sized reusable `Bytes` buffer (zero allocation after reservation), which shares the exact `short_digits` and `block_digits` AVX2 kernels with `std.hex.encode_into` while remaining compatible with the promoted compiler kit `243a7f4e4a` (built before `encode_into` landed).

## Paired P-Core ABAB Results

Measured on one pinned x86-64-v3 P-core across 6 paired ABAB runs per row (`measurements.tsv`), with `perf stat -D -1 --control=fifo:...` bracketing only the in-memory encode/decode loops, `cpu_core` running at `100.00%`, and `cpu_atom=<not counted>` on every run:

| Row | Hirsel insn/B | Peer insn/B | Insn ratio | Hirsel cyc/B | Peer cyc/B | Cycle ratio | Hirsel ns/B | Peer ns/B |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `encode-lower-32` | 5.469 | 0.547 | 10.00x | 1.726 | 0.591 | 2.92x | 0.318 | 0.106 |
| `encode-upper-32` | 8.406 | 0.547 | 15.37x | 2.226 | 0.459 | 4.86x | 0.422 | 0.087 |
| `decode-fixed32` | 6.969 | 2.000 | 3.48x | 1.653 | 1.676 | 0.99x | 0.313 | 0.317 |
| `encode-lower-odd` | 7.994 | 0.865 | 9.25x | 2.875 | 0.413 | 6.96x | 0.545 | 0.078 |
| `encode-upper-odd` | 8.974 | 0.866 | 10.37x | 3.013 | 0.426 | 7.08x | 0.571 | 0.081 |
| `decode-odd` | 4.727 | 2.020 | 2.34x | 1.330 | 0.674 | 1.98x | 0.252 | 0.128 |
| `encode-lower-bulk` | 0.883 | 0.438 | 2.02x | 0.389 | 0.290 | 1.35x | 0.074 | 0.053 |
| `encode-upper-bulk` | 1.193 | 0.438 | 2.73x | 0.440 | 0.289 | 1.52x | 0.083 | 0.055 |
| `decode-bulk` | 2.887 | 1.141 | 2.53x | 0.594 | 0.488 | 1.22x | 0.113 | 0.093 |

## Mined Compiler Veins

Profiling the timed loops revealed two new compiler codegen veins and two existing open veins:

- **`x64-v3-inline-zero-xmm-loop`** (new, Open — 5.96x insns, 2.76x cycles vs GCC `-O3 -march=x86-64-v3`): zero-initializing `let mut buf: Inline[u8, 4096] = [0; 4096]` in `std.hex.append_blocks` / `encode_upper_to` emits a 64-iteration loop of four 128-bit non-VEX `movups %xmm` stores (448 instructions per call) instead of `rep stosq` or 256-bit `vmovdqu %ymm` stores (~50% of all cycles in `encode-lower-odd`).
- **`x64-avx2-cross-lane-byte-interleave`** (new, Open — 1.29x insns, 1.06x cycles vs GCC `-O3 -march=x86-64-v3`): in `core/std/hex.hirsel` `block_digits`, scheduling `vpunpckhbw` between `PackLowLow` (`vpunpcklqdq`) and `PackPickI8` blocks `interleave_halves` fusion (`x86_64_simd.hirsel`), emitting `vpunpcklqdq` + `vpsrldq $0x8` + `vpunpcklbw` instead of a single `vpunpcklbw`.
- **`x64-avx2-byte-multiply-add`** (existing, Open): `simd.madd_saturating_u8_i8` on `Simd[u8, 32]` in `decode_blocks` splits the loop into 128-bit halves with stack spills across `decode-bulk`, `decode-odd`, and `decode-fixed32`.
- **`x64-avx2-straight-block`** (existing, Open): straight-line `Simd[u8, 32]` code in `short_digits` (`encode-lower-32` / `encode-upper-32`) splits into 128-bit halves instead of staying in 256-bit `ymm` registers.
