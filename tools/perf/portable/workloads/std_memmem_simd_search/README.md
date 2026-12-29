# Standard SIMD single-byte and substring search (`std_memmem_simd_search`)

Benchmarks pure-Hirsel single-byte and substring search in `core/std/list.hirsel`
(`find_byte`, `rfind_byte`, `find_bytes`, `prepare_bytes`, `find_prepared`, `byte_hits`, `next_hit`)
and `core/std/string-find.hirsel` (`find`, `rfind`) against `BurntSushi/memchr` `v2.8.4`
(`9a179612d1a534ccd33546b9b21b44cc4ab3dfa6`), both compiled for `x86-64-v3`.

## Corpus and Oracle

Generated deterministically from SplitMix64 seed `0x4d454d53` (~33 MiB total across four packs,
verified by `corpus.sha256` and `answers.sha256`):

- `prose.bin` (12 MiB: 16 × 768 KiB UTF-8 prose and HTTP/JSON logs) and `prose.needles` (21 needles: lengths 1, 2, 4, 8, 16, 32, 64 B × rare, common, absent).
- `pathological.bin` (12 MiB: 12 × 1 MiB `aaaa...ab`, periodic DNA `ACGT` with rare-pair collisions, and 4-byte binary patterns) and `pathological.needles` (28 needles: lengths 1..64 B).
- `short.bin` (~9.0 MiB: 131,072 short 16..128 B UTF-8 HTTP header buffers) and `short.needles` (14 needles: lengths 1..64 B × present/absent).
- `edge.bin` and `edge.needles`: empty needles (`""`), 0..512 B boundary haystacks, overlapping hits (`"aba"`), and >64 B needles.

Before timing, `make check` runs both engines over every corpus and compares the complete raw
match-offset streams (`peer.<set>.offsets` vs `hirsel.<set>.offsets`) byte-for-byte with `cmp`,
covering empty needles, single-byte `find_byte`/`rfind_byte`/`string.find`/`string.rfind`,
first-match `find_bytes`/`find_prepared`, and full `byte_hits`/`next_hit` hit iteration sequences.

## Methodology

- Immutable haystacks and needles are loaded into memory before enabling `perf` counters via `perf_ctl`.
- `list.byte_hits` matchers (`hits_iter`) are preloaded into a `List[list.ByteHits]` before timing. Because `list.prepare_bytes` returns `scoped ByteSearch in needle`, `find_prose`, `find_pathological`, and `find_short` prepare each needle once in the outer needle loop (14–24 calls total across millions of bytes/searches), matching `memmem::Finder::new` once per needle.
- Both engines compile for `x86-64-v3`: Hirsel with `--release --frozen --target-cpu x86-64-v3`, and `memchr` with `rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.
- Measurements use paired P-core ABAB ordering (alternating `hirsel`/`memchr` order on each pair; pair 0 warms up, pairs 1..6 are recorded in `measurements.tsv`) with `cpu_atom` verified `<not counted>` and `cpu_core` at `100.00%` running on every sample.

## Paired P-core ABAB Medians (`x86-64-v3`, `cpu_atom=<not counted>`)

| Row | Hirsel insns | `memchr` insns | Insn ratio | Hirsel cycles | `memchr` cycles | Cycle ratio |
|---|---:|---:|---:|---:|---:|---:|
| `byte_fwd` | 402,902,290 | 259,596,775 | 1.55x | 201,009,160 | 156,455,544 | 1.28x |
| `byte_rev` | 555,880,517 | 246,552,463 | 2.25x | 199,308,441 | 134,985,180 | 1.48x |
| `find_prose` | 99,904,900 | 112,583,916 | 0.89x | 49,537,000 | 49,923,068 | 0.99x |
| `find_pathological` | 72,167,324 | 198,535,855 | 0.36x | 34,622,626 | 55,119,482 | 0.63x |
| `find_short` | 359,767,028 | 205,293,301 | 1.75x | 117,868,682 | 85,872,396 | 1.37x |
| `hits_iter` | 306,069,712 | 197,745,541 | 1.55x | 97,501,132 | 76,730,538 | 1.27x |

## Mined Compiler Veins

DWARF-attributed instruction profiling of the four trailing rows (`byte_rev`, `find_short`, `byte_fwd`, `hits_iter`) isolated two new compiler veins and reproduced three existing open veins:

- **New:** `x64-slice-bounds-cold-spill` (`tools/perf/mine/veins/x64-slice-bounds-cold-spill/`, 1.62x insns / 1.54x cycles vs GCC) — `list.slice` materializes and spills constant element width `1` (`mov $0x1,%eax; mov %rax,-0x28(%rbp)`) before bounds checks on the hot path of `find_byte`, `rfind_byte`, and `find_prepared`, even though only the cold OOB panic block reads it.
- **New:** `x64-avx2-two-iter-guard` (`tools/perf/mine/veins/x64-avx2-two-iter-guard/`, 1.92x insns / 1.54x cycles vs GCC) — `pair_block`'s 64-byte `Simd[u8, 32]` loop guards its AVX2 `ymm` loop behind `end >= 64` (requiring >=2 full 64-byte iterations), sending every 64..127 B slice in `find_short` and `hits_iter` into a 26-instruction split-128-bit XMM fallback loop.
- **Existing open veins reproduced (origins added):** `x64-avx2-mask-exit` (`rfind_byte_lanes` in `byte_rev`), `x64-avx2-straight-block` (`find_prepared` in `find_short` and `find_byte` in `byte_fwd`), and `slice-header-stores` (`rfind_byte` in `byte_rev`).
