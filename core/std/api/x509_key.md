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
