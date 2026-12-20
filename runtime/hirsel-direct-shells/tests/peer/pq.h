#ifndef HIRSEL_PQ_H
#define HIRSEL_PQ_H
#include <stdint.h>

// Fixed, disjoint spans. Draw fresh d || z (64 bytes) and m (32 bytes)
// from the host CSPRNG. The caller owns erasure of secrets on every exit.
void hirsel_core_sha3_256(const uint8_t *, uint64_t, uint8_t out[32]);
void hirsel_core_sha3_512(const uint8_t *, uint64_t, uint8_t out[64]);
void hirsel_core_shake128(const uint8_t *, uint64_t, uint8_t *, uint64_t);
void hirsel_core_shake256(const uint8_t *, uint64_t, uint8_t *, uint64_t);
void hirsel_core_mlkem768_keygen(const uint8_t seed[64], uint8_t ek[1184], uint8_t dk[2400]);
uint64_t hirsel_core_mlkem768_encaps(const uint8_t ek[1184], const uint8_t m[32],
                                     uint8_t c[1088], uint8_t key[32]);
// Zero means malformed key. Every 1088-byte ciphertext yields a secret.
uint64_t hirsel_core_mlkem768_decaps(const uint8_t dk[2400], const uint8_t c[1088], uint8_t key[32]);

// X25519MLKEM768. Both seeds include an independent final 32-byte X25519
// scalar. Finish consumes and clears the offer state, including on failure.
void hirsel_core_hybrid_offer(const uint8_t seed[96], uint8_t share[1216], uint8_t state[2432]);
uint64_t hirsel_core_hybrid_answer(const uint8_t seed[64], const uint8_t *offer, uint64_t n,
                                  uint8_t reply[1120], uint8_t ikm[64]);
uint64_t hirsel_core_hybrid_finish(uint8_t state[2432], const uint8_t *reply, uint64_t n,
                                  uint8_t ikm[64]);
#endif
