# Git pack deltas

Run `bash hirsel-perf/run --rows git-pack-delta` in a portable bundle on x86-64-v3
Linux. Setup needs GCC, make, Rust with edition 2024 support, Git, curl, GNU tar,
gzip and sha256sum. The first run downloads the gitoxide 0.62.0 archive from
GitHub. The Makefile checks the archive's Git commit and the SHA-256 of every
decoder and dependency source before compiling. It keeps the archive and peer
in `$HOME/.cache/hirsel-bench-peers/git-pack-delta`.

The Rust driver includes the upstream crate-private decoder from
`gix-pack/src/data/delta.rs` unchanged. The only dependency is the same
revision's `gix-error` with its default features. Both are MIT OR Apache-2.0.
The driver uses Rust 2021, optimization level 3, fat LTO and one codegen unit.
Hirsel uses the release build of the Git revision in the local workspace lock.
Both builds target x86-64-v3. The workload resolves its packages from `core/vendor`
because the Git package requires Hirsel 0.7.

## Inputs and checks

`corpus.c` generates synthetic text and binary bytes with SplitMix64 seeded
by `0x47504431`. It edits the target directly and encodes the corresponding
Git delta instructions. Each binary file begins with a little-endian u64
case count. Each case holds a length-prefixed base, a u64 hop count and a
length-prefixed program and target for each hop. Lengths are little-endian
u64 values. The manifest covers these files and the separate streams of
bases, programs and expected targets.

| Row | Objects | Hops | Edits |
| --- | ---: | ---: | --- |
| single-copy-small | 768 | 1 | Long copies and short inserts, 64 to 1,024 bytes |
| single-insert-small | 768 | 1 | Short copies and frequent inserts, 64 to 1,024 bytes |
| single-copy-large | 192 | 1 | Long copies, 8 KiB to 2 MiB |
| single-insert-large | 192 | 1 | Frequent inserts, 8 KiB to 2 MiB |
| chain-16 | 128 | 16 | Each hop reads the previous result, 1 to 15 KiB |

Before measurement each engine checks the two header sizes and every byte
of every reconstructed target, including intermediate results. Setup also
checks an empty base, an empty result and six damaged programs covering a
truncated header, out-of-bounds copy, reserved zero opcode, short result,
extra instruction and excessive promised length. Gitoxide's slice API
leaves validation of the declared source size to the caller. The driver
checks that size and applies the same 2 MiB object limit as Hirsel.

## Window

Each engine preloads the immutable bases and programs and reserves two
destinations per object. A round decodes the sizes and applies the instructions
with `git.delta.apply_into` or gitoxide's `decode_header_size` and `apply`.
The chain alternates the destinations. Programs are already inflated and in
dependency order. The denominator counts bytes written at every hop in every
round. File access, inflation, allocation of the destinations, validation
against the oracle and hashing are outside the counter window. After timing,
each engine checks its final destinations byte for byte and reports FNV-1a
over their contents in object order.
