# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).
No third-party source code or native archives are vendored.

The laws use examples from RFC 7515 and RFC 8555 and documented request and response shapes
from the Amazon Route 53 and Cloudflare DNS APIs.

The pki package follows RFC 5280, RFC 2986, RFC 2985, RFC 8410 and ITU-T X.690. While
designing it we read the certificate builders of
[rcgen](https://github.com/rustls/rcgen) (MIT OR Apache-2.0, commit 710d822) and Go's
[`crypto/x509`](https://github.com/golang/go/tree/master/src/crypto/x509) (BSD-3-Clause,
commit 203c30e) for their extension encodings and defaults. No code was copied from
either. The pki laws reuse the OpenSSL and Python `cryptography` reference vectors from
the std `x509_build` laws of [Hirsel](https://github.com/hirsel-lang/hirsel) (MIT).

The pki vector tables hold public test data:

- `pki/path_vectors.hirsel` and `pki/reading_vectors.hirsel`: cases of
  [x509-limbo](https://github.com/C2SP/x509-limbo), commit
  `5a527272010712a5f27ba70eaacb3cc3e72f30cd`, under Apache-2.0
  ([LICENSE-APACHE-2.0](LICENSE-APACHE-2.0)). Some of its certificates come from the
  BetterTLS name-constraint suite. The certificates are re-encoded as tables. What they
  contain is the output of Python `cryptography` 41.0.7.
- `pki/path_vectors.hirsel`: cases of the NIST
  [Public Key Interoperability Test Suite](https://csrc.nist.gov/projects/pki-testing),
  `PKITS_data.zip` with SHA-256
  `592f66030d2eff80fced7ad022e197d96b7ee4ccce7da9df9c9b2007b1665665`, a work of the United
  States government.
- `pki/signature_vectors.hirsel`: `ecdsa_secp256r1_sha256_test.json`,
  `ecdsa_secp256r1_sha256_p1363_test.json` and `ed25519_test.json` of
  [Wycheproof](https://github.com/C2SP/wycheproof), commit
  `cb2308fa39a7451e03405ef4796d62dc9924d82d`, under Apache-2.0, re-encoded as tables. The
  Ed25519 rows marked "acceptable" allow either answer and are left out.

The path table leaves out:

- x509-limbo's `online` cases, which hold certificates of real sites, and its `pathological`,
  ML-DSA and BetterTLS paths;
- CRLs, certificate policies and DSA, which `std.x509_key.verify_chain` does not support;
- valid paths it refuses: name constraints on directory names, email addresses and URIs, a
  CA as the leaf, a self-issued CA over the path length, and issuer names that match only
  after case, space or string-type folding;
- paths it accepts that only the CA/Browser Forum rules or a stricter reading of RFC 5280
  refuse: key identifiers, odd serials, weak keys, common names, and extensions or expiry of
  a trust anchor;
- cases tracked as toolchain findings.

The Public Suffix List data is distributed under the license in [certs/LICENSE-PSL](certs/LICENSE-PSL).

RFC 8555 §7.4 covers order finalization. The law `rfc8555_finalize_recovery_traces` replays 18 terminal traces against a scripted CA.
The model in `acme/proofs/Finalize.tla` emits the expected traces with TLC 1.7.4
(tla2tools.jar SHA-256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`).
From `acme/proofs` run `java -cp /path/to/tla2tools.jar tlc2.TLC -workers 2 Finalize`.
