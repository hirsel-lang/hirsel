# X.509 server paths

The portable runner exercises the verifier in `core/std/x509_chain.hirsel`.
The standard library publishes that file under `std.x509_key`. The standalone
leaf parser and signature check come from the frozen `hirsel.ai/pki@2` package
in `hirsel-lang/certs` at `0b04406d3bec8aa4762bb4d8c95862d9f7ea2d6d`.
The peer is rustls/webpki 0.103.17 at
`7d4f8d83cc13d3f4169ef774aebb6319a376e000` with ring 0.17.14.

## Frozen inputs

Both drivers read `corpus.txt`. After the seed, 64 lines each hold one
distinct DER trust anchor in hex. Each remaining line has a control label,
server name, Unix milliseconds, a zero-based anchor index for direct leaf
signature checks, then one to three hex certificates in leaf-first order.
The path builder always receives the entire trust store. The unknown issuer
is outside that store. Its leaf still has a checkable immediate issuer.

The fixture was signed offline with Python cryptography 46.0.3 using
Ed25519 and deterministic ECDSA with P-256 and SHA-256. SplitMix64 started
at `0x58353039`. Each certificate used four successive big-endian words for
synthetic key material and one for the serial. The 64 roots alternate algorithms.
Eight groups alternate algorithms for the 16 cases below. For ordinary paths
one word selects a root pair modulo 28. The last eight anchors each permit
only the DNS subtree `.allowed.test`. One final word per case orders the
128 distinct leaves by ascending value. Only public certificate bytes are stored.

| Cases per group | Expected outcome |
| --- | --- |
| DNS alias at notBefore, IPv4 at notAfter, IPv6, permitted subtree, four-certificate path | accept |
| One second past or before validity | expired or not-yet-valid |
| Wrong DNS, IPv4 or IPv6 identity | name-mismatch |
| Untrusted hierarchy | unknown-issuer |
| Changed signature, non-CA issuer, intermediate pathLen zero with a subordinate CA, excluded DNS name, client-only EKU | invalid |
| Seven bytes truncated, redundant leading zero in the DER sequence length | invalid |

The fixed times are whole seconds. A four-certificate path counts its trust
anchor. The limit under test is on an intermediate because a trust anchor's
pathLen does not constrain the path in these APIs.

## Oracle and measurement

`make check` in the setup directory compares the 128 ordered results against
`answers.txt` and each other, including names and times. The final line holds
SHA-256 of concatenated chain DER, concatenated anchor DER, the full input
file including configuration, and NUL-terminated category names in case order.
The corpus has 40 accepts and 88 refusals. The peer checks the detailed webpki
errors before mapping them to the shared categories. Unexpected errors fail.
Hirsel exposes a single Invalid for the last two groups of failures in the table.
A matching Invalid alone cannot distinguish their underlying causes.

The standalone PKI parser rejects a critical NameConstraints extension as
Unsupported. The full standard-library verifier handles it. The separate
signature oracle uses `std.x509_key.read` for the issuer key and
`pki.verify_certificate` on all 112 well-formed leaves, including eight
wrong signatures. That oracle and all input hashing run outside the counters.

Use the existing portable runner with `--rows x509-pki-chain-verify`. Setup
builds the release drivers for x86-64-v3. The first peer build can fetch
the archives in `sources.sha256`. They can also be staged under
`~/.cache/hirsel-bench-peers/x509-pki-chain-verify` for offline use.
The peer uses rustc edition 2021, opt-level 3, fat LTO and one codegen unit.
The runner pins both engines to the same CPU and controls the counting window.

- `setup_ns` reports input loading, hex decoding and hashing separately per invocation.
- `parse` times 128 passes of standalone leaf decoding and checks the ordered
  success bits. Both borrow from the DER, but PKI checks more:
  see [parse](#what-parse-compares).
- `anchors` times 256 passes over 64 roots. Hirsel copies each subject and key
  and builds a subject index. Webpki borrows both and constructs a vector.
- `verify` times four passes over all 128 chains with preloaded immutable DER
  and parsed anchors. This includes path construction, server EKU, constraints,
  validity, signature checks and DNS or IP SAN verification.

Each row hashes its measured outputs after disabling counters and divides by
the actual number of leaves, anchors or chains across all passes. Verification
codes in order from zero are accept, expired, not-yet-valid, name-mismatch,
unknown-issuer and invalid. Hashes in `workload.json` pin every measured row.

## What parse compares

`EndEntityCert::try_from` finds the names, validity, public key and extension
values of a certificate and leaves their contents unread until a later call
needs them. `pki.parse_certificate` refuses a certificate when any of these is
malformed, and also checks that an ECDSA signature is a DER sequence of two
integers. The row keeps those checks, because callers rely on them.

Medians of nine interleaved samples on a busy i9-13900, per leaf:

| Parser | Cycles | Instructions |
| --- | ---: | ---: |
| PKI 1.0.1, which copied every field | 3,539 | 7,417 |
| PKI 2.0.0 | 2,207 | 4,634 |
| PKI 2.0.0 without the checks webpki leaves out | 878 | 2,204 |
| webpki | 814 | 2,234 |
