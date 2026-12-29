# IP routing and address text

`ip-cidr-lpm-trie` compares `hirsel.ai/ip` with Rust `prefix-trie` 0.10.2
and `std::net::IpAddr`. The Makefile checks the crate archives and the
upstream commit `1f70b4d9467e45e0fb34287a7d87bc0b15b56b9d` before compiling
the default ipnet configuration. Rust uses edition 2021, optimization level
3, fat LTO and one codegen unit. Both builds target x86-64-v3. The engines
use their ordinary bounds checks and allocators.

Run `bash hirsel-perf/run --rows ip-cidr-lpm-trie` from a portable bundle.
Setup needs rustc, make, curl, tar, sha256sum and access to static.crates.io
on the first run.

## Inputs

`generate.rs` generates synthetic data from SplitMix64 seed 0x49504c50.
`corpus.sha256` pins the resulting files. The generator and its outputs
use this repository's license. No external routing dump is needed.

* Each network record holds the low 32 or 128 bits of a little-endian
  16-byte address, a length byte and a little-endian u32 route ID.
  100,000 IPv4 and 50,000 IPv6 distinct canonical prefixes include
  overlapping subnets. The length distributions favor /24 and /48.
  Only sixteen IPv4 /8s are eligible so that uncovered space remains.
* Each family has 65,536 uniform and 65,536 Zipf queries. Four draws
  in five choose a route then randomize its host bits. The rest draw
  from the full address space. Uniform samples the entire route list,
  Zipf samples 1,024 hot routes by an integer harmonic CDF. Only the
  Zipf lookup table has an extra /0, with ID 4294967295. Zero means no
  match. The independent stream visits the file in order. The chain
  visits index `(i ^ previous_answer) & 65535`, starting with zero.
* The private IPv4 rows use a separate table of 1,000 distinct /24s
  inside 10.0.0.0/8. The generator draws the networks in random order
  and chooses 65,536 independent queries by drawing a stored route
  uniformly and filling its host byte. The build starts from empty on
  each pass. The lookup stream uses that same table with no default.
* Each family has 4,096 valid and 4,096 malformed literals. The common
  grammar rejects zones, leading decimal zeros and extra separators.
  RFC 4291 section 2.2 mixed tails preserve all 128 bits. The mapped
  address `::ffff:192.0.2.1` remains IPv6. RFC 5952 output uses lowercase
  and leftmost longest zero compression. Parsing never resolves names.

## Windows and checks

Both sides prepare native prefix and host objects, input strings and
result capacity before enabling counters. Each pass over a lookup stream
stores the u32 answers. Parsing retains the address or rejection, and
formatting retains each string. The timer stops before serialization,
digesting, output and dropping the results.

Sorted and shuffled builds start with empty tables and use the same
insertion order and values. The small build repeats with 64 shuffled
routes. Removal deletes the first 10,000 shuffled routes from a fully
built table per family. Setup checks the returned IDs and replays both
query files on the remaining table without an extra default route.

Setup compares both complete logs byte for byte and verifies their
SHA-256 against `answers.txt`. Build logs include every exact value in
input order. The drivers also verify table size. Route answers are
little-endian u32s. Parsed answers use tag 0 for rejection or tag 4 or
6 followed by network-order bytes. Formatted answers end in newlines.
Every measured sample checks operation count and the ordered, wrapping
64-bit fold `acc = acc * 31 + byte` over the same output representation.
