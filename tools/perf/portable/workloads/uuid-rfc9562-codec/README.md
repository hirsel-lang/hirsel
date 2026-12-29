# RFC 9562 UUID codec

Run `bash hirsel-perf/run --rows uuid-rfc9562-codec` on Linux x86-64-v3.
The row names are `parse-hyphenated`, `parse-simple-urn`, `format-hyphenated`
and `format-simple-urn`. Setup generates and verifies the frozen corpus before
a timed row runs.

[The Hirsel driver](hirsel/main.hirsel) imports `hirsel.ai/ids` from
[hirsel-lang/formats](https://github.com/hirsel-lang/formats/tree/7b1ee14286d7727817c2ef7b70d870e117c0a555/packages/ids)
(`uuid.hirsel`, revision `7b1ee14286d7727817c2ef7b70d870e117c0a555`). It
exercises `uuid.parse`, `format_hyphenated`, `format_simple` and `format_urn`,
including the SIMD nibble decode and shuffle, swizzle and dash insertion paths.

[The Rust driver](peer.rs) builds uuid-rs
([revision `168eb39ed1e20b7d5c45c2e1ee4570015d6e11ca`](https://github.com/uuid-rs/uuid/tree/168eb39ed1e20b7d5c45c2e1ee4570015d6e11ca)) directly with
`rustc --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1
-C target-cpu=x86-64-v3` and calls `Uuid::parse_str`, `Hyphenated`, `Simple`
and `Urn`.

## Corpus and oracle

The generator freezes 1,048,576 UUID values from SplitMix64 seed `0x55554944`.
Even records are version 4. Odd records are version 7 with RFC 9562 variant bits.
Four immutable text tables contain 262,144 lowercase hyphenated, uppercase
hyphenated, mixed-case simple and mixed-case URN spellings. The negative table
contains 8,192 wrong-length, misplaced-hyphen, non-hex ASCII, invalid UTF-8 and
bad-URN-prefix inputs.

`corpus.sha256` pins the binary UUID table, text corpus and malformed-input
digests. `make check` compares all parsed 16-byte values, all canonical
formatted bytes and every malformed refusal. The oracle output is 135,274,496
bytes and its SHA-256 is
`9a2cb91eb548d8861740310f587ecd04d9ebe1488f42fbe350e5ccc232583b64`.

## Timed rows

The drivers preload all immutable tables and UUID values. Each row brackets only
the parse or format loop with the perf FIFO. The measured pairs ran on
`bazelbox-03`, Intel Core i9-13900, P-core 2, with `cpu_core` at 100 percent
and `cpu_atom` not counted. Medians use pairs 1 through 5.

| Row | Units | Hirsel instructions | uuid-rs instructions | Hirsel cycles | uuid-rs cycles | Hirsel ns | uuid-rs ns |
|---|---:|---:|---:|---:|---:|---:|---:|
| `parse-hyphenated` | 1,048,576 | 126.50 | 93.50 | 41.91 | 79.69 | 9.34 | 16.36 |
| `parse-simple-urn` | 1,048,576 | 152.50 | 106.50 | 42.45 | 70.03 | 9.42 | 14.54 |
| `format-hyphenated` | 1,048,576 | 335.00 | 462.07 | 65.33 | 237.68 | 20.41 | 57.21 |
| `format-simple-urn` | 2,097,152 | 317.50 | 465.58 | 54.74 | 229.03 | 17.56 | 58.16 |

Hirsel uses fewer cycles and less wall time on every row. Parsing uses more
instructions than uuid-rs, while both formatting rows use fewer instructions.
Profiling found no isolated compiler code-generation defect that survives the
SIMD parse and format reductions, so no vein was admitted for this candidate.
