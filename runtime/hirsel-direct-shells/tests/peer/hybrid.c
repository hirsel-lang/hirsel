#include <openssl/opensslv.h>
#if OPENSSL_VERSION_NUMBER < 0x30500000L
// OpenSSL 3 provider glue. Keep this provider private to BridgeHybrid1
// contexts. libssl owns the transcript, HKDF, Finished and record layer.
#include "../../../hirsel-rt-tls/native/pq.h"
#include <openssl/core_dispatch.h>
#include <openssl/core_names.h>
#include <openssl/params.h>
#include <openssl/provider.h>
#include <openssl/rand.h>
#include <openssl/tls1.h>
#include <string.h>

#define GROUP "X25519MLKEM768"
#define METHOD "HIRSEL-X25519MLKEM768"

typedef struct {
    uint8_t share[1216], state[2432];
    int public_key, private_key;
} hybrid_key;

static void *key_new(void *ctx) {
    (void)ctx;
    return OPENSSL_zalloc(sizeof(hybrid_key));
}

static void key_free(void *key) {
    OPENSSL_clear_free(key, sizeof(hybrid_key));
}

static int key_has(const void *p, int selection) {
    const hybrid_key *k = p;
    return k && (!(selection & OSSL_KEYMGMT_SELECT_PUBLIC_KEY) || k->public_key) &&
                (!(selection & OSSL_KEYMGMT_SELECT_PRIVATE_KEY) || k->private_key);
}

static int group_ok(const OSSL_PARAM *params) {
    const OSSL_PARAM *p = params ? OSSL_PARAM_locate_const(params, OSSL_PKEY_PARAM_GROUP_NAME) : NULL;
    const char *name = NULL;
    return !p || (OSSL_PARAM_get_utf8_string_ptr(p, &name) && !strcmp(name, GROUP));
}

static void *gen_init(void *ctx, int selection, const OSSL_PARAM *params) {
    (void)ctx;
    if (!group_ok(params)) return NULL;
    int *sel = OPENSSL_malloc(sizeof *sel);
    if (sel) *sel = selection;
    return sel;
}

static int gen_set(void *ctx, const OSSL_PARAM *params) {
    (void)ctx;
    return group_ok(params);
}

static const OSSL_PARAM *gen_settable(void *gen, void *ctx) {
    (void)gen;
    (void)ctx;
    static const OSSL_PARAM fields[] = {
        OSSL_PARAM_utf8_string(OSSL_PKEY_PARAM_GROUP_NAME, NULL, 0), OSSL_PARAM_END
    };
    return fields;
}

static void gen_free(void *p) { OPENSSL_free(p); }

static void *generate(void *ctx, OSSL_CALLBACK *cb, void *arg) {
    (void)cb;
    (void)arg;
    hybrid_key *key = key_new(NULL);
    if (key && (*(int *)ctx & OSSL_KEYMGMT_SELECT_KEYPAIR)) {
        uint8_t seed[96];
        int ok = RAND_priv_bytes(seed, sizeof seed);
        if (ok == 1) {
            hirsel_core_hybrid_offer(seed, key->share, key->state);
            key->public_key = key->private_key = 1;
        } else {
            key_free(key);
            key = NULL;
        }
        OPENSSL_cleanse(seed, sizeof seed);
    }
    return key;
}

static const OSSL_PARAM *key_gettable(void *ctx) {
    (void)ctx;
    static const OSSL_PARAM fields[] = {
        OSSL_PARAM_int(OSSL_PKEY_PARAM_BITS, NULL),
        OSSL_PARAM_int(OSSL_PKEY_PARAM_SECURITY_BITS, NULL),
        OSSL_PARAM_int(OSSL_PKEY_PARAM_MAX_SIZE, NULL),
        OSSL_PARAM_utf8_string(OSSL_PKEY_PARAM_GROUP_NAME, NULL, 0),
        OSSL_PARAM_octet_string(OSSL_PKEY_PARAM_ENCODED_PUBLIC_KEY, NULL, 0),
        OSSL_PARAM_END
    };
    return fields;
}

static int key_get(void *arg, OSSL_PARAM *params) {
    hybrid_key *key = arg;
    OSSL_PARAM *p = OSSL_PARAM_locate(params, OSSL_PKEY_PARAM_BITS);
    if (p && !OSSL_PARAM_set_int(p, 256)) return 0;
    p = OSSL_PARAM_locate(params, OSSL_PKEY_PARAM_SECURITY_BITS);
    if (p && !OSSL_PARAM_set_int(p, 128)) return 0;
    p = OSSL_PARAM_locate(params, OSSL_PKEY_PARAM_MAX_SIZE);
    if (p && !OSSL_PARAM_set_int(p, 1120)) return 0;
    p = OSSL_PARAM_locate(params, OSSL_PKEY_PARAM_GROUP_NAME);
    if (p && !OSSL_PARAM_set_utf8_string(p, GROUP)) return 0;
    p = OSSL_PARAM_locate(params, OSSL_PKEY_PARAM_ENCODED_PUBLIC_KEY);
    return !p || (key->public_key && OSSL_PARAM_set_octet_string(p, key->share, sizeof key->share));
}

static const OSSL_PARAM *key_settable(void *ctx) {
    (void)ctx;
    static const OSSL_PARAM fields[] = {
        OSSL_PARAM_octet_string(OSSL_PKEY_PARAM_ENCODED_PUBLIC_KEY, NULL, 0), OSSL_PARAM_END
    };
    return fields;
}

static int key_set(void *arg, const OSSL_PARAM *params) {
    hybrid_key *key = arg;
    const OSSL_PARAM *p = OSSL_PARAM_locate_const(params, OSSL_PKEY_PARAM_ENCODED_PUBLIC_KEY);
    if (!p || p->data_type != OSSL_PARAM_OCTET_STRING || !p->data ||
        p->data_size != sizeof key->share || key->private_key) return 0;
    memcpy(key->share, p->data, sizeof key->share);
    key->public_key = 1;
    return 1;
}

static void *kem_new(void *ctx) {
    (void)ctx;
    return OPENSSL_zalloc(sizeof(hybrid_key *));
}

static int kem_init(void *ctx, void *key, const OSSL_PARAM *params) {
    (void)params;
    *(hybrid_key **)ctx = key;
    return key != NULL;
}

static int encaps(void *ctx, unsigned char *out, size_t *n, unsigned char *secret, size_t *m) {
    hybrid_key *key = *(hybrid_key **)ctx;
    if (!key || !key->public_key || !n || !m) return 0;
    *n = 1120;
    *m = 64;
    if (!out || !secret) return 1;
    uint8_t seed[64];
    int ok = RAND_priv_bytes(seed, sizeof seed) == 1 &&
             hirsel_core_hybrid_answer(seed, key->share, sizeof key->share, out, secret);
    OPENSSL_cleanse(seed, sizeof seed);
    return ok;
}

static int decaps(void *ctx, unsigned char *secret, size_t *m, const unsigned char *in, size_t n) {
    hybrid_key *key = *(hybrid_key **)ctx;
    if (!key || !key->private_key || !m || !in || n != 1120) return 0;
    *m = 64;
    if (!secret) return 1;
    key->private_key = 0;
    return hirsel_core_hybrid_finish(key->state, in, n, secret);
}

#define METHOD_FN(id, fn) {OSSL_FUNC_##id, (void (*)(void))fn}
static const OSSL_DISPATCH keys[] = {
    METHOD_FN(KEYMGMT_NEW, key_new), METHOD_FN(KEYMGMT_FREE, key_free),
    METHOD_FN(KEYMGMT_HAS, key_has), METHOD_FN(KEYMGMT_GEN_INIT, gen_init),
    METHOD_FN(KEYMGMT_GEN_SET_PARAMS, gen_set), METHOD_FN(KEYMGMT_GEN_SETTABLE_PARAMS, gen_settable),
    METHOD_FN(KEYMGMT_GEN, generate), METHOD_FN(KEYMGMT_GEN_CLEANUP, gen_free),
    METHOD_FN(KEYMGMT_GET_PARAMS, key_get), METHOD_FN(KEYMGMT_GETTABLE_PARAMS, key_gettable),
    METHOD_FN(KEYMGMT_SET_PARAMS, key_set), METHOD_FN(KEYMGMT_SETTABLE_PARAMS, key_settable),
    {0, NULL}
};
static const OSSL_DISPATCH kem[] = {
    METHOD_FN(KEM_NEWCTX, kem_new), METHOD_FN(KEM_FREECTX, gen_free),
    METHOD_FN(KEM_ENCAPSULATE_INIT, kem_init), METHOD_FN(KEM_ENCAPSULATE, encaps),
    METHOD_FN(KEM_DECAPSULATE_INIT, kem_init), METHOD_FN(KEM_DECAPSULATE, decaps),
    {0, NULL}
};

static const OSSL_ALGORITHM *query(void *ctx, int op, int *no_cache) {
    (void)ctx;
    *no_cache = 0;
    static const OSSL_ALGORITHM keymgmt[] = {{METHOD, "provider=hirsel", keys, NULL}, {0}};
    static const OSSL_ALGORITHM exchange[] = {{METHOD, "provider=hirsel", kem, NULL}, {0}};
    return op == OSSL_OP_KEYMGMT ? keymgmt : op == OSSL_OP_KEM ? exchange : NULL;
}

static int capabilities(void *ctx, const char *name, OSSL_CALLBACK *cb, void *arg) {
    (void)ctx;
    if (strcmp(name, "TLS-GROUP")) return 0;
    unsigned id = 0x11ec, bits = 128, is_kem = 1;
    int tls = TLS1_3_VERSION, disabled = -1;
    OSSL_PARAM p[] = {
        OSSL_PARAM_utf8_string(OSSL_CAPABILITY_TLS_GROUP_NAME, GROUP, sizeof GROUP),
        OSSL_PARAM_utf8_string(OSSL_CAPABILITY_TLS_GROUP_NAME_INTERNAL, GROUP, sizeof GROUP),
        OSSL_PARAM_utf8_string(OSSL_CAPABILITY_TLS_GROUP_ALG, METHOD, sizeof METHOD),
        OSSL_PARAM_uint(OSSL_CAPABILITY_TLS_GROUP_ID, &id),
        OSSL_PARAM_uint(OSSL_CAPABILITY_TLS_GROUP_SECURITY_BITS, &bits),
        OSSL_PARAM_uint(OSSL_CAPABILITY_TLS_GROUP_IS_KEM, &is_kem),
        OSSL_PARAM_int(OSSL_CAPABILITY_TLS_GROUP_MIN_TLS, &tls),
        OSSL_PARAM_int(OSSL_CAPABILITY_TLS_GROUP_MAX_TLS, &tls),
        OSSL_PARAM_int(OSSL_CAPABILITY_TLS_GROUP_MIN_DTLS, &disabled),
        OSSL_PARAM_int(OSSL_CAPABILITY_TLS_GROUP_MAX_DTLS, &disabled),
        OSSL_PARAM_END
    };
    return cb(p, arg);
}

int ht_hybrid_init(const OSSL_CORE_HANDLE *handle, const OSSL_DISPATCH *in,
                   const OSSL_DISPATCH **out, void **ctx) {
    static const OSSL_DISPATCH methods[] = {
        METHOD_FN(PROVIDER_QUERY_OPERATION, query),
        METHOD_FN(PROVIDER_GET_CAPABILITIES, capabilities),
        {0, NULL}
    };
    (void)in;
    *ctx = (void *)handle;
    *out = methods;
    return 1;
}
#endif
