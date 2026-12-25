#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uintptr_t Word;

typedef struct {
    Word a0;
    Word a1;
    Word key;
    Word key_len;
    Word msg;
    Word msg_len;
    Word sig;
    Word sig_len;
} VerifyArgs;

extern Word hirsel_core_test_tls_verify(const VerifyArgs *args);
extern Word hirsel_core_test_rsa_verify(const VerifyArgs *args);
extern Word hirsel_core_test_big_ecdsa(const VerifyArgs *args);
extern Word hirsel_core_p256_verify(const void *key, const void *msg, Word len, const void *sig);
extern Word hirsel_core_ed_verify(const void *key, const void *msg, Word len, const void *sig);

enum {
    MAGIC = 0x56455232u,
    OP_RSA_PKCS1 = 1u,
    OP_RSA_PSS = 2u,
    OP_P256_DER = 3u,
    OP_P256_P1363 = 4u,
    OP_P384_DER = 5u,
    OP_P384_P1363 = 6u,
    OP_ED25519 = 7u,
};

typedef struct {
    uint32_t magic;
    uint32_t op;
    uint32_t hash_len;
    uint32_t tc_id;
    uint32_t expected;
    uint32_t core_ok;
    uint32_t name_len;
    uint32_t key_len;
    uint32_t msg_len;
    uint32_t sig_len;
} Header;

static Word tls_rsa_scheme(uint32_t op, uint32_t hash_len) {
    if (op == OP_RSA_PKCS1) {
        if (hash_len == 32) return 0x401;
        if (hash_len == 48) return 0x501;
        if (hash_len == 64) return 0x601;
    } else {
        if (hash_len == 32) return 0x804;
        if (hash_len == 48) return 0x805;
        if (hash_len == 64) return 0x806;
    }
    assert(0);
    return 0;
}

static Word tls_ecdsa_scheme(uint32_t hash_len) {
    if (hash_len == 32) return 0x403;
    if (hash_len == 48) return 0x503;
    if (hash_len == 64) return 0x603;
    assert(0);
    return 0;
}

static unsigned char *grow(unsigned char **buf, size_t *cap, size_t need) {
    size_t want = need == 0 ? 1 : need;
    if (want > *cap) {
        size_t next = *cap ? *cap : 4096;
        while (next < want) next *= 2;
        unsigned char *p = realloc(*buf, next);
        assert(p != NULL);
        *buf = p;
        *cap = next;
    }
    return *buf;
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: verify_vectors <cases.bin>\n");
        return 2;
    }
    FILE *f = fopen(argv[1], "rb");
    if (!f) {
        perror("fopen");
        return 2;
    }

    unsigned char *name_buf = NULL, *key_buf = NULL, *msg_buf = NULL, *sig_buf = NULL;
    size_t name_cap = 0, key_cap = 0, msg_cap = 0, sig_cap = 0;

    uint64_t counts[8] = {0};
    uint64_t big_p256_extra = 0;
    uint64_t expected_valid = 0;
    uint64_t expected_invalid = 0;
    uint64_t ground_truth_mismatches = 0;
    uint64_t disagreements = 0;
    uint64_t internal_mismatches = 0;
    unsigned policy_2047_seen = 0;

    Header h;
    while (fread(&h, sizeof h, 1, f) == 1) {
        assert(h.magic == MAGIC);
        assert(h.expected <= 1u && h.core_ok <= 1u);
        if (h.expected) {
            expected_valid++;
        } else {
            expected_invalid++;
        }
        unsigned char *name = grow(&name_buf, &name_cap, (size_t)h.name_len + 1);
        unsigned char *key = grow(&key_buf, &key_cap, h.key_len);
        unsigned char *msg = grow(&msg_buf, &msg_cap, h.msg_len);
        unsigned char *sig = grow(&sig_buf, &sig_cap, h.sig_len);
        if (h.name_len) assert(fread(name, 1, h.name_len, f) == h.name_len);
        name[h.name_len] = '\0';
        if (h.key_len) assert(fread(key, 1, h.key_len, f) == h.key_len);
        if (h.msg_len) assert(fread(msg, 1, h.msg_len, f) == h.msg_len);
        if (h.sig_len) assert(fread(sig, 1, h.sig_len, f) == h.sig_len);

        Word bare_ok = 0;
        const char *vname = "unknown";

        if (h.op == OP_RSA_PKCS1 || h.op == OP_RSA_PSS) {
            vname = h.op == OP_RSA_PKCS1 ? "bare/rsa_verify(pkcs1)" : "bare/rsa_verify(pss)";
            VerifyArgs direct = {
                h.op == OP_RSA_PSS ? 1 : 0,
                h.hash_len,
                (Word)key,
                h.key_len,
                (Word)msg,
                h.msg_len,
                (Word)sig,
                h.sig_len,
            };
            Word r1 = hirsel_core_test_rsa_verify(&direct);
            VerifyArgs tls = {
                0x804,
                tls_rsa_scheme(h.op, h.hash_len),
                (Word)key,
                h.key_len,
                (Word)msg,
                h.msg_len,
                (Word)sig,
                h.sig_len,
            };
            Word r2 = hirsel_core_test_tls_verify(&tls);
            if (r1 != r2) {
                fprintf(stderr, "INTERNAL MISMATCH file=%s tcId=%u %s direct=%lu tls=%lu\n",
                        (char *)name, h.tc_id, vname, (unsigned long)r1, (unsigned long)r2);
                internal_mismatches++;
            }
            bare_ok = r1;
        } else if (h.op == OP_P256_DER) {
            vname = h.hash_len == 32 ? "bare/tls_verify(p256_sha256)" : "bare/tls_verify(big_ecdsa_p256)";
            if (h.key_len == 65 && key[0] == 4) {
                VerifyArgs tls = {
                    0x403,
                    tls_ecdsa_scheme(h.hash_len),
                    (Word)key,
                    h.key_len,
                    (Word)msg,
                    h.msg_len,
                    (Word)sig,
                    h.sig_len,
                };
                bare_ok = hirsel_core_test_tls_verify(&tls);
            }
        } else if (h.op == OP_P256_P1363) {
            vname = h.hash_len == 32 ? "bare/hirsel_core_p256_verify" : "bare/big_ecdsa(p256)";
            if (h.key_len == 65 && h.sig_len == 64) {
                VerifyArgs big = {
                    32,
                    h.hash_len,
                    (Word)key,
                    h.key_len,
                    (Word)msg,
                    h.msg_len,
                    (Word)sig,
                    h.sig_len,
                };
                Word r_big = hirsel_core_test_big_ecdsa(&big);
                if (h.hash_len == 32) {
                    Word r_fast = hirsel_core_p256_verify(key, msg, h.msg_len, sig);
                    big_p256_extra++;
                    if (r_fast != r_big) {
                        fprintf(stderr, "INTERNAL MISMATCH file=%s tcId=%u p256_verify=%lu big_ecdsa=%lu\n",
                                (char *)name, h.tc_id, (unsigned long)r_fast, (unsigned long)r_big);
                        internal_mismatches++;
                    }
                    bare_ok = r_fast;
                } else {
                    bare_ok = r_big;
                }
            }
        } else if (h.op == OP_P384_DER) {
            vname = "bare/tls_verify(big_ecdsa_p384)";
            if (h.key_len == 97 && key[0] == 4) {
                VerifyArgs tls = {
                    0x503,
                    tls_ecdsa_scheme(h.hash_len),
                    (Word)key,
                    h.key_len,
                    (Word)msg,
                    h.msg_len,
                    (Word)sig,
                    h.sig_len,
                };
                bare_ok = hirsel_core_test_tls_verify(&tls);
            }
        } else if (h.op == OP_P384_P1363) {
            vname = "bare/big_ecdsa(p384)";
            if (h.key_len == 97 && h.sig_len == 96) {
                VerifyArgs big = {
                    48,
                    h.hash_len,
                    (Word)key,
                    h.key_len,
                    (Word)msg,
                    h.msg_len,
                    (Word)sig,
                    h.sig_len,
                };
                bare_ok = hirsel_core_test_big_ecdsa(&big);
            }
        } else if (h.op == OP_ED25519) {
            vname = "bare/hirsel_core_ed_verify";
            Word r1 = (h.key_len == 32 && h.sig_len == 64)
                ? hirsel_core_ed_verify(key, msg, h.msg_len, sig)
                : 0;
            Word r2 = 0;
            if (h.key_len == 32) {
                VerifyArgs tls = {
                    0x807,
                    0x807,
                    (Word)key,
                    h.key_len,
                    (Word)msg,
                    h.msg_len,
                    (Word)sig,
                    h.sig_len,
                };
                r2 = hirsel_core_test_tls_verify(&tls);
            }
            if (r1 != r2) {
                fprintf(stderr, "INTERNAL MISMATCH file=%s tcId=%u ed_verify=%lu tls_verify=%lu\n",
                        (char *)name, h.tc_id, (unsigned long)r1, (unsigned long)r2);
                internal_mismatches++;
            }
            bare_ok = r1;
        } else {
            assert(0);
        }

        counts[h.op]++;
        /*
         * Documented TLS policy difference (docs/spec/tls.md vs docs/spec/core-crypto.md):
         * bare/verify_big.hirsel enforces a strict 2048-bit RSA modulus floor for peer
         * certificates and handshake signatures, whereas core.rsa enforces a 256-byte
         * (2041-bit) floor. rsa/rsa_widths_sha256_test.json tcId 1 (PKCS#1) and tcId 3
         * (PSS) use a valid 2047-bit modulus: assert core=1 and bare=0 on both.
         */
        if (strcmp((char *)name, "rsa/rsa_widths_sha256_test.json") == 0
            && ((h.op == OP_RSA_PKCS1 && h.tc_id == 1u)
                || (h.op == OP_RSA_PSS && h.tc_id == 3u))) {
            unsigned bit = (h.tc_id == 1u) ? 1u : 2u;
            if (h.expected != 1u || h.core_ok != 1u || bare_ok != 0) {
                fprintf(stderr, "POLICY MISMATCH file=%s tcId=%u verifier=%s expected=%u core=%u bare=%lu (expected 1/1/0)\n",
                        (char *)name, h.tc_id, vname, h.expected, h.core_ok, (unsigned long)bare_ok);
                disagreements++;
            } else {
                policy_2047_seen |= bit;
            }
        } else {
            if (h.core_ok != h.expected) {
                fprintf(stderr, "GROUND TRUTH MISMATCH (core) file=%s tcId=%u verifier=%s expected=%u core=%u\n",
                        (char *)name, h.tc_id, vname, h.expected, h.core_ok);
                ground_truth_mismatches++;
            }
            if (bare_ok != (Word)h.expected) {
                fprintf(stderr, "GROUND TRUTH MISMATCH (bare) file=%s tcId=%u verifier=%s expected=%u bare=%lu\n",
                        (char *)name, h.tc_id, vname, h.expected, (unsigned long)bare_ok);
                ground_truth_mismatches++;
            }
            if (bare_ok != (Word)h.core_ok) {
                fprintf(stderr, "DISAGREE file=%s tcId=%u verifier=%s core=%u bare=%lu\n",
                        (char *)name, h.tc_id, vname, h.core_ok, (unsigned long)bare_ok);
                disagreements++;
            }
        }
    }

    assert(feof(f));
    fclose(f);
    free(name_buf);
    free(key_buf);
    free(msg_buf);
    free(sig_buf);

    if (expected_valid == 0 || expected_invalid == 0) {
        fprintf(stderr, "DEGENERATE ground truth counts valid=%llu invalid=%llu\n",
                (unsigned long long)expected_valid, (unsigned long long)expected_invalid);
        ground_truth_mismatches++;
    }

    if (policy_2047_seen != 3u) {
        fprintf(stderr, "MISSING documented 2047-bit policy cases (mask=%u, expected=3)\n", policy_2047_seen);
        disagreements++;
    }

    printf("verify_vectors summary:\n");
    printf("  rsa_verify(pkcs1): %llu\n", (unsigned long long)counts[OP_RSA_PKCS1]);
    printf("  rsa_verify(pss):   %llu\n", (unsigned long long)counts[OP_RSA_PSS]);
    printf("  p256_der:          %llu\n", (unsigned long long)counts[OP_P256_DER]);
    printf("  p256_p1363:        %llu (also checked via big_ecdsa: %llu)\n",
           (unsigned long long)counts[OP_P256_P1363], (unsigned long long)big_p256_extra);
    printf("  p384_der:          %llu\n", (unsigned long long)counts[OP_P384_DER]);
    printf("  p384_p1363:        %llu\n", (unsigned long long)counts[OP_P384_P1363]);
    printf("  ed_verify:         %llu\n", (unsigned long long)counts[OP_ED25519]);
    printf("  ground_truth valid=%llu invalid=%llu mismatches=%llu\n",
           (unsigned long long)expected_valid, (unsigned long long)expected_invalid,
           (unsigned long long)ground_truth_mismatches);
    printf("  policy_2047_asserted=2 disagreements=%llu internal_mismatches=%llu\n",
           (unsigned long long)disagreements, (unsigned long long)internal_mismatches);

    return (disagreements == 0 && internal_mismatches == 0 && ground_truth_mismatches == 0) ? 0 : 1;
}
