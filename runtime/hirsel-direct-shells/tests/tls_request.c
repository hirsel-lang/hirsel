#define _GNU_SOURCE
#define OPENSSL_SUPPRESS_DEPRECATED
#include <arpa/inet.h>
#include <assert.h>
#include <openssl/err.h>
#include <openssl/rsa.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int select_http(SSL *ssl, const unsigned char **out, unsigned char *len,
                       const unsigned char *in, unsigned int n, void *arg) {
    (void)ssl; (void)arg;
    assert(n == 12 && !memcmp(in, "\002h2\010http/1.1", n));
    *out = in + 4;
    *len = 8;
    return SSL_TLSEXT_ERR_OK;
}

static int make_cookie(SSL *ssl, unsigned char *cookie, size_t *len) {
    (void)ssl;
    memset(cookie, 0x37, 128);
    *len = 128;
    return 1;
}

static int check_cookie(SSL *ssl, const unsigned char *cookie, size_t len) {
    unsigned char expected[128];
    size_t n;
    make_cookie(ssl, expected, &n);
    return len == n && !memcmp(cookie, expected, n);
}

static int hellos;
static int client_hello(SSL *ssl, int *alert, void *arg) {
    (void)ssl; (void)alert; (void)arg;
    hellos++;
    return SSL_CLIENT_HELLO_SUCCESS;
}

static EVP_PKEY *key(const char *name) {
    if (!strncmp(name, "rsa", 3)) return EVP_RSA_gen(atoi(name + 3));
    char path[64];
    snprintf(path, sizeof path, "server/%s.p8", name);
    BIO *in = BIO_new_file(path, "rb");
    EVP_PKEY *k = d2i_PrivateKey_bio(in, NULL);
    assert(k);
    BIO_free(in);
    return k;
}

static void extend(X509 *cert, int nid, const char *value) {
    X509_EXTENSION *e = X509V3_EXT_conf_nid(NULL, NULL, nid, value);
    assert(e && X509_add_ext(cert, e, -1));
    X509_EXTENSION_free(e);
}

static char note[6301];

static X509 *issue_named(const char *subject, EVP_PKEY *public, const char *issuer, EVP_PKEY *signer,
                         const char *hash, int pss, const char *mode) {
    static long serial;
    X509 *cert = X509_new();
    X509_NAME *name = X509_NAME_new();
    assert(cert && name && X509_set_version(cert, 2) && ASN1_INTEGER_set(X509_get_serialNumber(cert), ++serial));
    assert(X509_gmtime_adj(X509_getm_notBefore(cert), -86400) && X509_gmtime_adj(X509_getm_notAfter(cert), !strcmp(mode, "expired") ? -60 : 86400));
    assert(X509_NAME_add_entry_by_txt(name, "CN", MBSTRING_ASC, (const void *)issuer, -1, -1, 0));
    assert(X509_set_issuer_name(cert, name));
    X509_NAME_free(name);
    name = X509_NAME_new();
    assert(name && X509_NAME_add_entry_by_txt(name, "CN", MBSTRING_ASC, (const void *)subject, -1, -1, 0));
    if (!strcmp(subject, "leaf")) {
        extend(cert, NID_subject_alt_name, "DNS:alpha.test");
        if (*note) extend(cert, NID_netscape_comment, note);
    } else {
        extend(cert, NID_basic_constraints, !strcmp(mode, "pathlen") ? "critical,CA:TRUE,pathlen:0" :
               !strcmp(mode, "not-ca") ? "critical,CA:FALSE" : "critical,CA:TRUE");
        extend(cert, NID_key_usage, !strcmp(mode, "usage") ? "critical,digitalSignature" : "critical,keyCertSign");
        if (!strcmp(mode, "constrained")) extend(cert, NID_name_constraints, "critical,excluded;DNS:alpha.test");
    }
    assert(X509_set_subject_name(cert, name) && X509_set_pubkey(cert, public));
    EVP_MD_CTX *md = EVP_MD_CTX_new();
    EVP_PKEY_CTX *options;
    assert(md && EVP_DigestSignInit(md, &options, EVP_get_digestbyname(hash), NULL, signer));
    if (pss) assert(EVP_PKEY_CTX_set_rsa_padding(options, RSA_PKCS1_PSS_PADDING) > 0
                    && EVP_PKEY_CTX_set_rsa_pss_saltlen(options, RSA_PSS_SALTLEN_DIGEST) > 0);
    assert(X509_sign_ctx(cert, md));
    EVP_MD_CTX_free(md);
    X509_NAME_free(name);
    return cert;
}

static X509 *issue(const char *subject, EVP_PKEY *public, EVP_PKEY *signer, const char *hash, int pss) {
    return issue_named(subject ? subject : "signature CA", public, "signature CA", signer, hash, pss, "");
}

// These produce well-formed signatures over altered input, so only the
// final digest comparison can refuse them.
static int bad_rsa(int n, const unsigned char *from, unsigned char *to, RSA *rsa, int padding) {
    unsigned char em[512];
    assert((padding == RSA_NO_PADDING || padding == RSA_PKCS1_PADDING) && n > 2 && n <= (int)sizeof em);
    memcpy(em, from, n);
    em[n-2] ^= 1;
    return RSA_meth_get_priv_enc(RSA_PKCS1_OpenSSL())(n, em, to, rsa, padding);
}

static ECDSA_SIG *bad_ec(const unsigned char *digest, int n, const BIGNUM *k, const BIGNUM *r, EC_KEY *ec) {
    unsigned char altered[64];
    assert(n > 0 && n <= (int)sizeof altered);
    memcpy(altered, digest, n);
    altered[0] ^= 1;
    ECDSA_SIG *(*sign)(const unsigned char *, int, const BIGNUM *, const BIGNUM *, EC_KEY *);
    EC_KEY_METHOD_get_sign(EC_KEY_OpenSSL(), NULL, NULL, &sign);
    return sign(altered, n, k, r, ec);
}

static EVP_PKEY *spoil(EVP_PKEY *good) {
    EVP_PKEY *bad = EVP_PKEY_new();
    if (EVP_PKEY_is_a(good, "RSA")) {
        RSA_METHOD *m = RSA_meth_dup(RSA_PKCS1_OpenSSL());
        RSA *rsa = EVP_PKEY_get1_RSA(good);
        assert(m && RSA_meth_set_priv_enc(m, bad_rsa) && RSA_set_method(rsa, m) && EVP_PKEY_assign_RSA(bad, rsa));
    } else {
        EC_KEY_METHOD *m = EC_KEY_METHOD_new(EC_KEY_OpenSSL());
        EC_KEY *ec = EVP_PKEY_get1_EC_KEY(good);
        int (*sign)(int, const unsigned char *, int, unsigned char *, unsigned int *, const BIGNUM *, const BIGNUM *, EC_KEY *);
        int (*setup)(EC_KEY *, BN_CTX *, BIGNUM **, BIGNUM **);
        EC_KEY_METHOD_get_sign(m, &sign, &setup, NULL);
        EC_KEY_METHOD_set_sign(m, sign, setup, bad_ec);
        assert(EC_KEY_set_method(ec, m) && EVP_PKEY_assign_EC_KEY(bad, ec));
    }
    return bad;
}

static X509 *path_identity(SSL_CTX *ctx, EVP_PKEY *leaf, EVP_PKEY *root_key, const char *shape, X509 **root) {
    EVP_PKEY *other = EVP_EC_gen("P-384"), *middle = EVP_EC_gen("P-256");
    assert(other && middle);
    *root = issue_named("root", root_key, "root", root_key, "SHA384", 0, !strcmp(shape, "pathlen") ? shape : "");
    X509 *cert = issue_named("leaf", leaf, "middle", middle, "SHA256", 0, "");
    int expired_bridge = !strcmp(shape, "expired-bridge");
    int cross = expired_bridge || !strcmp(shape, "cross") || !strcmp(shape, "reordered");
    int missing = !strcmp(shape, "missing");
    X509 *ca = issue_named("middle", middle, missing ? "other" : "root",
                           missing || !strcmp(shape, "wrong-key") ? other : root_key, "SHA384", 0,
                           !strcmp(shape, "pathlen") ? "" : shape);
    if (cross) {
        X509 *bridge = issue_named("root", root_key, "other", other, "SHA384", 0, expired_bridge ? "expired" : "");
        int reverse = !strcmp(shape, "reordered");
        assert(SSL_CTX_add_extra_chain_cert(ctx, reverse ? bridge : ca));
        assert(SSL_CTX_add_extra_chain_cert(ctx, reverse ? ca : bridge));
    } else {
        int count = !strcmp(shape, "branch") ? 1 : !strcmp(shape, "crowded") ? 6 : (!strcmp(shape, "overflow") || !strcmp(shape, "nine")) ? 7 : 0;
        for (int i = 0; i < count; ++i) {
            X509 *dead = issue_named("middle", middle, "other", other, "SHA384", 0, "");
            assert(SSL_CTX_add_extra_chain_cert(ctx, dead));
        }
        assert(SSL_CTX_add_extra_chain_cert(ctx, ca));
        if (missing) assert(SSL_CTX_add_extra_chain_cert(ctx, issue_named("other", other, "other", other, "SHA384", 0, "")));
    }
    EVP_PKEY_free(other);
    EVP_PKEY_free(middle);
    return cert;
}

// Arguments: leaf key, TLS signature scheme, CA key, CA hash, CA padding
// and the fault or chain shape. The CA goes to signature-ca.pem before the
// port is sent.
static void identity(SSL_CTX *ctx, char **arg) {
    EVP_PKEY *leaf = key(arg[0]), *ca = key(arg[2]);
    int pss = !strcmp(arg[4], "pss");
    X509 *root = NULL, *cert = NULL;
    if (!strncmp(arg[5], "path-", 5)) cert = path_identity(ctx, leaf, ca, arg[5] + 5, &root);
    else root = issue(NULL, ca, ca, arg[3], pss);
    if (!strcmp(arg[5], "intermediate") || !strcmp(arg[5], "depth")) {
        EVP_PKEY *middle = key("rsa3072");
        assert(SSL_CTX_add_extra_chain_cert(ctx, issue(NULL, middle, ca, arg[3], pss)));
        ca = middle;
    }
    // The next handshake message outgrows the client's first 8 KiB transcript.
    if (!strcmp(arg[5], "long")) memset(note, 'n', sizeof note - 1);
    if (!cert) cert = issue("leaf", leaf, ca, arg[3], pss);
    if (!strcmp(arg[5], "chain")) {
        const ASN1_BIT_STRING *sig;
        X509_get0_signature(&sig, NULL, cert);
        ((unsigned char *)ASN1_STRING_get0_data(sig))[ASN1_STRING_length(sig) - 1] ^= 1;
    }
    FILE *f = fopen("signature-ca.pem", "w");
    assert(f && PEM_write_X509(f, root) && !fclose(f));
    assert(SSL_CTX_use_certificate(ctx, cert));
    assert(SSL_CTX_use_PrivateKey(ctx, !strcmp(arg[5], "leaf") ? spoil(leaf) : leaf));
    assert(SSL_CTX_set1_sigalgs_list(ctx, arg[1]) && SSL_CTX_set1_client_sigalgs_list(ctx, "ECDSA+SHA256"));
}

// Hands the server the client's hello and no more. `strip` first removes TLS
// 1.3 from the offer.
static void feed_hello(SSL *s, int fd, int strip) {
    static const unsigned char versions[] = {0, 43, 0, 5, 4, 3, 4, 3, 3};
    unsigned char hello[4096];
    assert(recv(fd, hello, 5, MSG_WAITALL) == 5);
    int n = hello[3] << 8 | hello[4];
    assert(n + 5 <= (int)sizeof hello && recv(fd, hello + 5, n, MSG_WAITALL) == n);
    if (strip) {
        unsigned char *at = memmem(hello, n + 5, versions, sizeof versions);
        assert(at);
        at[6] = 3;
    }
    BIO *in = BIO_new(BIO_s_mem());
    assert(in && BIO_write(in, hello, n + 5) == n + 5);
    BIO_set_mem_eof_return(in, -1);
    SSL_set0_rbio(s, in);
}

// Changes the server's choice to CBC, CCM or P-521, which the client never offers.
static void unoffered(SSL *s, int fd, int legacy, int suite) {
    feed_hello(s, fd, 0);
    BIO *out = BIO_new(BIO_s_mem());
    assert(out);
    SSL_set0_wbio(s, out);
    assert(SSL_accept(s) == -1 && SSL_get_error(s, -1) == SSL_ERROR_WANT_READ);
    unsigned char *flight;
    long n = BIO_get_mem_data(out, &flight);
    assert(n > 48);
    if (suite) {
        unsigned char *at = flight + 44 + flight[43];
        at[1] = legacy ? 0x23 : 4;
    } else {
        static const unsigned char share[] = {0, 51, 0, 36, 0, 29, 0, 32}, exchange[] = {3, 0, 29, 32};
        unsigned char *at = legacy ? memmem(flight, n, exchange, 4) : memmem(flight, n, share, 8);
        assert(at);
        at[legacy ? 2 : 5] = 25;
    }
    assert(write(fd, flight, n) == n);
}

int main(int argc, char **argv) {
    assert(argc == 3 || argc == 9);
    const char *mode = argc == 9 ? argv[8] : "none";
    int refused = strcmp(mode, "none") && strcmp(mode, "intermediate") && strcmp(mode, "long") && strcmp(mode, "renegotiate");
    if (!strcmp(mode, "path-cross") || !strcmp(mode, "path-reordered") ||
        !strcmp(mode, "path-branch") || !strcmp(mode, "path-crowded") || !strcmp(mode, "path-expired-bridge")) refused = 0;
    int mutual = !strcmp(mode, "mutual") || !strcmp(mode, "intermediate"), skip = !strncmp(mode, "no-request", 10);
    if (mutual || !strcmp(mode, "no-request") || !strcmp(mode, "path-nine")) refused = 0;
    int legacy = strncmp(argv[1], "TLS_", 4), downgrade = !strcmp(mode, "downgrade");
    SSL_CTX *ctx = SSL_CTX_new(TLS_server_method());
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, legacy ? TLS1_2_VERSION : TLS1_3_VERSION));
    if (legacy) {
        assert(SSL_CTX_set_cipher_list(ctx, argv[1]));
        assert(downgrade || SSL_CTX_set_max_proto_version(ctx, TLS1_2_VERSION));
        if (!strcmp(mode, "ordinary")) SSL_CTX_set_options(ctx, SSL_OP_NO_EXTENDED_MASTER_SECRET);
    } else assert(SSL_CTX_set_ciphersuites(ctx, argv[1]));
    assert(SSL_CTX_set1_groups_list(ctx, legacy && mutual ? "X25519:P-256" : argv[2]));
    SSL_CTX_set_client_hello_cb(ctx, client_hello, NULL);
    SSL_CTX_set_stateless_cookie_generate_cb(ctx, make_cookie);
    SSL_CTX_set_stateless_cookie_verify_cb(ctx, check_cookie);
    if (argc == 9) identity(ctx, argv + 3);
    else {
        assert(SSL_CTX_use_certificate_file(ctx,"server/alpha.der",SSL_FILETYPE_ASN1));
        assert(SSL_CTX_use_PrivateKey_file(ctx,"server/alpha.p8",SSL_FILETYPE_ASN1));
    }
    assert(SSL_CTX_load_verify_locations(ctx,"server/ca.pem",NULL));
    if (!skip) SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER | (legacy && !mutual ? 0 : SSL_VERIFY_FAIL_IF_NO_PEER_CERT), NULL);
    SSL_CTX_set_alpn_select_cb(ctx, select_http, NULL);
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {.sin_family=AF_INET,.sin_addr.s_addr=htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(listener >= 0 && !bind(listener,(void *)&addr,len) && !listen(listener,1));
    assert(!getsockname(listener,(void *)&addr,&len));
    assert(write(1,&addr.sin_port,2) == 2);
    int fd = accept(listener,NULL,NULL);
    SSL *s = SSL_new(ctx);
    assert(fd >= 0 && s && SSL_set_fd(s,fd));
    if (downgrade) feed_hello(s, fd, 1);
    if (!strcmp(mode, "suite") || !strcmp(mode, "group")) {
        unoffered(s, fd, legacy, !strcmp(mode, "suite"));
        return 0;
    }
    int group = !strcmp(argv[2], "P-256") ? NID_X9_62_prime256v1 : !strcmp(argv[2], "P-384") ? NID_secp384r1 : NID_X25519;
    int retry = group != NID_X25519 && !legacy;
    if (retry && !strcmp(argv[1], "TLS_AES_256_GCM_SHA384")) {
        assert(SSL_stateless(s) == 0);
        assert(SSL_stateless(s) == 1);
    }
    int accepted = SSL_accept(s);
    if (refused) {
        assert(accepted != 1);
        return 0;
    }
    if (accepted != 1) { fprintf(stderr, "%s %s\n", argv[1], mode); ERR_print_errors_fp(stderr); }
    assert(accepted == 1);
    assert(hellos == 1 + retry);
    assert(SSL_get_negotiated_group(s) == group);
    assert(!strcmp(SSL_get_cipher_name(s), argv[1]));
    assert(SSL_get_verify_result(s) == X509_V_OK && !SSL_get0_peer_certificate(s) == (skip || (legacy && !mutual)));
    assert(!strcmp(SSL_get_servername(s,TLSEXT_NAMETYPE_host_name),"alpha.test"));
    char buf[64];
    assert(SSL_read(s,buf,sizeof buf) == 4 && !memcmp(buf,"ping",4));
    if (!strcmp(mode, "renegotiate")) {
        assert(SSL_renegotiate(s) == 1 && SSL_do_handshake(s) == 1);
        assert(SSL_read(s,buf,sizeof buf) <= 0);
        return 0;
    }
    assert(legacy || SSL_key_update(s, SSL_KEY_UPDATE_REQUESTED) == 1);
    assert(SSL_write(s,"reply",5) == 5);
    assert(SSL_read(s,buf,sizeof buf) == 4 && !memcmp(buf,"done",4));
    for (int i = 0; i < 17000;) {
        int n = SSL_read(s,buf,sizeof buf);
        assert(n > 0 && i + n <= 17000);
        for (int j = 0; j < n; ++j) assert((unsigned char)buf[j] == i++ % 251);
    }
    int end = SSL_read(s,buf,sizeof buf);
    assert(!end && SSL_get_error(s,end) == SSL_ERROR_ZERO_RETURN);
    SSL_shutdown(s);
    SSL_free(s);
    SSL_CTX_free(ctx);
    close(fd);
    close(listener);
    return 0;
}
