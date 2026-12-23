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
| `p256/ecdsa_secp256r1_sha512_test.json` | 554 | `8e940baad7c6172c58c8f354b10366d307be43a3cb82a5880cb46686c3e8f858` |
| `p384/ecdh_secp384r1_ecpoint_test.json` | 790 | `ffa7835fe1de359dff762c8f1272b98acebd5578e2f855d969051ff956c6dca3` |
| `p384/ecdsa_secp384r1_sha256_test.json` | 472 | `660c948e5433279ecdf966e8a1386b69ecec618efc1ff00269e85aa9dc84f0a6` |
| `p384/ecdsa_secp384r1_sha384_p1363_test.json` | 280 | `e27344bf6daae75fa19663620883809f91c79fc4b4420eff9eae8036b34476be` |
| `p384/ecdsa_secp384r1_sha384_test.json` | 504 | `8a5b3ae1760975143414811f13588c24d951d9d8c904195087ba327591dfe9cc` |
| `p384/ecdsa_secp384r1_sha512_test.json` | 542 | `f44bae32e419fc75c5b5af751cff4e35145cfbcc24944e378d5f30889d310513` |
| `rsa/rsa_pkcs1_1024_sig_gen_test.json` | 33 (17 run) | `d29bb1d43016e8932937554291e997dc509455373b0d3cfe89ebffaee80ec9cd` |
| `rsa/rsa_pkcs1_1536_sig_gen_test.json` | 32 (24 run) | `251da3f00f11cba07f8e89c94363e25ea16ef4b35aaa270063e4f763c283a8bd` |
| `rsa/rsa_pss_2048_sha256_mgf1_0_test.json` | 103 | `b22a8d9a2e7e47f681d0ff1d1a55455daaf325d989c64ad005f848bd50b9b4c0` |
| `rsa/rsa_pss_2048_sha256_mgf1_32_test.json` | 108 | `7f6efafc160f4816b96cbf1c12188a31051d7e3f001e27505d9edb5f2a0e325c` |
| `rsa/rsa_pss_2048_sha384_mgf1_48_test.json` | 141 | `66d464778b0b2f683a1d1a20e94f77e9472b8cc393b45f423fa08a48e677063c` |
| `rsa/rsa_pss_3072_sha256_mgf1_32_test.json` | 108 | `cca48433e6d1accb57f65b3396c4f4dd93c776467101c3f0948e74c283fd4749` |
| `rsa/rsa_pss_4096_sha256_mgf1_32_test.json` | 108 | `e627cbf5139a01e0a446c4fe15911f6268224fdd3ef4a1eb714b3942b5686410` |
| `rsa/rsa_pss_4096_sha384_mgf1_48_test.json` | 141 | `d632649a7630f7c267eda576714ca11cf0ff068d6622f576b8701f923c112577` |
| `rsa/rsa_pss_4096_sha512_mgf1_32_test.json` | 177 | `af1e1c1c593edf91be3e9880927231d57f9df082f2d8caec2a61d9874ade101f` |
| `rsa/rsa_pss_4096_sha512_mgf1_64_test.json` | 179 | `c93ceaa56a190c9fd4707441c5c6a75839f108202d88aec891697f9623042547` |
| `rsa/rsa_pss_misc_test.json` | 150 (18 run) | `1fac515f67fea8ccbf44ea08fde2de00cd76169f774a54ce2994c9963c31e84f` |
| `rsa/rsa_signature_2048_sha256_test.json` | 259 | `94a917b01ff50fb874cfc05bf29b4af44868d944a6558201cf18380da93fb393` |
| `rsa/rsa_signature_2048_sha384_test.json` | 258 | `c571c105d261c0ff588a2888a529f152563fb3b77894b7620d4e4f8f934f2c1d` |
| `rsa/rsa_signature_2048_sha512_test.json` | 259 | `16ea24b039905d054bdb6004f5fd179374e150b7b6d73a7ba654b6d00eab12ef` |
| `rsa/rsa_signature_3072_sha256_test.json` | 259 | `0f5f18cabfaad3e2792e82f7e9882f8999049b456714de924b8a5e202f61ca43` |
| `rsa/rsa_signature_3072_sha384_test.json` | 259 | `73499ee649d8fb703b3f0f455fa36f7682fde677c590a736958ebce05ab27dae` |
| `rsa/rsa_signature_3072_sha512_test.json` | 260 | `09aa3336fdb7be216180ce944ca7b2a052e1de38c210435c19506327d4a36ebd` |
| `rsa/rsa_signature_4096_sha256_test.json` | 258 | `957aca128e30bd02c8982f8ca482d6521d16683f4bbc3f193cdfd4c8f04bc667` |
| `rsa/rsa_signature_4096_sha384_test.json` | 259 | `bc26f16b9fc9a90628864d3d1111ef48a4bd00b9d4870bfab88ff326e309e073` |
| `rsa/rsa_signature_4096_sha512_test.json` | 259 | `9d6e67b1eb0d7040db411835238efd20e9302399a258bdff82de3f38e0f2855a` |
| `rsa/rsa_signature_8192_sha256_test.json` | 258 | `86df4075b4ce5954726abfa00cc19ebe8b608d6d99094d5e123d6a3a86568bd9` |
| `rsa/rsa_signature_8192_sha384_test.json` | 259 | `382c2795790021798099bc8e94d0f078ef1f78787f5c7a87aaa25b5556efacff` |
| `rsa/rsa_signature_8192_sha512_test.json` | 259 | `c9e5463742d192b5ff1108538841d4d302fd799604a051d09db5f496f2f851f7` |
| `x25519/x25519_test.json` | 518 | `35c3f5231cf25cc640b524d403461deee9e49441d5d915a3a25b2c8ff5adbe7d` |

(Also vendored from Wycheproof: `mldsa65/mldsa_65_{sign_seed,verify}_test.json` and `mlkem/mlkem_768_encaps.json.gz`.)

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
  - `p256/SigVer-P256-SHA384.rsp` (`[P-256,SHA-384]` section, 15 cases): `c7486a61986ceead97700f02610b4314f22dd5a31563b1720d74dcd3882c6825`
  - `p256/SigVer-P256-SHA512.rsp` (`[P-256,SHA-512]` section, 15 cases): `c4765543f00733f01a4d070610ff7849c865f0bf2d545fe7a9ad0769b8493a54`
  - `p384/SigVer-P384-SHA256.rsp` (`[P-384,SHA-256]` section, 15 cases): `87055e114c9a449603174499ca0f51e36d15860a914ae4f9b1f0db082e6c4cce`
  - `p384/SigVer-P384-SHA384.rsp` (`[P-384,SHA-384]` section, 15 cases): `dd5f6a0c1628aba6eecb6a40bc870b1d4daea03a44d87f5c6621def6c69fa495`
  - `p384/SigVer-P384-SHA512.rsp` (`[P-384,SHA-512]` section, 15 cases): `601c88b4ed00257831f970a390073905188bb4d267bc85c469abd01344d6b6eb`
- **ECC CDH Primitive (SP 800-56A):** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/components/ecccdhtestvectors.zip`
  - Archive SHA-256: `5fff092551f2d72e89a3d9362711878708f9a14b502f0dfae819649105b0ea39`
  - `p256/KAS_ECC_CDH_PrimitiveTest.txt` (verbatim; 25 `[P-256]` and 25 `[P-384]` cases executed): `456068d3f8aad8ac62a03d19ed3173f00ad51f42b51aeab4753c20f30c01cf23`
- **RSA SigGen / SigVer PKCS#1 v1.5 & PSS (FIPS 186-3):** `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/dss/186-3rsatestvectors.zip`
  - Archive SHA-256: `8405aeb3572a4f98ed4b1a3ccb3f2f49e725462dd28ec4759d6a15d88855d19c`
  - Source file `SigGen15_186-3.txt` SHA-256: `19c49b8fc7102cc12476e215854cd228f1f8c0d316f0ea2df6c183f167e9724a`
  - `rsa/SigGen15-SHA256.txt` (SHA-256 cases, 10 each at 2048 and 3072 bits): `7531467a9fe3dacd1960e7ea96ba7c9ecb58973a7d58a4adeb34496e9204ae39`
  - `rsa/SigVer15_186-3.rsp` (verbatim; 162 SHA-256/384/512 cases executed across 1024, 2048, and 3072 bits): `6f60381434ad60ff390e67913b4d072ee7c2564bd5763696ef1b299e1d967b33`
  - `rsa/SigVerPSS_186-3.rsp` (verbatim; 162 SHA-256/384/512 cases executed across 1024, 2048, and 3072 bits): `78c4200604ee709d64ea5308f44f6be49356c9a6988c37688ccba0590cf83bfa`

## NIST ACVP-Server

- **Upstream:** `https://github.com/usnistgov/ACVP-Server`
- **Commit:** `3adf0837732eab0f801b387692b2db2166687208`
- **Licence:** NIST software / U.S. government public domain

| File | Notes / Cases | File SHA-256 |
| --- | --- | --- |
| `acvp/ACVP-AES-GCM-1.0/prompt.json` | Verbatim (`gen-val/json-files/ACVP-AES-GCM-1.0/prompt.json`); 60 cases executed (30 supported 128-bit key / 96-bit IV / 128-bit tag + 30 non-96-bit IV refused) | `78114cb01d1f436a1f6d0b47bf2fdb9a78f805fbae59c31a813c32edb4e00821` |
| `acvp/ACVP-AES-GCM-1.0/expectedResults.json` | Verbatim | `5d4f4bfff5af3284548296f3637ed75bb92f7eb94e6fa04524d1546353e4cff8` |
| `acvp/DetECDSA-SigGen-FIPS186-5/internalProjection-p256-sha256.json` | Filtered to `P-256`/`SHA2-256` deterministic without `randomValue` (2 groups, 11 cases) from upstream `internalProjection.json` (`161813f3e67428d2ec656ef63a179efa95cf649d321fa7f7ae9333c8f57cc59e`) | `aa9ee681f47d65a5aef0e9fe6d317eece43dbc9c47cbcba6db61f1216a0368da` |
| `acvp/ECDSA-SigVer-FIPS186-5/prompt.json` | Verbatim (`gen-val/json-files/ECDSA-SigVer-FIPS186-5/prompt.json`); 28 P-256/P-384 SHA2-256/512 cases executed | `2547cabd9a6006943ff611d4990fad18162b51a614cd2d7986769a3e94dee7e3` |
| `acvp/ECDSA-SigVer-FIPS186-5/expectedResults.json` | Verbatim | `c4f2e21e9c6391a5349a81237b5c508466ce05f0d6eb6dbcecb17b458a6c5171` |
| `acvp/EDDSA-SigGen-1.0/internalProjection.json` | Verbatim (`gen-val/json-files/EDDSA-SigGen-1.0/internalProjection.json`); 42 pure ED-25519 signing and verification cases executed | `794d58fb39f08de4f852d63cb98b95c39bcc38ea42c7d42d09e92c15dadd5d81` |
| `acvp/EDDSA-SigVer-1.0/prompt.json` | Verbatim (`gen-val/json-files/EDDSA-SigVer-1.0/prompt.json`); 5 pure ED-25519 cases executed | `c8c9f272dbe43a11b8e857b816c8c8cbec7400a7543392e1c17d4af95508facf` |
| `acvp/EDDSA-SigVer-1.0/expectedResults.json` | Verbatim | `5c7c03694a71f8236d9bd35409822313dbc4ed1bbe6ca76766729e217927c407` |
| `acvp/HMAC-SHA-1-2.0/prompt.json` | Verbatim (`gen-val/json-files/HMAC-SHA-1-2.0/prompt.json`); 150 cases executed | `c6ff258bc045cb312b76efb00cad18fccf69d0e58caacecf218b110de88c7c05` |
| `acvp/HMAC-SHA-1-2.0/expectedResults.json` | Verbatim | `6cb9cba9d2768910848555bb09fd868ae300dcc6bbceb85e7d90ed3ddca0733a` |
| `acvp/HMAC-SHA2-256-2.0/prompt.json` | Verbatim (`gen-val/json-files/HMAC-SHA2-256-2.0/prompt.json`); 150 cases executed | `6302c808c1bc8ef0edb14eca8a72d1b43c254f08e0966f35c602e2f979723b05` |
| `acvp/HMAC-SHA2-256-2.0/expectedResults.json` | Verbatim | `58b09db89059c31d252567937be52ac3864f7b61388676bd65f7d72f7d8930a7` |
| `acvp/HMAC-SHA2-384-2.0/prompt.json` | Verbatim (`gen-val/json-files/HMAC-SHA2-384-2.0/prompt.json`); 150 cases executed | `cf1c34db3973949a2f53d9971472eba2b85fcaba43ca958ab527a4d62ef885cc` |
| `acvp/HMAC-SHA2-384-2.0/expectedResults.json` | Verbatim | `86e208b8c7644c55b8c14028fb1a100ae2e5711f9db680623e0f6a511758aab8` |
| `acvp/HMAC-SHA2-512-2.0/prompt.json` | Verbatim (`gen-val/json-files/HMAC-SHA2-512-2.0/prompt.json`); 150 cases executed | `2c4623928673b6d2d564098c7468a332b4311f6feba66447b581a1378bbe68a1` |
| `acvp/HMAC-SHA2-512-2.0/expectedResults.json` | Verbatim | `fadff25e07aab49182eec5fb8fed2fbc0fc1ef21c5b77bf2c732b86065e7631f` |
| `acvp/KDA-HKDF-Sp800-56Cr1/prompt-sha256.json` | Filtered to `hmacAlg == "SHA2-256"` (20 groups, 100 cases) from upstream `prompt.json` (`d85c7175ec3dcb69fef730b2666db6c2c4d16d36770a9ce4b0832c700a06b8ef`) | `f7ba07c20e72b6a2d50498746cec42a84e504fee66ee56a450d3cc2f4baf7d27` |
| `acvp/KDA-HKDF-Sp800-56Cr1/expectedResults-sha256.json` | Filtered to matching `tgId`s from upstream `expectedResults.json` (`9aaf0ba46f7a307d08075ce97a2b39598451824699155d097e7e123fdba0aad6`) | `22beca61d19e9fd3c118d448f61b1b2811aa2e03f0ba16ec3035cd08e8f48c4d` |
| `acvp/RSA-SigVer-FIPS186-5/prompt.json` | Verbatim (`gen-val/json-files/RSA-SigVer-FIPS186-5/prompt.json`); 108 PKCS#1 v1.5 SHA2-256 cases executed (12 with `e < 2^33` + 96 with `e >= 2^33` refused) | `1b393f5d71dc0652f6c21c39c1d88b15a9917444eca76ffd8e6233c24ca744a1` |
| `acvp/RSA-SigVer-FIPS186-5/expectedResults.json` | Verbatim | `42e0afc503304e8a7653328aa917baa77e16e89f469c79dc1ba56d58bb56f16e` |
| `mlkem/acvp-1024.bin` | ML-KEM-1024 groups of upstream `ML-KEM-keyGen-FIPS203/internalProjection.json` (`1708c2d54d17a53577cd56694c002ef7a6687baaf05d567a077fee770a56d713`) and `ML-KEM-encapDecap-FIPS203/internalProjection.json` (`42d4cf0816c9998fd43259ffd28773944be096a94dff2140346fa3f6de75f055`), packed: 25 key generation, 25 encapsulation, 10 decapsulation, 10 private key and 10 public key checks | `b630d634d32d5485a32e90683453060cf7967013984733dc75c197fe00aabbea` |

## IETF RFC test vectors

Extracted from official `rfc-editor.org` RFC text documents (IETF Trust, BSD-3-Clause code components).

| File | Source URL | Source RFC SHA-256 | File SHA-256 |
| --- | --- | --- | --- |
| `rfc/rfc5869_hkdf.json` | `https://www.rfc-editor.org/rfc/rfc5869.txt` (App. A.1–A.3) | `7a40eb3835b35fc947eb12a2ed614db079d43b26e50dbc537c31fba16397089c` | `c6d251d861253645e6e30aa043ac66d950b5572b6e512bac08a4b61aa49a5429` |
| `rfc/rfc6979_p256_sha256.json` | `https://www.rfc-editor.org/rfc/rfc6979.txt` (App. A.2.5) | `456e8f17558fdbd206f968b96fc6f1b4a71ea331ab30ad17f711ab3adaa7d701` | `3a3ecaf534ea2a9a2d5559b22f9616f750c0440a373b1b40e37781b16a597394` |
| `rfc/rfc7748_x25519.json` | `https://www.rfc-editor.org/rfc/rfc7748.txt` (§5.2, §6.1) | `279ca0ecc5e92e2962e27b846986aeb74729d9dd34bd4a04a362f80dcb596ad3` | `c4d6f218e6a82b556a1a9376bf0665575a6f00105e6c061da546188f02ea3817` |
| `rfc/rfc8032_ed25519.json` | `https://www.rfc-editor.org/rfc/rfc8032.txt` (§7.1) | `ed63657ff389301282b169b0abde9b5dd2c7e4d524fdfa5da6ff3094fc93c4c3` | `bbc7f3c1abb5f060a9a8e1056455fcfeb80f2eec6c1579e177fd1ac89f1f741e` |
| `rfc/rfc8439_chacha20_poly1305.json` | `https://www.rfc-editor.org/rfc/rfc8439.txt` (§2.3.2, §2.5.2, §2.8.2, App. A.5) | `25bef70fbf7a07ff45c2fe4cb7c6ce954eac687413d8610603268b4e4415324c` | `c5ff8c00094044732b36c31727a072071884f317eec7516a4e781fd66e88bb9d` |
| `rfc/rfc8448_tls13.json` | `https://www.rfc-editor.org/rfc/rfc8448.txt` (§3 Simple 1-RTT trace) | `6564d1376d1ec744fc7a9993da15ebc1b9be361908b166091f47ef605c537fba` | `432d9ec91a22e8ad7b7427518c59c27423fa8bc7a92507c11c7331a611811b0d` |
| `rfc/rfc9001_quic.json` | `https://www.rfc-editor.org/rfc/rfc9001.txt` (App. A.1–A.5) | `3bbaecdf5afd278052a2c48348ce118c4ff8d0cf6b9915549858171b3f98a591` | `71ad992a70ec8c8e018013d110d3de88663bc022c109b721f1386f3b079d1953` |
