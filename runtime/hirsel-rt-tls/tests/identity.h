#include "hirsel_tls_provider.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <openssl/err.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>

#define IN(x) ((ht_input){(const uint8_t *)(x), sizeof(x) - 1})
#define OUT(x) ((ht_output){(x), sizeof(x)})
#define EMPTY ((ht_input){0})

typedef struct {
    uint8_t cert[2048], key[256];
    ht_input der, pkcs8;
} identity;
static void generate(identity *id, EVP_PKEY *key, long serial) {
    X509 *x = X509_new();
    assert(x && key && X509_set_version(x, 2));
    assert(ASN1_INTEGER_set(X509_get_serialNumber(x), serial));
    assert(X509_gmtime_adj(X509_getm_notBefore(x), -60));
    assert(X509_gmtime_adj(X509_getm_notAfter(x), 3600));
    assert(X509_set_pubkey(x, key));
    X509_NAME *name = X509_get_subject_name(x);
    assert(X509_NAME_add_entry_by_txt(name, "CN", MBSTRING_ASC,
                                      (unsigned char *)"localhost", -1, -1, 0));
    assert(X509_set_issuer_name(x, name));
    X509_EXTENSION *san = X509V3_EXT_conf_nid(NULL, NULL, NID_subject_alt_name, "DNS:localhost");
    assert(san && X509_add_ext(x, san, -1));
    X509_EXTENSION_free(san);
    assert(X509_sign(x, key, NULL));
    unsigned char *p = id->cert;
    assert(i2d_X509(x, NULL) <= (int)sizeof id->cert);
    int n = i2d_X509(x, &p);
    assert(n > 0);
    id->der = (ht_input){id->cert, (size_t)n};
    p = id->key;
    PKCS8_PRIV_KEY_INFO *pk = EVP_PKEY2PKCS8(key);
    assert(pk && i2d_PKCS8_PRIV_KEY_INFO(pk, NULL) <= (int)sizeof id->key);
    n = i2d_PKCS8_PRIV_KEY_INFO(pk, &p);
    assert(n > 0);
    id->pkcs8 = (ht_input){id->key, (size_t)n};
    PKCS8_PRIV_KEY_INFO_free(pk);
    X509_free(x);
}
