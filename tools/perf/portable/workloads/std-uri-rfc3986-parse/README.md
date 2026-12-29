# RFC 3986 URI parsing and resolution

This workload compares `std.uri.parse`, `std.uri.resolve`, `std.uri.decode`, `std.uri.encode` and `std.uri.next_pair` with uriparser 1.0.3 at `fe754ef0d62c882747222c4455cb028b03dca33b`, built using `cc -O3 -DNDEBUG -march=x86-64-v3`.

The corpus contains the RFC 3986 Section 5.4 vectors plus 16,384 deterministic URI, base and reference rows from SplitMix64 seed `0x55524933`. It covers IPv4 and IPv6 hosts, percent-encoded UTF-8 paths, dot segments, 8 to 32 query parameters, scheme and port extraction, and malformed percent, IPv6, scheme and control-byte inputs. `make check` generates the corpus, records SHA-256 digests, and compares parsed spans, resolved bytes, decoded bytes, encoded bytes and query iteration outputs from both engines.

Timed rows preload the generated files and run each operation separately. Process startup, corpus generation, oracle output and hashing are outside the kernel loop.
