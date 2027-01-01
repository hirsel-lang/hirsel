# Base58 encoding and decoding

This workload pins [`hirsel.ai/encodings`](hirsel/hirsel.hdata) and compares it with [bs58 0.5.1](https://github.com/Nullus157/bs58-rs/tree/7d3c9282d2595612e5474df93dd0e017db9b684f) and [five8 1.0.0](https://github.com/firedancer-io/five8/tree/311279fb81461df36e730458a0463a6a322042d7). Hirsel and bs58 support variable-length inputs and the Bitcoin and Flickr alphabets. The five8 reference uses AVX2 for fixed-width Bitcoin encodes. The [pinned sources](sources/SHA256SUMS) include bs58 under [MIT](sources/bs58-0.5.1.LICENSE-MIT) or [Apache 2.0](sources/bs58-0.5.1.LICENSE-APACHE) and five8 under [MIT](sources/five8-1.0.0.LICENSE).

## What each row measures

| Rows | Hirsel | bs58 | five8 |
|---|---|---|---|
| `encode-32`, `encode-64` | `encode` allocates a validated UTF-8 string | `into_string` | Caller array |
| `encode-32-onto`, `encode-64-onto` | Clear and reuse a `Bytes` buffer with `encode_into` | `onto` | Caller array |
| `decode-32`, `decode-64` | `decode` allocates bytes | `into_vec` | Caller array |
| `decode-32-onto` | Clear and reuse a `Bytes` buffer with `decode_into` | `onto` | Caller array |
| `encode-20`, `decode-20`, `encode-large`, `decode-large` | Allocating API | Allocating API | — |
| `refuse` | Reject invalid digits in a string | Reject invalid digits in a string | — |

The caller allocates one destination before timing each encode reuse row. It reserves 44 bytes for 32-byte inputs and 88 for 64-byte inputs. Hirsel's `base58.encode_into(data, Bitcoin, mut dst)` appends to the destination. Each timed iteration clears the previous output, appends the next value, then folds exactly the written bytes. The reuse rows omit the conversion to a UTF-8 string. A comparison with the allocating rows includes that conversion cost.

For `decode-32-onto`, Hirsel reserves 32 bytes before timing and clears the destination for each item. It calls `base58.decode_into(text, Bitcoin, mut dst)`, checks the result and folds the decoded bytes. The allocating `decode-32` row calls `base58.decode` on the same strings. Both paths accept variable-length Base58. The bs58 control reuses a 64-byte array and five8 reuses a 32-byte array.

The portable runner preloads inputs, enables counters for the kernel, then checks the operation, item or byte count and fixed digest. For short encodes and decodes, both variants process the same payload order and mix each result's length, first, middle and last byte. The digest covers the final count and accumulator. Full byte comparisons run separately during setup.

## Corpus and checks

The [frozen corpus](corpus.sha256) uses SplitMix64 seed `0x42353831`.

- Short cases include 65,536 × 20 bytes, 131,072 × 32 bytes and 65,536 × 64 bytes, with leading zeros, all-zero inputs and all-`0xff` inputs.
- The 16,384 larger payloads contain 11,832,867 raw bytes and cover both alphabets from 256 bytes to 2 KiB. Boundary cases exercise the 160-byte encode and 240-digit decode transitions.
- The refusal row processes 4,096 malformed Base58 strings for 16 passes. Setup also compares [individual verdicts](verdicts.tsv) for 64 malformed strings and 64 byte sequences that fail UTF-8 validation. Hirsel rejects those byte sequences before calling `decode`.

The [Makefile](Makefile) checks input hashes, compares both engines' [answer hashes](answers.sha256), and checks each verdict against its own expected error. Setup also compares every short Bitcoin output from `encode_into` with its frozen text and verifies that the destination capacity stays constant. For every 32- and 64-byte input the Rust checks compare the outputs of both bs58 encoders and five8 against the same frozen text.

Setup also compares every short Bitcoin decode from `decode_into` with the raw bytes and verifies stable capacity. For 32-byte payloads, both bs58 decoders and five8 must produce those same bytes. For all 4,096 malformed strings, Hirsel must return `InvalidDigit` and leave a nonempty destination and its capacity unchanged.

## Caller-buffer decoding

[Raw samples](decode-onto.tsv) use configuration epoch 3, Hirsel `c8a95fc879`, rustc 1.99.0 and `x86-64-v3`. Each cell gives median cycles and retired instructions per item over six rotations on a single P-core of a shared i9-13900. All three counters ran at 100% on the core PMU, with no atom counts. The sibling was busy for 11.6% of the series.

| Row | Hirsel | bs58 | five8 |
|---|---:|---:|---:|
| `decode-32` | 154.7 / 863 | 1,095.7 / 4,952 | 200.4 / 1,002 |
| `decode-32-onto` | 129.8 / 755 | 1,061.8 / 4,732 | 200.3 / 1,002 |

For the same 131,072 strings, Hirsel reused the destination with 16.1% fewer median cycles and 12.5% fewer retired instructions than the allocating call. The five8 call was the same in both rows. These measurements describe this corpus and host.

## Earlier caller-buffer encoding measurements

Configuration epoch 2 used [encodings `076f67b`](https://github.com/hirsel-lang/encodings/tree/076f67b5b01be189f92f5d2f60d520e2fc9235aa). At that point both Hirsel 32-byte decode rows used the allocating API.

[Raw samples](caller-buffer.tsv) use Hirsel `8b45385ec1`, rustc 1.99.0 and the `x86-64-v3` target. Rust uses opt-level 3, fat LTO and one codegen unit. Values below are medians of six rotations on one P-core of a shared i9-13900. Each cell gives cycles and retired instructions per item. The sibling was busy for 3.94% of the series. All counters ran at 100% on the core PMU and the atom PMU counted no events.

| Row | Hirsel | bs58 | five8 |
|---|---:|---:|---:|
| `encode-32` | 163.2 / 695 | 2,436.3 / 7,145 | 151.2 / 360 |
| `encode-32-onto` | 130.5 / 515 | 2,393.4 / 6,847 | 151.1 / 360 |
| `encode-64` | 366.3 / 1,254 | 11,913.0 / 26,085 | 334.3 / 938 |
| `encode-64-onto` | 337.8 / 1,080 | 11,872.1 / 25,786 | 334.3 / 938 |
| `decode-32` | 165.3 / 881 | 1,100.0 / 4,952 | 202.6 / 1,002 |
| `decode-32-onto` | 164.2 / 881 | 1,058.6 / 4,732 | 201.8 / 1,002 |

Reusing the Hirsel destination reduced median cycles by 20.1% for 32 bytes and 7.8% for 64 bytes in this run. The reuse rows retired more instructions than five8 at both widths. The 64-byte cycle difference from five8 was about 1%. These shared-host results do not establish a general speed ranking.

[Earlier samples](measurements.tsv) used encodings `79e861e` and Hirsel `09747eb3e85`. In that configuration `encode-32-onto` still called the allocating Hirsel API. Configuration epoch 2 separates the new measurements from that series.
