#include "hirsel_tls_provider.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <openssl/crypto.h>

#define IN(x) ((ht_input){x, sizeof(x)})
#define OUT(x) ((ht_output){x, sizeof(x)})
#define EMPTY ((ht_input){0})

static void decode(ht_output out, const char *hex) {
    long n;
    uint8_t *p = OPENSSL_hexstr2buf(hex, &n);
    assert(p && (size_t)n == out.n);
    memcpy(out.p, p, out.n);
    OPENSSL_free(p);
}

static void ed25519(void) {
    uint8_t sk[32], pk[32], sig[64], expected[64], want[32];
    decode(OUT(sk), "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    decode(OUT(want), "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
    decode(OUT(expected), "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
                          "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
    assert(ht_public(HT_ED25519, IN(sk), OUT(pk)) && !memcmp(pk, want, 32));
    assert(ht_sign(IN(sk), EMPTY, OUT(sig)) && !memcmp(sig, expected, 64));
    assert(ht_verify(IN(pk), EMPTY, IN(sig)));
    sig[62] ^= 1;
    assert(!ht_verify(IN(pk), EMPTY, IN(sig)));
    assert(ht_generate(HT_ED25519, OUT(sk), OUT(pk)));
    assert(!ht_verify(IN(pk), EMPTY, IN(expected)));
}

static void x25519(void) {
    uint8_t sk[32], pk[32], shared[32], expected[32], zero[32] = {0};
    decode(OUT(sk), "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a");
    decode(OUT(pk), "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
    decode(OUT(expected), "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742");
    assert(ht_agree(IN(sk), IN(pk), OUT(shared)) && !memcmp(shared, expected, 32));
    assert(!ht_agree(IN(sk), IN(zero), OUT(shared)) && !memcmp(shared, zero, 32));
    assert(ht_generate(HT_X25519, OUT(sk), OUT(pk)));
}

static void aead(ht_cipher alg, ht_input key, ht_input iv, ht_input aad, ht_input plain,
                 const char *hex) {
    uint8_t wire[256], want[256], output[256];
    size_t n = plain.n + 16;
    assert(n <= sizeof wire);
    decode((ht_output){want, n}, hex);
    assert(ht_aead_seal(alg, key, iv, aad, plain, (ht_output){wire, n}));
    assert(!memcmp(wire, want, n));
    ht_output out = {output, plain.n};
    assert(ht_aead_open(alg, key, iv, aad, (ht_input){wire, n}, out));
    assert(!memcmp(output, plain.p, plain.n));
    wire[n - 1] ^= 1;
    memset(output, 0x5a, sizeof output);
    assert(!ht_aead_open(alg, key, iv, aad, (ht_input){wire, n}, out));
    assert(!ht_aead_seal(alg, key, iv, aad, plain, (ht_output){wire, n - 1}));
    assert(!ht_aead_open(alg, key, EMPTY, aad, (ht_input){want, n}, out));
    for (size_t i = 0; i < sizeof output; ++i) assert(output[i] == 0x5a);
}

int main(void) {
    ed25519();
    x25519();
    uint8_t key[32] = {0}, iv[12] = {0}, aad[12], block[16] = {0};
    aead(HT_AES_GCM, (ht_input){key, 16}, IN(iv), EMPTY, IN(block),
         "0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf");
    aead(HT_AES_GCM, IN(key), IN(iv), EMPTY, IN(block),
         "cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919");
    decode(OUT(key), "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f");
    decode(OUT(iv), "070000004041424344454647");
    decode(OUT(aad), "50515253c0c1c2c3c4c5c6c7");
    const uint8_t text[] = "Ladies and Gentlemen of the class of '99: If I could offer you "
                           "only one tip for the future, sunscreen would be it.";
    aead(HT_CHACHA20_POLY1305, IN(key), IN(iv), IN(aad), (ht_input){text, sizeof text - 1},
         "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d6"
         "3dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b36"
         "92ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc"
         "3ff4def08e4b7a9de576d26586cec64b61161ae10b594f09e26a7e902ecbd0600691");
    puts("RFC 8032 Ed25519, RFC 7748 X25519, NIST AES-128/256-GCM and RFC 8439 ChaCha20-Poly1305 passed");
}
