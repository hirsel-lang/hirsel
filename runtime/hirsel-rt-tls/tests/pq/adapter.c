// Adapt checked byte loans to the bare fixed-size ABI. All oracles and
// comparisons live in the Hirsel tests.
#include "native.h"
#include "pq.h"

HIRSEL_ABI_TEXT

#define IN(x) const uint8_t *x, uint64_t x##_len
#define OUT(x) uint8_t *x, uint64_t x##_len

uint64_t hpq_digest(uint64_t mode, IN(msg), OUT(out)) {
    if (mode == 256 && out_len == 32) hirsel_core_sha3_256(msg, msg_len, out);
    else if (mode == 512 && out_len == 64) hirsel_core_sha3_512(msg, msg_len, out);
    else if (mode == 128) hirsel_core_shake128(msg, msg_len, out, out_len);
    else if (mode == 0) hirsel_core_shake256(msg, msg_len, out, out_len);
    else return 0;
    return 1;
}

uint64_t hpq_digest_at(
    uint64_t mode,
    IN(msg),
    uint64_t msg_off,
    uint64_t msg_n,
    OUT(out),
    uint64_t out_off,
    uint64_t out_n
) {
    if (msg_off > msg_len || msg_n > msg_len - msg_off) return 0;
    if (out_off > out_len || out_n > out_len - out_off) return 0;
    const uint8_t *mp = msg + msg_off;
    uint8_t *op = out + out_off;
    if (mode == 256 && out_n == 32) hirsel_core_sha3_256(mp, msg_n, op);
    else if (mode == 512 && out_n == 64) hirsel_core_sha3_512(mp, msg_n, op);
    else if (mode == 128) hirsel_core_shake128(mp, msg_n, op, out_n);
    else if (mode == 0) hirsel_core_shake256(mp, msg_n, op, out_n);
    else return 0;
    return 1;
}

uint64_t hpq_keygen(IN(seed), OUT(ek), OUT(dk)) {
    if (seed_len != 64 || ek_len != 1184 || dk_len != 2400) return 0;
    hirsel_core_mlkem768_keygen(seed, ek, dk);
    return 1;
}

uint64_t hpq_encaps(IN(draw_ek), OUT(cipher), OUT(key)) {
    return draw_ek_len == 32 + 1184 && cipher_len == 1088 && key_len == 32 &&
           hirsel_core_mlkem768_encaps(draw_ek + 32, draw_ek, cipher, key);
}

uint64_t hpq_decaps(IN(dk), IN(cipher), OUT(key)) {
    return dk_len == 2400 && cipher_len == 1088 && key_len == 32 &&
           hirsel_core_mlkem768_decaps(dk, cipher, key);
}

uint64_t hpq_offer(IN(seed), OUT(share), OUT(state)) {
    if (seed_len != 96 || share_len != 1216 || state_len != 2432) return 0;
    hirsel_core_hybrid_offer(seed, share, state);
    return 1;
}

uint64_t hpq_answer(IN(seed_share), OUT(reply), OUT(ikm)) {
    return seed_share_len >= 64 && reply_len == 1120 && ikm_len == 64 &&
           hirsel_core_hybrid_answer(seed_share, seed_share + 64, seed_share_len - 64, reply, ikm);
}

uint64_t hpq_finish(OUT(state), IN(reply), OUT(ikm)) {
    return state_len == 2432 && ikm_len == 64 &&
           hirsel_core_hybrid_finish(state, reply, reply_len, ikm);
}
