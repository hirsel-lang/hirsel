# Cryptographic test vector provenance

Every vendored vector set below is pinned to its upstream URL, commit or release archive SHA-256,
licence, and file SHA-256. These vectors check functional correctness and wire interoperability only.

## C2SP Wycheproof

- **Upstream:** `https://github.com/C2SP/wycheproof`
- **Commit:** `cb2308fa39a7451e03405ef4796d62dc9924d82d` (`testvectors_v1/`)
- **Licence:** Apache-2.0 (`wycheproof-LICENSE`, SHA-256 `58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd`)

| File | Cases | File SHA-256 |
| --- | ---: | --- |
| `aead_vectors/aes_gcm_test.json` | 316 | `985e5ecc172e181eaf49e89508b9470dcf478002eb7e8559c707eb42dc97dfe7` |
| `aead_vectors/chacha20_poly1305_test.json` | 325 | `fe61d25f90e1bde4461d00eafe61049e5f29bd999f36b766df9cda90906ad53d` |
| `ed25519/ed25519_test.json` | 210 | `ea80ffebac085e21cb9d3e903e7fa2b448d96702da5b31f061d0b83b430b74b3` |
| `hkdf_vectors/hkdf_sha256_test.json` | 86 | `bb2b462a38b251cb52a2aede706d6d4b62b26864f4e80c95497507ddb07c5f1e` |
| `hmac/hmac_sha1_test.json` | 170 | `b521c6180a862247986392d3cb49b511fc7fe790e75bee236f84e36ca290c7c0` |
| `hmac/hmac_sha256_test.json` | 174 | `2d201cfa61d1bf95e6f5d07d96634b4a348b31e8eaa277ad7c8d09677b7a743f` |
| `hmac/hmac_sha384_test.json` | 174 | `28b9776e979dd755d852ca471043ea6cedce8b15f7a28abdf6ea9efd982b43c0` |
| `hmac/hmac_sha512_test.json` | 174 | `b6c90477bdb4a6fc8ee3d1f7b2c0b69a8dfffab34718abaa6cabd71cc2ba1207` |
| `p256/ecdh_secp256r1_ecpoint_test.json` | 355 | `648f16d077caf2400d02331ca51f44744c72c799830c8d0595d0b18b6dd9f886` |
| `p256/ecdsa_secp256r1_sha256_p1363_test.json` | 262 | `c60de693930e386c3a5472d08081623ef8504decc54b38ac01ec6b2a2575c986` |
| `p256/ecdsa_secp256r1_sha256_test.json` | 484 | `182db4f3e230f6f9fa9f800d2a614dede30284b8e8438bbfe1171905402e9332` |
| `p384/ecdh_secp384r1_ecpoint_test.json` | 790 | `ffa7835fe1de359dff762c8f1272b98acebd5578e2f855d969051ff956c6dca3` |
| `p384/ecdsa_secp384r1_sha384_p1363_test.json` | 280 | `e27344bf6daae75fa19663620883809f91c79fc4b4420eff9eae8036b34476be` |
| `p384/ecdsa_secp384r1_sha384_test.json` | 504 | `8a5b3ae1760975143414811f13588c24d951d9d8c904195087ba327591dfe9cc` |
| `x25519/x25519_test.json` | 518 | `35c3f5231cf25cc640b524d403461deee9e49441d5d915a3a25b2c8ff5adbe7d` |

(Also vendored from Wycheproof: `mldsa65/mldsa_65_{sign_seed,verify}_test.json`, `mlkem/mlkem_768_encaps.json.gz`, and `rsa/rsa_*_test.json`.)

The RSA signing files hold the SHA-256 groups of the upstream file of the same name without
`_sha256`. The PEM and JWK forms of each key and `keyDer` are removed.

| File | Cases | Upstream SHA-256 | File SHA-256 |
| --- | ---: | --- | --- |
| `rsa/rsa_pkcs1_2048_sig_gen_sha256_test.json` | 10 | `587b3d27d3429f2118cb02818da4d08eb3f36f50c747939eb550fae4337ccbf0` | `45d405edbc1f218638f6ef4332150a66e82bb566192d279bf44474f345bbb5ae` |
| `rsa/rsa_pkcs1_3072_sig_gen_sha256_test.json` | 9 | `45153219d486fd135d35aa968a957a0c015c7829e8dc59bea5f87e6c30912677` | `13afe04ca291287179eff666949235114b9f727c28a6ec733e32710458e44c03` |
| `rsa/rsa_pkcs1_4096_sig_gen_sha256_test.json` | 8 | `f13eadbec6c45291cb33e6b2fa0a0c2b862d0bd2eaec29f930d3b78067cd48c7` | `da6c1a39589cf9f1983b44388459d57ea52ba99749c75d53f5c7235accfc4c94` |

## NIST CAVP

All NIST CAVP archives are U.S. government works in the public domain.

- **AES-GCM:** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/mac/gcmtestvectors.zip`
  - Archive SHA-256: `f9fc479e134cde2980b3bb7cddbcb567b2cd96fd753835243ed067699f26a023`
  - Vendored 5x5 PT/AAD grids (375 cases each, 1,500 total):
    - `aead_vectors/gcmEncryptExtIV128.rsp`: `88a21d1b2a4ad5d8575431e9e91de52fd560125692ff8bb137166b57ec1843e3`
    - `aead_vectors/gcmDecrypt128.rsp`: `77592a87d67e1a2eb7fed535d1cf7a02c9cec8f10f8665cf187061cccac535ca`
    - `aead_vectors/gcmEncryptExtIV256.rsp`: `1ddd2e298aa88b1773c95702223c59f3844dcf02ed7c371da79bdb84e12314bf`
    - `aead_vectors/gcmDecrypt256.rsp`: `77e16a944bed421712f8d254746db9d7ce1110ccd49d49f49378dc34cbfe7609`
- **HMAC:** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/mac/hmactestvectors.zip`
  - Archive SHA-256: `418c3837d38f249d6668146bd0090db24dd3c02d2e6797e3de33860a387ae4bd`
  - `hmac/HMAC.rsp` (verbatim; 1,200 cases executed across `[L=20]`, `[L=32]`, `[L=48]`, `[L=64]`): `cf27b6ad24fc3d72f8d18f8cee8a2b366302395cc50f5d9e607fbce4e98001eb`
- **ECDSA SigVer (FIPS 186-4):** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/dss/186-4ecdsatestvectors.zip`
  - Archive SHA-256: `fe47cc92b4cee418236125c9ffbcd9bb01c8c34e74a4ba195d954bcb72824752`
  - Source file `186-4ecdsatestvectors/SigVer.rsp` SHA-256: `e9841c3d12e323042751460d0b8ef4bc59c2640105ec7da4852775f80ab10191`
  - `p256/SigVer-P256-SHA256.rsp` (`[P-256,SHA-256]` section, 15 cases): `0bdab831abc65e86209a5d37ed1ca929f8cd48bd049b13c3d2f9866f213073af`
  - `p384/SigVer-P384-SHA384.rsp` (`[P-384,SHA-384]` section, 15 cases): `dd5f6a0c1628aba6eecb6a40bc870b1d4daea03a44d87f5c6621def6c69fa495`
- **ECC CDH Primitive (SP 800-56A):** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/components/ecccdhtestvectors.zip`
  - Archive SHA-256: `5fff092551f2d72e89a3d9362711878708f9a14b502f0dfae819649105b0ea39`
  - `p256/KAS_ECC_CDH_PrimitiveTest.txt` (verbatim; 25 `[P-256]` and 25 `[P-384]` cases executed): `456068d3f8aad8ac62a03d19ed3173f00ad51f42b51aeab4753c20f30c01cf23`
- **RSA SigGen PKCS#1 v1.5 (FIPS 186-3):** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/dss/186-3rsatestvectors.zip`
  - Archive SHA-256: `8405aeb3572a4f98ed4b1a3ccb3f2f49e725462dd28ec4759d6a15d88855d19c`
  - Source file `SigGen15_186-3.txt` SHA-256: `19c49b8fc7102cc12476e215854cd228f1f8c0d316f0ea2df6c183f167e9724a`
  - `rsa/SigGen15-SHA256.txt` (SHA-256 cases, 10 each at 2048 and 3072 bits): `7531467a9fe3dacd1960e7ea96ba7c9ecb58973a7d58a4adeb34496e9204ae39`

## NIST ACVP-Server

- **Upstream:** `https://github.com/usnistgov/ACVP-Server`
- **Commit:** `3adf0837732eab0f801b387692b2db2166687208`
- **Licence:** NIST software / U.S. government public domain

| File | Notes / Cases | File SHA-256 |
| --- | --- | --- |
| `acvp/ECDSA-SigVer-FIPS186-5/prompt.json` | Verbatim (`gen-val/json-files/ECDSA-SigVer-FIPS186-5/prompt.json`); 28 P-256/P-384 SHA2-256/512 cases executed | `2547cabd9a6006943ff611d4990fad18162b51a614cd2d7986769a3e94dee7e3` |
| `acvp/ECDSA-SigVer-FIPS186-5/expectedResults.json` | Verbatim | `c4f2e21e9c6391a5349a81237b5c508466ce05f0d6eb6dbcecb17b458a6c5171` |
| `acvp/KDA-HKDF-Sp800-56Cr1/prompt-sha256.json` | Filtered to `hmacAlg == "SHA2-256"` (20 groups, 100 cases) from upstream `prompt.json` (`d85c7175ec3dcb69fef730b2666db6c2c4d16d36770a9ce4b0832c700a06b8ef`) | `f7ba07c20e72b6a2d50498746cec42a84e504fee66ee56a450d3cc2f4baf7d27` |
| `acvp/KDA-HKDF-Sp800-56Cr1/expectedResults-sha256.json` | Filtered to matching `tgId`s from upstream `expectedResults.json` (`9aaf0ba46f7a307d08075ce97a2b39598451824699155d097e7e123fdba0aad6`) | `22beca61d19e9fd3c118d448f61b1b2811aa2e03f0ba16ec3035cd08e8f48c4d` |

## IETF RFC test vectors

Extracted from official `rfc-editor.org` RFC text documents (IETF Trust, BSD-3-Clause code components).

| File | Source URL | Source RFC SHA-256 | File SHA-256 |
| --- | --- | --- | --- |
| `rfc/rfc5869_hkdf.json` | `https://www.rfc-editor.org/rfc/rfc5869.txt` (App. A.1–A.3) | `7a40eb3835b35fc947eb12a2ed614db079d43b26e50dbc537c31fba16397089c` | `c6d251d861253645e6e30aa043ac66d950b5572b6e512bac08a4b61aa49a5429` |
| `rfc/rfc7748_x25519.json` | `https://www.rfc-editor.org/rfc/rfc7748.txt` (§5.2, §6.1) | `279ca0ecc5e92e2962e27b846986aeb74729d9dd34bd4a04a362f80dcb596ad3` | `c4d6f218e6a82b556a1a9376bf0665575a6f00105e6c061da546188f02ea3817` |
| `rfc/rfc8032_ed25519.json` | `https://www.rfc-editor.org/rfc/rfc8032.txt` (§7.1) | `ed63657ff389301282b169b0abde9b5dd2c7e4d524fdfa5da6ff3094fc93c4c3` | `bbc7f3c1abb5f060a9a8e1056455fcfeb80f2eec6c1579e177fd1ac89f1f741e` |
| `rfc/rfc8439_chacha20_poly1305.json` | `https://www.rfc-editor.org/rfc/rfc8439.txt` (§2.3.2, §2.5.2, §2.8.2, App. A.5) | `25bef70fbf7a07ff45c2fe4cb7c6ce954eac687413d8610603268b4e4415324c` | `c5ff8c00094044732b36c31727a072071884f317eec7516a4e781fd66e88bb9d` |
| `rfc/rfc8448_tls13.json` | `https://www.rfc-editor.org/rfc/rfc8448.txt` (§3 Simple 1-RTT trace) | `6564d1376d1ec744fc7a9993da15ebc1b9be361908b166091f47ef605c537fba` | `432d9ec91a22e8ad7b7427518c59c27423fa8bc7a92507c11c7331a611811b0d` |
| `rfc/rfc9001_quic.json` | `https://www.rfc-editor.org/rfc/rfc9001.txt` (App. A.1–A.5) | `3bbaecdf5afd278052a2c48348ce118c4ff8d0cf6b9915549858171b3f98a591` | `71ad992a70ec8c8e018013d110d3de88663bc022c109b721f1386f3b079d1953` |
