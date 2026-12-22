#define OPENSSL_SUPPRESS_DEPRECATED
#include <arpa/inet.h>
#include <assert.h>
#include <openssl/pem.h>
#include <openssl/rsa.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "rsa.h"

static BN_CTX *bn;

static BIGNUM *number(void) {
    BIGNUM *n = BN_new();
    assert(n);
    return n;
}

static void set(BIGNUM *to, const BIGNUM *from) { assert(BN_copy(to, from)); }

// The PKCS#8 fields of p, q and d. OpenSSL recomputes nothing.
static EVP_PKEY *assemble(BIGNUM *n, BIGNUM *e, BIGNUM *d, BIGNUM *p, BIGNUM *q) {
    BIGNUM *dp = number(), *dq = number(), *inverse = number(), *less = number();
    assert(BN_sub(less, p, BN_value_one()) && BN_mod(dp, d, less, bn));
    assert(BN_sub(less, q, BN_value_one()) && BN_mod(dq, d, less, bn));
    assert(BN_mod_inverse(inverse, q, p, bn));
    BN_free(less);
    RSA *rsa = RSA_new();
    EVP_PKEY *key = EVP_PKEY_new();
    assert(rsa && key && RSA_set0_key(rsa, n, e, d) && RSA_set0_factors(rsa, p, q));
    assert(RSA_set0_crt_params(rsa, dp, dq, inverse) && EVP_PKEY_assign_RSA(key, rsa));
    return key;
}

static void prime(BIGNUM *p, int bits) { assert(BN_generate_prime_ex(p, bits, 0, NULL, NULL, NULL)); }

// EVP_RSA_gen rounds an odd size down.
static EVP_PKEY *generate(int bits) {
    BIGNUM *n = number(), *e = number(), *d = number(), *p = number(), *q = number(), *a = number(), *b = number();
    assert(BN_set_word(e, RSA_F4));
    do {
        if (bits == COMPOSITE) {
            prime(a, bits / 4);
            prime(b, bits / 4);
            assert(BN_mul(p, a, b, bn));
        } else prime(p, (bits + 1) / 2);
        prime(q, bits / 2);
        assert(BN_mul(n, p, q, bn) && BN_sub(a, p, BN_value_one()) && BN_sub(b, q, BN_value_one()));
        assert(BN_mul(a, a, b, bn));
    } while (BN_num_bits(n) != bits || BN_is_one(p) || !BN_mod_inverse(d, e, a, bn));
    BN_free(a);
    BN_free(b);
    return assemble(n, e, d, p, q);
}

// NIST publishes n, e and d. A square root of 1 modulo n other than -1 splits n.
static EVP_PKEY *factor(BIGNUM *n, BIGNUM *e, BIGNUM *d) {
    BIGNUM *odd = number(), *x = number(), *y = number(), *p = number(), *q = number(), *last = number();
    assert(BN_mul(odd, e, d, bn) && BN_sub_word(odd, 1) && BN_sub(last, n, BN_value_one()));
    int twos = 0;
    while (!BN_is_bit_set(odd, twos)) twos++;
    assert(BN_rshift(odd, odd, twos));
    for (;;) {
        assert(BN_rand_range(x, n) && BN_mod_exp(x, x, odd, n, bn));
        for (int i = 0; i < twos && !BN_is_one(x) && BN_cmp(x, last); i++) {
            assert(BN_mod_sqr(y, x, n, bn));
            if (BN_is_one(y)) {
                assert(BN_sub_word(x, 1) && BN_gcd(p, x, n, bn) && BN_div(q, NULL, n, p, bn));
                BN_free(odd);
                BN_free(x);
                BN_free(y);
                BN_free(last);
                return assemble(n, e, d, p, q);
            }
            set(x, y);
        }
    }
}

static int encode(EVP_PKEY *key, unsigned char *out) {
    PKCS8_PRIV_KEY_INFO *info = EVP_PKEY2PKCS8(key);
    int n = i2d_PKCS8_PRIV_KEY_INFO(info, &out);
    assert(info && n > 0);
    PKCS8_PRIV_KEY_INFO_free(info);
    return n;
}

static void put(FILE *f, const void *p, size_t n) { assert(fwrite(p, 1, n, f) == n); }

static void record(FILE *f, int kind, EVP_PKEY *key, const unsigned char *msg, size_t len,
                   const unsigned char *sig, size_t size) {
    unsigned char doc[4096], public[1024], *end = public;
    Vector v = {kind, encode(key, doc), i2d_PublicKey(key, &end), len, size};
    put(f, &v, sizeof v);
    put(f, doc, v.key);
    put(f, public, v.public);
    put(f, msg, len);
    put(f, sig, size);
}

static void sign(FILE *f, int kind, EVP_PKEY *key) {
    unsigned char msg[300], sig[1024];
    for (size_t i = 0; i < sizeof msg; i++) msg[i] = i * 7;
    for (size_t len = 0; len <= sizeof msg; len += 150) {
        size_t size = kind == SIGNS ? sizeof sig : 0;
        EVP_MD_CTX *md = EVP_MD_CTX_new();
        if (size) assert(EVP_DigestSignInit(md, NULL, EVP_sha256(), NULL, key) == 1
                         && EVP_DigestSign(md, sig, &size, msg, len) == 1);
        EVP_MD_CTX_free(md);
        record(f, kind, key, msg, len, sig, size);
    }
}

static void published(FILE *f) {
    FILE *in = fopen("SigGen15-SHA256.txt", "r");
    char line[2048], text[2][1024];
    BIGNUM *part[3] = {NULL};
    EVP_PKEY *key = NULL;
    int cases = 0;
    assert(in);
    while (fgets(line, sizeof line, in)) {
        for (int i = 0; i < 3; i++) if (line[0] == "ned"[i] && line[1] == ' ') assert(BN_hex2bn(&part[i], line + 4));
        if (!strncmp(line, "d = ", 4)) {
            key = factor(part[0], part[1], part[2]);
            memset(part, 0, sizeof part);
        }
        if (sscanf(line, "Msg = %1023s", text[0]) == 1) continue;
        if (sscanf(line, "S = %1023s", text[1]) != 1) continue;
        long n[2];
        unsigned char *raw[2];
        for (int i = 0; i < 2; i++) assert((raw[i] = OPENSSL_hexstr2buf(text[i], &n[i])));
        record(f, SIGNS, key, raw[0], n[0], raw[1], n[1]);
        cases++;
    }
    assert(cases == 20 && !fclose(in));
}

static X509 *issue(const char *name, EVP_PKEY *public, const char *ca, EVP_PKEY *signer) {
    X509 *cert = X509_new();
    X509_NAME *subject = X509_NAME_new(), *issuer = X509_NAME_new();
    assert(X509_NAME_add_entry_by_txt(subject, "CN", MBSTRING_ASC, (const void *)name, -1, -1, 0));
    assert(X509_NAME_add_entry_by_txt(issuer, "CN", MBSTRING_ASC, (const void *)ca, -1, -1, 0));
    assert(X509_set_version(cert, 2) && ASN1_INTEGER_set(X509_get_serialNumber(cert), 7));
    assert(X509_gmtime_adj(X509_getm_notBefore(cert), -86400) && X509_gmtime_adj(X509_getm_notAfter(cert), 86400));
    int root = public == signer;
    X509_EXTENSION *e = X509V3_EXT_conf_nid(NULL, NULL, root ? NID_basic_constraints : NID_subject_alt_name,
                                          root ? "critical,CA:TRUE" : "DNS:alpha.test");
    assert(e && X509_add_ext(cert, e, -1) && X509_set_subject_name(cert, subject) && X509_set_issuer_name(cert, issuer));
    assert(X509_set_pubkey(cert, public) && X509_sign(cert, signer, EVP_sha256()));
    X509_EXTENSION_free(e);
    X509_NAME_free(subject);
    X509_NAME_free(issuer);
    return cert;
}

static void save(int bits, const char *suffix, const unsigned char *p, int n) {
    char path[32];
    snprintf(path, sizeof path, "rsa%d.%s", bits, suffix);
    FILE *f = fopen(path, "wb");
    assert(f);
    put(f, p, n);
    assert(!fclose(f));
}

static void check_signer(SSL *s, int bits, int hash) {
    X509 *leaf = SSL_get0_peer_certificate(s);
    int type, digest;
    assert(leaf && SSL_get_verify_result(s) == X509_V_OK && EVP_PKEY_get_bits(X509_get0_pubkey(leaf)) == bits);
    assert(SSL_get_peer_signature_type_nid(s, &type) && type == EVP_PKEY_RSA_PSS);
    assert(SSL_get_peer_signature_nid(s, &digest) && EVP_MD_get_size(EVP_get_digestbynid(digest)) * 8 == hash);
}

static int size_of(const char *leaf) { return atoi(strstr(leaf, "rsa") + 3); }

static void connect_to(SSL_CTX *ctx, int port, int i) {
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK), .sin_port=htons(port)};
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0 && !connect(fd, (void *)&addr, sizeof addr));
    socklen_t len = sizeof addr;
    assert(!getsockname(fd, (void *)&addr, &len));
    assert(write(STDOUT_FILENO, &addr.sin_port, 2) == 2);
    SSL *s = SSL_new(ctx);
    assert(s && SSL_set_fd(s, fd) && SSL_set_tlsext_host_name(s, "alpha.test") && SSL_set1_host(s, "alpha.test"));
    assert(SSL_set1_sigalgs_list(s, accepts[i].offer));
    int done = SSL_connect(s);
    char buf[2];
    if (accepts[i].hash) {
        assert(done == 1);
        check_signer(s, size_of(accepts[i].leaf), accepts[i].hash);
        assert(SSL_read(s, buf, 2) == 2 && !memcmp(buf, "ok", 2));
    } else assert(done != 1);
    SSL_free(s);
    close(fd);
}

static void serve(SSL_CTX *ctx, int listener, int i) {
    int fd = accept(listener, NULL, NULL);
    SSL *s = SSL_new(ctx);
    assert(fd >= 0 && s && SSL_set_fd(s, fd) && SSL_set1_client_sigalgs_list(s, presents[i].offer));
    int done = SSL_accept(s);
    if (presents[i].hash) {
        assert(done == 1);
        check_signer(s, size_of(presents[i].leaf), presents[i].hash);
        assert(SSL_write(s, "ok", 2) == 2);
    } else assert(done != 1);
    SSL_free(s);
    close(fd);
}

int main(int argc, char **argv) {
    assert(argc == 2 && (bn = BN_CTX_new()));
    EVP_PKEY *signer = EVP_EC_gen("P-256");
    X509 *ca = issue("signing CA", signer, "signing CA", signer);
    FILE *f = fopen("rsa-openssl.vector", "wb");
    assert(f);
    published(f);
    for (size_t i = 0; i < sizeof issued / sizeof *issued; i++) {
        EVP_PKEY *key = generate(issued[i]);
        unsigned char doc[4096], *end = doc;
        sign(f, issued[i] == COMPOSITE ? FAULTY : issued[i] > 4096 ? MALFORMED : SIGNS, key);
        save(issued[i], "p8", doc, encode(key, doc));
        X509 *cert = issue("alpha.test", key, "signing CA", signer);
        save(issued[i], "der", doc, i2d_X509(cert, &end));
    }
    static const int refused[] = {1024, 2047};
    for (int i = 0; i < 2; i++) sign(f, MALFORMED, generate(refused[i]));
    assert(!fclose(f));

    SSL_CTX *ctx = SSL_CTX_new(TLS_method());
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION));
    SSL_CTX_set_security_level(ctx, 1);
    assert(SSL_CTX_load_verify_locations(ctx, "server/ca.pem", NULL));
    assert(X509_STORE_add_cert(SSL_CTX_get_cert_store(ctx), ca));
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT, NULL);
    for (int i = 0; i < ACCEPTS; i++) connect_to(ctx, atoi(argv[1]), i);

    assert(SSL_CTX_use_certificate_file(ctx, "server/alpha.der", SSL_FILETYPE_ASN1));
    assert(SSL_CTX_use_PrivateKey_file(ctx, "server/alpha.p8", SSL_FILETYPE_ASN1));
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(listener >= 0 && !bind(listener, (void *)&addr, len) && !listen(listener, 1));
    assert(!getsockname(listener, (void *)&addr, &len) && write(STDOUT_FILENO, &addr.sin_port, 2) == 2);
    for (int i = 0; i < PRESENTS; i++) serve(ctx, listener, i);
    return 0;
}
