#include "hirsel_tls_provider.h"
#include <limits.h>
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <string.h>

static int valid(ht_input in) { return !in.n || in.p; }

static EVP_PKEY *private_key(ht_algorithm alg, ht_input seed) {
    if (seed.n != 32 || !seed.p || (alg != HT_ED25519 && alg != HT_X25519)) return NULL;
    return EVP_PKEY_new_raw_private_key(alg == HT_ED25519 ? EVP_PKEY_ED25519 : EVP_PKEY_X25519,
                                        NULL, seed.p, 32);
}

int ht_public(ht_algorithm alg, ht_input secret, ht_output out) {
    EVP_PKEY *key = private_key(alg, secret);
    int ok = key && out.n == 32 && out.p &&
             EVP_PKEY_get_raw_public_key(key, out.p, &out.n) == 1;
    EVP_PKEY_free(key);
    return ok;
}

int ht_generate(ht_algorithm alg, ht_output secret, ht_output public_key) {
    if (!secret.p || secret.n != 32) return 0;
    if (RAND_priv_bytes(secret.p, 32) == 1 &&
        ht_public(alg, (ht_input){secret.p, 32}, public_key)) return 1;
    OPENSSL_cleanse(secret.p, 32);
    return 0;
}

int ht_sign(ht_input seed, ht_input msg, ht_output sig) {
    EVP_PKEY *key = private_key(HT_ED25519, seed);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    int ok = key && ctx && valid(msg) && sig.n == 64 && sig.p &&
             EVP_DigestSignInit(ctx, NULL, NULL, NULL, key) == 1 &&
             EVP_DigestSign(ctx, sig.p, &sig.n, msg.p, msg.n) == 1;
    EVP_MD_CTX_free(ctx);
    EVP_PKEY_free(key);
    return ok;
}

int ht_verify(ht_input pub, ht_input msg, ht_input sig) {
    if (pub.n != 32 || !pub.p || sig.n != 64 || !sig.p || !valid(msg)) return 0;
    EVP_PKEY *key = EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519, NULL, pub.p, 32);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    int ok = key && ctx && EVP_DigestVerifyInit(ctx, NULL, NULL, NULL, key) == 1 &&
             EVP_DigestVerify(ctx, sig.p, sig.n, msg.p, msg.n) == 1;
    EVP_MD_CTX_free(ctx);
    EVP_PKEY_free(key);
    return ok;
}

int ht_agree(ht_input secret, ht_input peer, ht_output out) {
    if (peer.n != 32 || !peer.p || out.n != 32 || !out.p) return 0;
    EVP_PKEY *key = private_key(HT_X25519, secret);
    EVP_PKEY *pub = EVP_PKEY_new_raw_public_key(EVP_PKEY_X25519, NULL, peer.p, 32);
    EVP_PKEY_CTX *ctx = key ? EVP_PKEY_CTX_new(key, NULL) : NULL;
    int ok = ctx && pub && EVP_PKEY_derive_init(ctx) == 1 &&
             EVP_PKEY_derive_set_peer(ctx, pub) == 1 &&
             EVP_PKEY_derive(ctx, out.p, &out.n) == 1;
    if (!ok) OPENSSL_cleanse(out.p, 32);
    EVP_PKEY_CTX_free(ctx);
    EVP_PKEY_free(pub);
    EVP_PKEY_free(key);
    return ok;
}

static int crypt_packet(int seal, ht_cipher alg, ht_input key, ht_input nonce, ht_input aad,
                        ht_input data, ht_output out) {
    if (!valid(key) || !valid(nonce) || !valid(aad) || !valid(data) || (out.n && !out.p) ||
        nonce.n != 12 || data.n > INT_MAX || aad.n > INT_MAX || (!seal && data.n < 16)) return 0;
    size_t len = data.n - (seal ? 0 : 16);
    if (out.n != len + (seal ? 16 : 0)) return 0;
    const EVP_CIPHER *cipher = NULL;
    if (alg == HT_AES_GCM && key.n == 16) cipher = EVP_aes_128_gcm();
    if (alg == HT_AES_GCM && key.n == 32) cipher = EVP_aes_256_gcm();
    if (alg == HT_CHACHA20_POLY1305 && key.n == 32) cipher = EVP_chacha20_poly1305();
    if (!cipher) return 0;
    unsigned char *buf = seal ? out.p : OPENSSL_malloc(len + 16);
    EVP_CIPHER_CTX *ctx = EVP_CIPHER_CTX_new();
    int used = 0, tail = 0;
    int ok = ctx && buf &&
        EVP_CipherInit_ex(ctx, cipher, NULL, key.p, nonce.p, seal) == 1 &&
        (!aad.n || EVP_CipherUpdate(ctx, NULL, &tail, aad.p, (int)aad.n) == 1) &&
        (!len || EVP_CipherUpdate(ctx, buf, &used, data.p, (int)len) == 1) &&
        (size_t)used == len &&
        (seal || EVP_CIPHER_CTX_ctrl(ctx, EVP_CTRL_AEAD_SET_TAG, 16, (void *)(data.p + len)) == 1) &&
        EVP_CipherFinal_ex(ctx, buf + used, &tail) == 1 && tail == 0 &&
        (!seal || EVP_CIPHER_CTX_ctrl(ctx, EVP_CTRL_AEAD_GET_TAG, 16, buf + len) == 1);
    EVP_CIPHER_CTX_free(ctx);
    if (!seal) {
        if (ok && len) memcpy(out.p, buf, len);
        OPENSSL_clear_free(buf, len + 16);
    }
    return ok;
}

int ht_aead_seal(ht_cipher alg, ht_input k, ht_input iv, ht_input aad, ht_input in, ht_output out) {
    return crypt_packet(1, alg, k, iv, aad, in, out);
}

int ht_aead_open(ht_cipher alg, ht_input k, ht_input iv, ht_input aad, ht_input in, ht_output out) {
    return crypt_packet(0, alg, k, iv, aad, in, out);
}
