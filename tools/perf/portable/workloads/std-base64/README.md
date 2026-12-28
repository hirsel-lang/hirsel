# std-base64

Measures `std.base64` RFC 4648 standard padded and URL-safe unpadded Base64 encoding and strict decoding against pinned `simdutf 7.3.0` (`02111c468e44823cbfbfaba9cc2a48050dca57fa`, compiled with `c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17` using the `haswell` AVX2 implementation).

## Corpus and Oracle

- Binary payloads of `0, 1, 2, 3, 15, 16, 17, 63, 64, 65, 1024, 65536`, and `16777216` bytes generated from SplitMix64 seed `0x42363431` (covering all 256 byte values).
- Canonical whitespace-free RFC 4648 standard padded, standard unpadded, and URL-safe unpadded streams for every payload size.
- 34 strict malformed inputs covering bad alphabet bytes (short and SIMD-length), non-canonical trailing bits (2-char and 3-char tails), truncated lengths, and misplaced padding, verified to reject identically on both Hirsel and `simdutf`.
- 6 embedded-whitespace inputs verified separately: Hirsel strictly rejects all embedded whitespace while `simdutf`'s default mode skips ASCII whitespace.
- Every input SHA-256 digest is pinned in `corpus.sha256`.

## Timed Rows

Each timed row preloads immutable inputs and preallocates reusable output buffers of equal capacity outside the `perf` window, then times the codec loop only:

- `encode-std-{1k,64k,16m}`: `std.base64.encode` vs `simdutf::binary_to_base64(..., base64_default)`
- `encode-url-{1k,64k,16m}`: `std.base64.encode_url_unpadded` vs `simdutf::binary_to_base64(..., base64_url)`
- `decode-std-{1k,64k,16m}`: `std.base64.decode` vs `simdutf::base64_to_binary(..., base64_default, strict)`
- `decode-url-{1k,64k,16m}`: `std.base64.decode_url_unpadded` vs strict unpadded `simdutf::base64_to_binary(..., base64_url, strict)`
