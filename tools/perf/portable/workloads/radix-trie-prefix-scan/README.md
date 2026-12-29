# Byte trie updates and prefix walks

The subject is `hirsel.ai/collections` at `936c541f975dcfa1009978a58ee37b26871e9585`.
This workload has its own workspace and lock so other consumers can keep their
collections revision. Its only transitive dependency is the toolchain's std.

The Rust driver calls [radix_trie 0.3.1](https://github.com/michaelsproul/rust_radix_trie/tree/35e5db9a78cec9da4024488283949828f77a6d7c)
(MIT) directly. Setup checks the archive's Git commit and the SHA-256 of every
archive in `sources.sha256`. It builds the library with its upstream Rust 2024
edition and links the Rust 2021 driver with `-C opt-level=3 -C lto=fat
-C codegen-units=1 -C target-cpu=x86-64-v3`. Hirsel uses `--release
--target-cpu x86-64-v3`. Both use normal release bounds checks. No target is
selected at run time. Run the portable runner with `--rows radix-trie-prefix-scan`
on one x86-64-v3 core.

## Inputs

`peer generate` runs `corpus.rs` with SplitMix64 seed `0x52414458`. The inputs
are synthetic. Each shuffled set includes the empty key and groups of 64 keys.
A group has one stored prefix and 63 distinct extensions.

| Profile | Nonempty keys | Shape |
| --- | ---: | --- |
| paths | 65,536 | Hierarchical ASCII paths, 2 to 10 components, up to 160 bytes |
| binary | 65,536 | 16 to 64 bytes, plus a group with a 256-byte common prefix and 320-byte extensions |
| short | 16,384 | Four or six ASCII bytes with colliding prefixes |

Keys and queries are byte strings with little-endian u32 lengths. Each of the
500,000 little-endian u32 operations packs the key index above a two-bit tag.
The draw probabilities are 20% insert, 35% get, 30% longest prefix and 15%
remove. Longest-prefix probes extend three in four key indices with `/more`.
There are 32,768 scan queries per profile including a missing prefix, the
empty prefix, exact matches and prefixes that end inside an edge.
`corpus.sha256` covers the inputs and all expected outputs.

## Work and checks

Each profile runs with u64 and String values. Each row starts with a new trie.
Build inserts all keys. Mixed starts from the bulk build. Full and stop16
each query the bulk trie, visiting all values or at most the first 16.
An operation is an insertion, a mixed trace step or a single prefix query.

Both sides preload keys, probes, values and result capacity. The Rust trie owns
the whole key, so each insert consumes a prebuilt Vec. The Hirsel trie copies
edge labels into its pool. Each public API performs its own key encoding.
`get_ancestor` returns the nearest stored value. Reading the stored key length
gives the byte length in constant time, including zero for an empty match.
`get_raw_descendant` handles mid-edge queries, with no subtree yielding zero
results. Iteration is in unsigned byte order on both sides. No sorting,
second lookup or reconstruction of matched keys is needed in the driver.

The window includes the operations and recording their answers. It excludes
preparation, validation, hashing, printing and dropping the final tree.
The ordered-map oracle uses descending byte-prefix lookups and ordered range
walks. Each value has a distinct positive ID. Strings encode the same IDs as
eight decimal bytes. Reading those bytes as a little-endian u64 is lossless,
and zero denotes absence for either type.

Setup audits both drivers, including strict order of the peer's keys. Every
sample compares each output word and the total length with the frozen oracle
before reporting. This covers previous values, point reads, matched byte
lengths and values, each ordered scan and its count, and final size. After
build and mixed it also checks all ordered values, all point reads and all
prefix counts. The reported digest folds the actual words in order by
multiplying by 31 and adding each word modulo 2^64. The final state transcript
has its own fold, appended as one word.
