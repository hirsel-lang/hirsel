# `aws-sigv4-sign`

Measures `hirsel.ai/aws_sigv4@1` (canonical request, string to sign, cold and
cached request authorization, query-string presigning, and signature
verification) against `aws-c-auth` 1.2.1 (`24bae874ee6964b56f1ccc9aac6cae220f699907`).

## Running

From an unpacked portable bundle:

```sh
bash hirsel-perf/run --rows aws-sigv4-sign
```

Or prepare and measure separately:

```sh
bash hirsel-perf/run --prepare --rows aws-sigv4-sign
bash hirsel-perf/run --measure --rows aws-sigv4-sign
```

## Equal work

Both engines load the same deterministic binary packs (`corpus.c`, checked
against `corpus.sha256`) before the measurement window, prepare reusable request
and credential state outside the window, and run `rounds` timed passes inside a
`perf_window`. Full SHA-256 output digests are computed once after the window;
inside the window each iteration keeps results alive with a constant-cost
length-and-last-byte fold.

- **Key scope.** `aws-c-auth` derives the four-step HMAC signing key per
  request, while `hirsel.ai/aws_sigv4` caches the daily signing key. Every
  peer-compared signing row (`sign-cold-key`, `presign-get-put-cold`) derives
  the signing key inside the window on both sides; canonicalization rows
  (`canon-*`) compare canonical request plus string-to-sign without HMAC
  (`aws_signing_build_canonical_request` + `aws_signing_build_string_to_sign`);
  cached-key signing (`sign-cached-key`) and verification (`verify-auth`) have
  no direct `aws-c-auth` counterpart and run as Hirsel-only rows without a peer
  ratio.
- **S3 path rules.** `hirsel.ai/aws_sigv4` accepts already-encoded S3 URIs
  without dot-segment normalization or double encoding. The peer configures
  `use_double_uri_encode = 0` and `should_normalize_uri_path = 0`, and all
  corpus paths are already encoded and normalized.
- **Headers.** `hirsel.ai/aws_sigv4` requires caller-sorted headers; on
  unsorted rows (`canon-put-unsorted`), the Hirsel driver sorts a pre-cloned
  unsorted header list per round inside the window so both sides sort and emit
  identical signed header lists.
- **ISA and SHA-256.** Both sides target `x86-64-v3`: Hirsel builds with
  `--release --frozen --target-cpu x86-64-v3`, and `aws-c-auth` plus `peer.c`
  build with Clang `-O3 -DNDEBUG -march=x86-64-v3 -flto` linked against the
  system OpenSSL `libcrypto.so.3` (runtime SHA-NI `sha256rnds2` on capable
  x86-64 hosts, matching Hirsel's runtime `sha256rnds2` block compression).
- **Credentials.** Only the public AWS SigV4 test-suite example credentials
  appear in the corpus.

## Pinned peer sources

Built from exact commits by `build_aws_c_auth.sh` into
`$HOME/.cache/hirsel-bench-peers/aws-sigv4-sign/install`:

| Repository | Commit | Version |
| --- | --- | --- |
| `aws-c-auth` | `24bae874ee6964b56f1ccc9aac6cae220f699907` | 1.2.1 |
| `aws-c-http` | `8aa5c68b2c662d694de322d5440a35b45cfe5172` | 1.3.3 |
| `aws-c-io` | `a7f60214f6ab6201f882569ece32fbe02446b22f` | 1.1.5 |
| `aws-c-compression` | `f6ec4f41d4e7d4d637a2ccf74db37eaf1518ee01` | 1.0.0 |
| `aws-c-sdkutils` | `73b824177cbccd814104a395b59eab638a5c05e5` | 1.0.1 |
| `aws-c-cal` | `236f8fce727775db7481de19ae50ac47a3078af6` | 1.0.0 |
| `aws-c-common` | `c196c71b2b5dcfae842ef3b78d171657473ec93b` | 1.0.8 |
| `s2n-tls` | `f916eceb97f8cb298264b1fedfbe6bca9813c9df` | pinned |

## Vendor store

This workload pins `hirsel.ai/aws_sigv4` to Git commit
`86bf20fb12432afa43b528ebba7472b5c7945b75` in its own local `vendor/` store so
`core/vendor` remains on the published release until `1.0.7` is published.

## Inputs

`corpus.c` generates ten deterministic packs (`corpus.sha256`):

- `s3-get.pack` (256 requests): small S3 `GET` requests with 5 headers.
- `put-sorted.pack` / `put-unsorted.pack` (256 requests each): S3 `PUT`
  requests with 8–24 mixed-case headers and untidy spaces/tabs.
- `list-query-sorted.pack` / `list-query-unsorted.pack` (256 requests each):
  `ListObjectsV2`-style requests with 10–32 query parameters including
  duplicate keys.
- `long-path-headers.pack` (128 requests): deep paths and long header values
  with interior whitespace runs.
- `sign-cold.pack` (256 requests): full `Authorization` header signing with
  cold daily key derivation.
- `presign-cold.pack` (256 requests): presigned `GET` and `PUT` URLs with
  session tokens and cold daily key derivation.
- `sign-cached.pack` (256 requests, Hirsel-only): `authorize` reusing a daily
  `SigningKeys` snapshot.
- `verify.pack` (256 requests, Hirsel-only): `verify` over an even mix of
  valid signatures and tampered signature/date/scope/unsigned-header cases.
