# HTTP Priority Structured Fields (`sfv-priority`)

Measures RFC 9218 HTTP Extensible Priority field parsing (`parse_onto`), RFC 9651 Structured Field dictionary validation, and canonical wire formatting (`format` / `field_value`) in `hirsel.ai/http_wire` (`1.0.7`, commit `d515f75f9e50f72f3071fea3e574404d44fc45b7`) against `ngtcp2/sfparse` (`b9673f9c5d010955c9ce310856c22f8d1505383f`).

## Corpus

Generated deterministically by `hirsel/corpus.hirsel` from SplitMix64 seed `0x53465639` (4,096 `(base, raw)` entries per row) and verified against `corpus.sha256`:

- `browser-mix`: shuffled traffic mix spanning compact HTTP/2 and HTTP/3 Priority values (`u=N`, `u=N, i`, `i`, `""`), `i=?0`/`i=?1` forms, response-header overlays onto non-default bases, duplicate-key last-wins overrides, unknown extension members, parameters, and malformed fallbacks.
- `compact-i-false`: compact two-member headers including `u=N, i=?0`, `u=N,i=?0`, `i=?0, u=N`, `i, u=N`, and `u=N, i=?1` overlaid onto non-default bases.
- `unknown-params`: valid RFC 9651 dictionaries carrying unknown members, parameters (`;k=v`), tokens, integers, decimals, and strings that must be syntactically validated before applying `u` and `i`.
- `long-keys-tokens`: long RFC 9651 keys and token values (16..64+ bytes) exercising SIMD key/token scanning.
- `long-strings`: long quoted strings (32..256 bytes) with `\"` and `\\` escapes across 32-byte block boundaries.
- `inner-lists`: RFC 9651 inner lists (`(...)`) with member and inner-list parameters, including `u=(...)` and `i=(...)` fallback semantics.
- `byte-sequences`: RFC 9651 base64 byte sequences (`:...:`) across 32-byte boundaries with 0, 1, and 2 `=` padding bytes.
- `dates-dispstrings`: RFC 9651 §3.3.7 dates (`@<int>`) and §3.3.8 UTF-8 percent-encoded display strings (`%"..."`).
- `malformed`: invalid inputs across leading HTAB, uppercase keys, bad escapes, unclosed strings/inner-lists, trailing commas, out-of-range digits (>15 digits, >12+3 decimals), invalid base64 padding, uppercase `%XX` or invalid UTF-8 in display strings, and trailing garbage; all must fall back to `base`.
- `format` (Hirsel-only): canonical RFC 9218 `priority.format` output (`u=N` / `u=N, i`), including urgency clamping above `7`.

## Equal-work engines and oracle

- Both engines build with `x86-64-v3` (`hirsel --release --target-cpu x86-64-v3` and `clang -std=c11 -O3 -march=x86-64-v3 -flto`), read the same pre-generated binary corpus files (`sfv-*.bin`), and report identical `/values` and `/checksum` digests inside the `perf` FIFO window.
- `peer.c` drives `ngtcp2/sfparse` (`sfparse_parser_init`, `sfparse_parser_dict`, `sfparse_parser_inner_list`, `sfparse_parser_param`) through a minimal RFC 9218 dictionary consumer that validates all inner lists and parameters and falls back to `base` on any syntax error.
- `make check` runs `hirsel verify` and `peer verify` across all 36,864 entries in the 9 parsed rows, compares the full output byte-for-byte with `cmp hirsel.out peer.out`, and checks `corpus.sha256` and `sources.sha256`.
