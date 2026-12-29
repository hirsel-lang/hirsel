# Wycheproof

C2SP/wycheproof cb2308fa39a7451e03405ef4796d62dc9924d82d, testvectors_v1/ed25519_test.json, Apache-2.0 (tests/LICENSE-WYCHEPROOF). Adapted to Hirsel tuples in tcId order. ZIP-215 accepts the 29 acceptable cases under the cofactored verification rule (21 mixed-order keys and 8 small-order keys). All 117 valid signatures pass and 63 of the 64 invalid signatures fail under ZIP-215.

tcId 151 is invalid under RFC 8032 §5.1.3. The law also checks that strict verdict. ZIP-215 explicitly permits noncanonical point encodings, including the sign alias in this case.

# BLAKE2

BLAKE2/BLAKE2 ed1974ea83433eba7b2d95c5dcd9ac33cb847913, testvectors/blake2-kat.json, CC0 1.0 (tests/LICENSE-CC0). All 256 unkeyed and 256 keyed BLAKE2b answers.

# Keccak

XKCP/XKCP 79847d2922fff4470ca640dfa9de4fd9ea8be43a, tests/TestVectors/ShortMsgKAT_SHA3-256.txt and ShortMsgKAT_SHA3-512.txt. XKCP releases its files under CC0 1.0 (tests/LICENSE-CC0) unless its LICENSE lists them as exceptions, and it lists neither. A selection of 25 messages around both rates.

# xxHash

Cyan4973/xxHash 2ec67caeb18ec15ae60c0853174331089acddfc0, tests/sanity_test_vectors.h, BSD-2-Clause (tests/LICENSE-XXHASH). The first 257 XXH64 lengths under both seeds.

# STROBE

rozbb/strobe-rs aad18d8b28911d4b6e3ef001420c3d0728490cb6, kat/simple_test_vector.json, kat/meta_test_vector.json and kat/streaming_test_vector.json, MIT or Apache-2.0, used here under MIT (tests/LICENSE-STROBE).

# schnorrkel

w3f/schnorrkel 322b17595e7798485a1b5a9a83d9ca69bd41b2ed, the pre-audit signature in src/sign.rs, BSD-3-Clause (tests/LICENSE-SCHNORRKEL).
