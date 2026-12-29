# JWS, JWK and JWT

[API overview](../API.md). [Operations and contracts](../jwt.hirsel). [HMAC](hmac.md#secret-keys).
[Base64](base64.md). [JSON](json.md). [TLS and secrets](../../../docs/spec/tls.md#tls-5-secrets).

`std.jwt` verifies and signs JWS compact tokens
([RFC 7515](https://www.rfc-editor.org/rfc/rfc7515)) and JWTs
([RFC 7519](https://www.rfc-editor.org/rfc/rfc7519)), reads verification keys from
JWKs and JWK Sets ([RFC 7517](https://www.rfc-editor.org/rfc/rfc7517)), and computes
JWK thumbprints ([RFC 7638](https://www.rfc-editor.org/rfc/rfc7638),
[RFC 8037](https://www.rfc-editor.org/rfc/rfc8037)). It is built over
`std.base64` (URL alphabet, unpadded, strict), `std.json`, `std.sha256`, the
`Secret[Bytes]` HMAC sink and the core `ed25519`, `p256`, `p384` and `rsa` verifiers.

```
pub type Alg: key = Hs256 | EdDsa | Es256 | Rs256 | Hs384 | Hs512 | Es384 | Ps256
pub type KeySelection: key = UniqueKid | TryCandidates
pub type CryptoOptions: shareable + send {
    ed25519: ed25519.VerifyOptions, rsa: rsa.VerifyOptions
}
pub type Allow: shareable + send {
    first: Alg, rest: List[Alg], selection: KeySelection, max_token: u64,
    crypto: CryptoOptions
}
pub type Claim: send = Iss | Aud | Exp
pub opaque type PublicKey: shareable + send
pub opaque type PublicKeys: shareable + send
pub opaque type HmacKey: send
pub opaque type HmacKeys: send
pub type Error: send = Malformed(Fault) | UnsupportedAlg | UnsupportedCrit | WrongKey
    | BadSignature | Expired | NotYetValid | Mismatch(Claim) | NoKey | AmbiguousKey
    | BadKey | UnsupportedKey | PrivateKey | Denied | Sign(KeyError)
pub fn alg_name(a: Alg) -> String noalloc
pub fn parse_alg(s: String) -> Option[Alg] noalloc
pub fn crypto_defaults() -> CryptoOptions noalloc
pub fn allow(a: Alg) -> Allow noalloc
pub fn allow_many(first: Alg, take rest: List[Alg]) -> Allow noalloc
pub fn allow_with_options(a: Alg, take options: CryptoOptions) -> Allow noalloc
pub fn allow_many_with_options(first: Alg, take rest: List[Alg], take options: CryptoOptions) -> Allow noalloc
pub fn with_alg(take k: HmacKey, alg: Alg) -> Result[HmacKey, Error] noalloc
pub fn p256_key(x: Bytes, y: Bytes) -> Result[PublicKey, Error]
pub fn p384_key(x: Bytes, y: Bytes) -> Result[PublicKey, Error]
pub fn public_with_kid(take k: PublicKey, take kid: String) -> PublicKey noalloc
pub fn public_with_alg(take k: PublicKey, alg: Alg) -> Result[PublicKey, Error] noalloc
pub fn public_kid(k: PublicKey) -> Option[String]
pub fn public_alg(k: PublicKey) -> Option[Alg] noalloc
pub fn peek_header(token: String) -> Result[Header, Error]
pub fn peek_header_with_limit(token: String, max_token: u64) -> Result[Header, Error]
pub fn signer_with_limit(take s: Signer, max_token: u64) -> Signer noalloc
pub fn verify_jws_public(token: String, accept: Allow, k: PublicKey) -> Result[Jws, Error]
pub fn verify_jws_public_set(token: String, accept: Allow, keys: PublicKeys) -> Result[Jws, Error]
pub fn verify_jws_with(
    token: String,
    accept: Allow,
    verify: scoped fn(Header, Bytes, Bytes) -> Result[bool, Error],
) -> Result[Jws, Error]
pub fn jws_claims(take verified: Jws) -> Result[Jwt, Error]
pub fn verify_jwt_public(token: String, r: Rules, keys: PublicKeys) -> Result[Jwt, Error]
pub fn verify_jws_hmac(token: String, accept: Allow, k: HmacKey) -> Result[Jws, Error]
pub fn verify_jws_hmac_set(token: String, accept: Allow, keys: HmacKeys) -> Result[Jws, Error]
pub fn verify_jwt_hmac(token: String, r: Rules, keys: HmacKeys) -> Result[Jwt, Error]
pub fn sign_jws(s: Signer, mut out: String, header: String, payload: Bytes) -> Result[(), Error]
pub fn sign_jwt(s: Signer, mut out: String, claims: String) -> Result[(), Error]
pub fn sign_jws_with(
    alg: Alg,
    max_token: u64,
    mut out: String,
    header: String,
    payload: Bytes,
    sign: scoped fn(Bytes) -> Result[Bytes, Error],
) -> Result[(), Error]
pub fn sign_jwt_with(
    alg: Alg,
    max_token: u64,
    kid: Option[String],
    mut out: String,
    claims: String,
    sign: scoped fn(Bytes) -> Result[Bytes, Error],
) -> Result[(), Error]
pub fn jwk_public(text: String) -> Result[PublicKey, Error]
pub fn jwks_public(text: String) -> Result[PublicKeys, Error]
pub fn jwks_public_with_limit(text: String, max_bytes: u64) -> Result[PublicKeys, Error]
pub fn jwk_hmac(text: String) -> Result[HmacKey, Error]
pub fn jwks_hmac(text: String) -> Result[HmacKeys, Error]
pub fn jwks_hmac_with_limit(text: String, max_bytes: u64) -> Result[HmacKeys, Error]
pub fn public_keys(take keys: List[PublicKey]) -> PublicKeys
pub fn hmac_keys(take keys: List[HmacKey]) -> HmacKeys
pub fn public_len(keys: PublicKeys) -> u64 noalloc
pub fn hmac_len(keys: HmacKeys) -> u64 noalloc
pub fn find_public_by_kid(keys: PublicKeys, kid: String) -> Result[PublicKey, Error]
pub fn filter_public(keys: PublicKeys, kid: Option[String], alg: Option[Alg]) -> PublicKeys
pub fn canonical_jwk(text: String) -> Result[String, Error]
pub fn jwk_thumbprint(text: String) -> Result[String, Error]
pub fn public_thumbprint(k: PublicKey) -> String
```

## Algorithms

| `Alg` | Name | Verify | Sign |
|---|---|---|---|
| `Hs256` | `HS256` | `secret.jws_hmac_verify`, 32-byte tag | `secret.jws_hmac_sign`, key at least 32 bytes |
| `Hs384` | `HS384` | `secret.jws_hmac_verify`, 48-byte tag | `secret.jws_hmac_sign`, key at least 48 bytes |
| `Hs512` | `HS512` | `secret.jws_hmac_verify`, 64-byte tag | `secret.jws_hmac_sign`, key at least 64 bytes |
| `EdDsa` | `EdDSA` (Ed25519 only, [RFC 8037](https://www.rfc-editor.org/rfc/rfc8037)) | `ed25519.verify_with_options`, 64-byte signature | `secret.sign` (`sign(ed25519)`, PKCS#8) |
| `Es256` | `ES256` | `p256.verify`, 64-byte P1363 `r‖s` | `secret.sign` (`sign(p256)`, PKCS#8) |
| `Es384` | `ES384` | `p384.verify`, 96-byte P1363 `r‖s` | verification only (`UnsupportedAlg`) |
| `Rs256` | `RS256` | `rsa.verify_with_options` with PKCS#1 SHA-256, signature as long as `n` | `secret.sign` (`sign(rs256)`, PKCS#8) |
| `Ps256` | `PS256` | `rsa.verify_with_options` with PSS SHA-256, signature as long as `n` | verification only (`UnsupportedAlg`) |

`RS384`, `RS512`, `PS384`, `PS512`, `ES512` and signing for `Es384`/`Ps256` follow [core Open item 3](../../../docs/spec/core.md).

## Crypto profiles

`allow` and `allow_many` carry the strict profile returned by `crypto_defaults`. It uses
`ed25519.Strict`, RSA `min_modulus_bits: 2048`, `max_modulus_bits: 8192`,
`max_exponent: 0xffffffff`, PKCS#1 `allow_missing_null: false` and digest-length PSS
salts (`PssDigest`). Use `allow_with_options` or `allow_many_with_options` to carry an
explicit `CryptoOptions` profile through direct, JWK and JWK Set verification. The
Ed25519 profile may be `Strict` or `Zip215`. RSA profiles select inclusive modulus
limits and an exponent ceiling, and may opt into a missing PKCS#1 `NULL` or an exact
PSS salt length. The key readers retain structural checks only. They require a 32-byte
Ed25519 key or a canonical unsigned, nonempty, odd RSA modulus and exponent with
`e >= 3`. Signature length is checked against the modulus before RSA verification.

## Invariants

Each invariant is a property of the types, not a caller's discipline.

1. **Explicit allowlist, no `none`.** Every verification takes an `Allow`, which holds at
   least one `Alg` by construction. `Alg` has no `none` variant, so a header naming `none`
   (or any other name) gives `UnsupportedAlg` before a key is touched. An algorithm missing
   from the allowlist gives `UnsupportedAlg` too.
2. **Keys carry their family.** A `PublicKey` is opaque and built only by `ed25519_key`,
   `p256_key`, `p384_key`, `rsa_key`, `jwk_public` or `jwks_public`; an `HmacKey` only by
   `hmac_key`, `jwk_hmac` or `jwks_hmac`. The public and HMAC verifiers take only their own
   key type, so an RSA public key can never be used as an HMAC key, the RFC 8725 §2.1
   confusion. Each key also records its family (RSA, EC P-256, EC P-384 or OKP) and, from a
   JWK `alg`, `public_with_alg` or `with_alg`, an optional pinned algorithm. A header whose algorithm is
   of another family, or differs from the pin, gives `WrongKey`.
3. **Constant-time MAC.** The runtime checks HMAC tags against `Secret[Bytes]` keys.
   It requires the key minimum in the table for both signing and verification.
   An undersized key gives `BadKey`. Signing requires the `mac` use. A JWK `oct`
   key is sealed with the `verify` use only.
4. **Time and audience.** `Rules` holds `now_secs` and `leeway_secs`; the module reads no
   clock. With `t = now_secs`:
   - `exp ≤ t − leeway` gives `Expired` (so a token is valid up to `exp + leeway − 1`).
   - `nbf > t + leeway` or `iat > t + leeway` gives `NotYetValid`.
   - A missing `exp` when `require_exp` is set gives `Mismatch(Exp)`.
   - `iss` must equal `Rules.iss` when that is set (`Mismatch(Iss)`).
   - `aud` must be a string or an array of strings when present. `Rules.aud: None`
     skips audience comparison. `Some(expected)` requires membership and gives
     `Mismatch(Aud)` for a missing, empty or nonmatching list. The claims retain the
     decoded audiences either way.
   Leeway is added to the trusted clock with saturation, so no claim value can overflow it.
   NumericDate values must be non-negative integers; fractions and negatives are `Malformed(Json)`.
5. **Key selection.** `allow` and `allow_many` default to `UniqueKid`. A token with a
   `kid` selects its unique matching key. Without a `kid` the set must have one key.
   Multiple candidates give `AmbiguousKey` and no candidates give `NoKey`.
   For rotation, set `accept.selection = TryCandidates` or `rules.allow.selection = TryCandidates`.
   Verification tries matching keys in order, or the whole set if the token omits `kid`.
   It skips incompatible families and algorithm pins and stops at the first valid signature.
   No compatible key gives `WrongKey` and failed signatures give `BadSignature`.
6. **Parsing and size.** `Allow.max_token` defaults to `DEFAULT_MAX_TOKEN` (64 KiB).
   `signer_with_limit`, the `max_token` argument to callback signers and
   `peek_header_with_limit` choose the same inclusive byte limit for their operations.
   A token has exactly three
   segments. Each segment is canonical unpadded base64url: padding, other alphabets and
   nonzero trailing bits are `Malformed(Encoding)`. The header must be a UTF-8 JSON object
   with unique member names and an `alg`. Any `crit` gives `UnsupportedCrit`, because this
   module understands no header extension (RFC 7515 §4.1.11). A `b64` value of `false`
   also gives `UnsupportedCrit` (RFC 7797). The `std.json` 128-level limit counts
   containers from the document root. The default JWK Set limit is `DEFAULT_MAX_JWKS`
   (1 MiB). `jwks_public_with_limit` and `jwks_hmac_with_limit` take an inclusive byte
   limit for the complete input, including whitespace. Excess bytes give `Malformed(Size)`.

Errors distinguish malformed input, an unsupported algorithm, the wrong key, a bad
signature, expiry, not-yet-valid and claim mismatch. Signature checks run only after the
header has been fully admitted, and claims are read only after the signature verifies.

## Keys

- `jwk_public` and `jwk_hmac` read one key; `jwks_public` and `jwks_hmac` read
  `{"keys": [...]}`. A JWK whose `use` is not `sig`, whose `key_ops` lacks `verify`, or
  whose `kty`, `crv` or `alg` this module does not use is skipped by a set reader
  (RFC 7517 §5) and is `UnsupportedKey` from a single-key reader. Duplicate `key_ops`
  entries or operations inconsistent with `use` give `BadKey`.
- `jwk_public` and `jwks_public` retain RSA, EC P-256, EC P-384 and Ed25519 verification
  keys. A single `oct` key gives `UnsupportedKey`. The public set reader skips `oct`
  entries, including ones sharing a `kid` with a public key. `public_len` counts
  usable keys, including zero for an empty or fully skipped set. `public_keys`,
  `public_with_kid`, `public_with_alg`, `public_kid`, `public_alg`, `find_public_by_kid` and
  `filter_public` build and query `PublicKeys` sets.
- `jwk_hmac` reads one `oct` key and `jwks_hmac` retains a set's `oct` keys, skipping the
  public ones; each is sealed with the `verify` use only. `hmac_len` counts keys in `HmacKeys`.
- `hmac_keys` makes `HmacKeys` of keys the caller built, in order, such as several
  `with_kid(hmac_key(s), kid)` keys. Verification applies the chosen
  key selection policy (invariant 5).
- `verify_jwt_public` and `verify_jwt_hmac` apply the same allowlist, key family,
  signature and claim checks. The returned `Jwt` includes the protected header's `typ`
  for callers that apply their own token-type policy. A caller whose claim policy differs from
  `Rules`, such as several issuers or a required subject, verifies with `verify_jws_public_set`
  or `verify_jws_hmac_set`, reads the claims with `jws_claims` and applies its own checks;
  `jws_claims` itself checks no time, issuer or subject.
- `peek_header` parses a token as a verifier does and returns its protected header without
  verifying the signature, for key selection before calling a verifier.
- `verify_jws_with` hands the header, signing input and signature of an admitted token to a
  caller's verifier, such as a remote key service. That verifier must bind its key to the
  header's `alg`; every other entry point does so itself (invariant 2).
- A JWK with private members (`d`, `p`, `q`, `dp`, `dq`, `qi`, `oth`) is `PrivateKey`, and
  a set holding one is refused as a whole: a published key set that leaks a private key is
  a configuration error, not a key to skip.
- An `oct` key must be at least 32 bytes (RFC 7518 §3.2). A pinned `alg` outside the key's
  family is `BadKey`. RSA moduli and exponents use minimal unsigned encodings. Moduli are nonempty and odd.
  Exponents are nonempty, odd and at least 3. Their size and numeric limits are enforced
  by the RSA profile at verification time. Ed25519 keys are exactly 32 bytes. `Strict`
  rejects weak points while `Zip215` permits the encodings that its verifier accepts. P-256 and P-384 coordinates are validated by
  `core.p256.valid_point` and `core.p384.valid_point` (below the field prime and on the
  curve, SEC 1 §3.2.2.1); any other pair gives `BadKey`.
- Signing keys are `Secret[Bytes]`s: `signer(alg, random, key)` takes a sealed HMAC key or PKCS#8 private
  key. A use missing from the secret's policy gives `Denied`.

## Thumbprints

`canonical_jwk` emits the RFC 7638 / RFC 8037 canonical JSON object (required members only,
lexicographically sorted, no whitespace) for `"RSA"`, `"EC"`, `"OKP"` and `"oct"` JWKs,
ignoring optional and private members per RFC 7638 §3.2. `jwk_thumbprint` hashes that
canonical JSON with SHA-256 and encodes it as unpadded base64url; `public_thumbprint`
computes the same thumbprint directly from a validated `PublicKey`. HMAC keys remain sealed
inside `Secret[Bytes]` and expose no raw-key thumbprint accessor.

## Signing

`sign_jws` takes the protected header text as given, so the signing input is the caller's
exact bytes (RFC 7515 A.1's CRLFs survive). The header must parse under the rules above
and name the signer's algorithm, otherwise `WrongKey`. `sign_jwt` writes
`{"alg":…,"typ":"JWT"}` plus the signer's `kid`. `sign_jws_with` and `sign_jwt_with` do the
same with a caller's signer, which receives the signing input and returns the RFC 7518
signature octets; they are how `Es384` and `Ps256` tokens are signed elsewhere. All append the compact token to `out`;
the signing input is the appended header and payload segments, never what `out` held
before. An error leaves `out` at its entry length. `alg_name(alg)` returns the
algorithm's static spelling and allocates nothing.

- **Authority.** `verify_jws_public`, `verify_jwt_public` and the public key readers
  reach no `Secret`, so a package that only checks public-key tokens needs no grant.
  `hmac_key`, `jwk_hmac`, `jwks_hmac`, the HMAC verifiers and signing reach `Secret` and
  use the secret's policy ([secrets](../../../docs/spec/tls.md#tls-5-secrets)).
- **Charging.** Work is linear in the token or set size; both are bounded above.
- **Replay.** Parsing and public-key verification are pure. The `Secret[Bytes]` operations are
  provider operations and record their tag, verdict or signature, never the key.

## Oracle

`core/std/tests/jwt.hirsel` checks RFC 7515 A.1–A.3, RFC 8037 A.3–A.4, RFC 7517 A.1–A.3,
RFC 7638 §3.1 JWK thumbprints, and Python-generated HS384, HS512, ES384 and PS256 tokens.
It also covers `alg: none`, MAC/RSA and P-256/P-384 key confusion, the expiry and audience
rules, and malformed headers. `core/std/tests/jwt_conformance.hirsel` runs the Wycheproof
`json_web_signature` and `json_web_key` vectors and the RFC 7520 §4 examples, refuses correctly
tagged tokens for their content, and refuses every cut and changed character of a token.
