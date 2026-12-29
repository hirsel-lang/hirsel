# Public Suffix List registrable-domain lookup (`certs-psl-match`)

Compares pure-Hirsel Public Suffix List registrable-domain lookup (`hirsel.ai/psl`:
`registered_offset`, `registered`, and `domain_bucket`) against `rockdaboot/libpsl`
`0.23.3` (`c486db8d221cbac55f87508d4da4db4497760997`, compiled with
`clang -std=c11 -O3 -march=x86-64-v3 -flto`, built-in DAFSA with no external IDNA
library).

## Shared snapshot and equal work

Both sides compile their embedded suffix table from the same pinned snapshot
`public_suffix_list.dat` (`publicsuffix/list@54a1e28ea37f29a8e4fdcc3d68efd9249b428b11`,
SHA-256 `348a1a96b2f6c11fcb3fcc49ffd1a82b2511fd99a8ab2c5a0ec91bd0c3b13b6c`, 10,534 rules:
10,526 suffixes + 8 exceptions, 324 wildcards, ICANN + private sections). The peer build
never uses libpsl's `list` submodule; it generates `suffixes_dafsa.h` directly from
`public_suffix_list.dat` via `psl-make-dafsa` and checks the exact rule counts before
timing.

Both sides hold UTF-8 and `xn--` spellings of international rules in their table so lookup
does not run Punycode. The timed window keeps results alive with an O(1) fixed fold per
lookup (length, offset, first and last byte); full byte-by-byte output digests run once
per row outside the timed window and are checked for exact equality on every row.

## Rows

- `plain`: lowercase ASCII hostnames across single- and multi-label suffixes (`registered_offset` vs `psl_registrable_domain`).
- `capitals`: mixed-case ASCII hostnames (`registered` vs `psl_str_to_utf8lower` + `psl_registrable_domain`).
- `deep`: 6–8 label hostnames (`registered_offset` vs `psl_registrable_domain`; capped at 8 dots so libpsl's 8-dot limit matches the PSL algorithm).
- `wild-excl`: wildcard and exception rules (`*.ck`, `!www.ck`, `*.kobe.jp`, `!city.kobe.jp`, etc.).
- `idn-utf8`: lowercase NFC UTF-8 internationalized hostnames.
- `idn-punycode`: `xn--` Punycode-encoded internationalized hostnames.
- `unregistrable`: bare TLDs, bare multi-label suffixes, and empty/leading-dot names returning `None`/`NULL`.
- `random-cold`: shuffled names touching rules across the full table.
- `registered-owned`: owned-string result form (`registered` vs `psl_registrable_domain` + owned C string copy).
- `domain-bucket`: ACME rate-limit key `domain/<etld+1>` stripping optional leading `*.` and trailing `.` with ASCII case-folding.

## Documented divergences excluded from ratios

- Control characters, spaces, and `|` inside labels: `hirsel.ai/psl` rejects them; `libpsl` passes them through unchecked.
- Hostnames with more than 8 dots: `libpsl` inspects at most the last 8 dots; `hirsel.ai/psl` scans the full hostname.
- Wildcard base `foo.bar` when only `*.foo.bar` exists: under the PSL formal algorithm `foo.bar` has too few labels to match `*.foo.bar` and matches implicit `*`; `libpsl` treats `foo.bar` itself as a public suffix.

## License

The PSL snapshot `public_suffix_list.dat` is distributed under the Mozilla Public License
2.0 (`LICENSE-PSL`).
