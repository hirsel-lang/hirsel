# X.509 public key extraction

[Standard library](../API.md). [Operations](../x509_key.hirsel).

`std.x509_key.read(der)` reads the `subjectPublicKeyInfo` of one DER certificate.
It returns `P256(point)` or `P384(point)` for `id-ecPublicKey` with the matching
named curve and a 65-byte or 97-byte uncompressed SEC 1 point, respectively.
Both points start with `0x04`. For `id-Ed25519` with absent parameters it
returns `Ed25519(key)`, a raw 32-byte public key.

`std.x509_key.spki_range(der)` returns the half-open byte range of the whole
DER SubjectPublicKeyInfo, including its tag and length, or `None` on malformed
certificate framing. It can locate the field regardless of its key algorithm.

`std.x509_key.dns_names(der)` returns the `dNSName` entries of the
certificate's `subjectAltName` extension in order, an empty list when the
certificate has no extensions, or `None` on malformed framing, extensions outside
a version 3 certificate, a `critical` flag that is not DER, a second
`subjectAltName`, or a name that is not an IA5String or holds a NUL (RFC 5280
§4.1.2.1, §4.2 and §4.2.1.6).

`Invalid` covers malformed framing, including non-minimal lengths and trailing
bytes, and unsupported key encodings. The reader treats other certificate field
contents as opaque. Point coordinates are returned as encoded.

`verify_issuer(chain, pin, now)` checks an ordered DER server chain against
the pinned direct issuer key. It checks each link's issuer name, signature,
validity at Unix millisecond `now`, CA constraints and TLS key usage, and
returns the direct issuer's SHA-256 SPKI digest and earliest expiry. Supported
signatures are ECDSA P-256 with SHA-256, ECDSA P-384 with SHA-384 and Ed25519.
Unsupported signatures, name constraints and unknown critical extensions
fail closed. The trust decision rests on the direct issuer pin. This check
does not establish public trust or check revocation. The caller must match
the leaf SAN separately.

## TLS certificate paths

`AnchorSet` is an opaque immutable set of parsed X.509 trust anchors (v1 or v3
subject, SPKI, and optional name constraints; unknown critical extensions on
anchors are ignored; distrusted SPKIs are rejected during verification rather
than loading).

- `anchors_from_der(certs)` parses DER certificates strictly, failing closed
  with `Invalid` on any unparsable certificate.
- `anchors_from_der_parsable(certs)` skips unparsable entries and returns
  `(anchors, skipped)`.
- `anchors_from_pem(bundle)` parses a PEM bundle strictly, failing closed on
  malformed PEM, non-`CERTIFICATE` blocks, or unparsable DER.
- `anchors_from_pem_parsable(bundle)` skips malformed blocks, non-`CERTIFICATE`
  labels, and unparsable DER, returning `(anchors, skipped)`.
- `anchor_count(roots)` returns the number of anchors in `roots`. Callers
  requiring at least one anchor (such as custom `Roots(PEM)`) reject count 0.

`verify_chain(chain, roots, purpose, now_ms)` returns `Result[(), CertFailure]`.
Pass a DER leaf followed by untrusted candidate intermediates in any order.
Supply the trusted `AnchorSet` separately. An anchor contributes its subject,
public key and name constraints. Its self-signature and lifetime do not
establish trust. An anchor whose `keyUsage` is present without `keyCertSign`
issues nothing: it verifies only itself, as a pinned self-signed leaf. A
certificate sent by the peer never adds an anchor.

Use `ServerName(name)` to check server authentication and a DNS or IP SAN.
A wildcard covers one leftmost DNS label with at least two following labels.
IP addresses must match an iPAddress SAN. There is no common-name fallback.
`ClientAuth` checks the client purpose. The caller must separately select
and authorize a client identity.

`now_ms` is Unix milliseconds UTC, floored to whole seconds (`now_ms / 1000`)
and compared inclusively against `notBefore..=notAfter` (RFC 5280 and
`rustls-webpki` boundary semantics). The verifier checks every signature to an
explicit anchor, validity, basic constraints, path length, EKU and name
constraints over subordinate SANs (plus implicit `directoryName` rejection when
constrained). A `keyUsage` extension must assert `keyCertSign` on an
intermediate (RFC 5280 §6.1.4 (n)) and `digitalSignature` on the leaf, whose key
signs the handshake in every supported TLS mode (RFC 8446 §4.4.2.2 and RFC 5246
§7.4.2). An absent `keyUsage` restricts nothing. Critical extensions the
verifier does not process fail closed, including critical `cRLDistributionPoints`
and certificate timestamps, whose non-critical forms are ignored. Unsupported
name-constraint forms fail closed only when a
matching name form appears on a subordinate certificate, including an
`emailAddress` in the subject of one without a `subjectAltName`. Supported signatures
are ECDSA P-256 and P-384 (SHA-256, SHA-384, SHA-512), Ed25519, RSA PKCS#1 v1.5
(SHA-256, SHA-384, SHA-512, NULL or absent parameters), and RSA-PSS (SHA-256,
SHA-384, SHA-512, MGF1 with the same hash and salt length equal to hash length)
for RSA encryption keys of 2048 to 8192 bits. Other signature pairs fail closed.

The search admits up to six intermediates, 100 signature checks, 200000
candidate visits and 250000 name-constraint comparisons. Certificates are
limited to 65535 bytes. Exhaustion cannot establish a path. Missing leaf
gives `Absent`, missing trust gives `UnknownIssuer`, time failures give
`NotYetValid` or `Expired`, a server identity mismatch gives `NameMismatch`,
and failed signature, purpose or path checks give `Invalid`.

This offline check has no network or trust-store access. It does not check
revocation, prove possession of a leaf key, issue TLS evidence or replace
the platform verifier.
