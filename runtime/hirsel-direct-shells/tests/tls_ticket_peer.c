#define OPENSSL_SUPPRESS_DEPRECATED
#include "tls_tickets.h"
#include <arpa/inet.h>
#include <assert.h>
#include <stdio.h>
#include <openssl/core_names.h>
#include <openssl/ec.h>
#include <openssl/err.h>
#include <openssl/ssl.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

// OpenSSL sends a share for its first group only. The server supports no
// P-521 exchange, so those offers need a HelloRetryRequest.
static const struct { const char *offer; int chosen; } groups[] = {
    {"X25519", NID_X25519}, {"P-256", NID_X9_62_prime256v1}, {"P-384", NID_secp384r1},
    {"P-521:X25519:P-256", NID_X25519}, {"P-521:P-384:P-256", NID_X9_62_prime256v1}, {"P-521:P-384", NID_secp384r1}
}, *group;
_Static_assert(sizeof groups / sizeof *groups == TICKET_GROUPS, "both peers run every group");
static int scenario, received;
static const char *preferred;
static SSL_SESSION *first, *rotated;

static int ticket(SSL *ssl, SSL_SESSION *s) {
    (void)ssl;
    assert(SSL_SESSION_has_ticket(s) && SSL_SESSION_get_max_early_data(s) == 0);
    assert(SSL_SESSION_get_ticket_lifetime_hint(s) == 86400);
    if (!received && (scenario == FIRST || scenario == ROTATE)) {
        SSL_SESSION **slot = scenario == FIRST ? &first : &rotated;
        *slot = SSL_SESSION_dup(s);
        assert(*slot);
    }
    received++;
    return 0;
}

static void connect_case(SSL_CTX *ctx, int port) {
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK), .sin_port=htons(port)};
    if (scenario == EMPTY) {
        // Queue an unrelated HTTP probe ahead of the first TLS connection.
        int probe = socket(AF_INET, SOCK_STREAM, 0);
        assert(probe >= 0 && !connect(probe, (void *)&addr, sizeof addr));
        assert(write(probe, "GET /", 5) == 5);
        close(probe);
    }
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0 && !connect(fd, (void *)&addr, sizeof addr));
    socklen_t len = sizeof addr;
    assert(!getsockname(fd, (void *)&addr, &len));
    uint16_t source = ntohs(addr.sin_port);
    assert(write(STDOUT_FILENO, &source, sizeof source) == sizeof source);
    SSL *s = SSL_new(ctx);
    const char *name = scenario == OTHER_SNI ? "beta.test" : "alpha.test";
    assert(s && SSL_set_fd(s, fd) && SSL_set_tlsext_host_name(s, name));
    assert(SSL_set1_host(s, "alpha.test") && !SSL_set_alpn_protos(s, (const unsigned char *)"\002h2", 3));
    if (scenario >= ROTATE && scenario <= BAD_BINDER) {
        SSL_SESSION *offer = SSL_SESSION_dup(scenario == NEW_KEY ? rotated : first);
        assert(offer && SSL_SESSION_is_resumable(offer));
        if (scenario == BAD_BINDER) {
            unsigned char incorrect[48] = {0};
            assert(SSL_SESSION_set1_master_key(offer, incorrect, SSL_SESSION_get_master_key(offer, NULL, 0)));
        }
        assert(SSL_set_session(s, offer));
        SSL_SESSION_free(offer);
    }
    received = 0;
    int rc = SSL_connect(s);
    if (scenario >= BAD_BINDER) {
        assert(rc < 1);
        ERR_clear_error();
    } else {
        if (rc != 1) ERR_print_errors_fp(stderr);
        assert(rc == 1 && SSL_get_verify_result(s) == X509_V_OK);
        assert(SSL_get_negotiated_group(s) == group->chosen && !strcmp(SSL_get_cipher_name(s), preferred));
        assert(SSL_session_reused(s) == (scenario == ROTATE || scenario == NEW_KEY || scenario == READ_ONLY));
        const unsigned char *proto;
        unsigned int len;
        SSL_get0_alpn_selected(s, &proto, &len);
        assert(len == 2 && !memcmp(proto, "h2", 2));
        char buf[8];
        assert(SSL_read(s, buf, sizeof buf) == 8 && !memcmp(buf, "accepted", 8));
        assert(received == ((scenario >= LONG_CHAIN && scenario <= NEW_KEY) || scenario == OTHER_SNI ||
                            scenario == OTHER_LEAF ? 2 : 0));
        assert(SSL_write(s, "ok", 2) == 2);
    }
    SSL_free(s);
    close(fd);
}

static EC_KEY *ec_key(const char *path) {
    BIO *in = BIO_new_file(path, "rb");
    EVP_PKEY *key = d2i_PrivateKey_bio(in, NULL);
    assert(key);
    EC_KEY *ec = EVP_PKEY_get1_EC_KEY(key);
    assert(ec);
    EVP_PKEY_free(key);
    BIO_free(in);
    return ec;
}

// A forged identity holds the leaf's public key and signs with another.
static void present(SSL_CTX *ctx, int port, const char *mode, int legacy) {
    int forged = !strcmp(mode, "forged"), untrusted = !strcmp(mode, "untrusted"), deep = !strcmp(mode, "deep");
    int required = !strcmp(mode, "required"), no_ems = !strcmp(mode, "no-ems"), minimum = !strcmp(mode, "default-min");
    if (no_ems) SSL_CTX_set_options(ctx, SSL_OP_NO_EXTENDED_MASTER_SECRET);
    int version = legacy ? TLS1_2_VERSION : TLS1_3_VERSION;
    assert(SSL_CTX_set_min_proto_version(ctx, version) && SSL_CTX_set_max_proto_version(ctx, version));
    assert(SSL_CTX_set_cipher_list(ctx, "ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES256-GCM-SHA384") && SSL_CTX_set1_groups_list(ctx, "X25519:P-256"));
    EC_KEY *ec = ec_key("server/beta.p8"), *other = ec_key("server/alpha.p8");
    if (forged) assert(EC_KEY_set_private_key(ec, EC_KEY_get0_private_key(other)));
    EVP_PKEY *key = EVP_PKEY_new();
    assert(key && EVP_PKEY_set1_EC_KEY(key, ec));
    if (untrusted) {
        assert(SSL_CTX_use_certificate_file(ctx, "server/alpha.der", SSL_FILETYPE_ASN1));
        assert(SSL_CTX_use_PrivateKey_file(ctx, "server/alpha.p8", SSL_FILETYPE_ASN1));
    } else if (strcmp(mode, "empty") && !required) {
        assert(SSL_CTX_use_certificate_file(ctx, "server/client-singleton.der", SSL_FILETYPE_ASN1));
        assert(SSL_CTX_use_PrivateKey(ctx, key));
    }
    if (deep) {
        BIO *in = BIO_new_file("server/client-ca.pem", "r");
        assert(in && SSL_CTX_add_extra_chain_cert(ctx, PEM_read_bio_X509(in, NULL, NULL, NULL)));
        BIO_free(in);
    }
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK), .sin_port=htons(port)};
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0 && !connect(fd, (void *)&addr, sizeof addr));
    SSL *s = SSL_new(ctx);
    assert(s && SSL_set_fd(s, fd) && SSL_set_tlsext_host_name(s, "alpha.test"));
    assert(SSL_set1_host(s, "alpha.test") && !SSL_set_alpn_protos(s, (const unsigned char *)"\010http/1.1", 9));
    int connected = SSL_connect(s);
    char buf[8];
    if (forged || untrusted || deep || required || no_ems || minimum) {
        if (legacy) assert(connected != 1);
        else assert(connected == 1 && SSL_read(s, buf, sizeof buf) <= 0);
        int alert = forged ? SSL_AD_DECRYPT_ERROR : untrusted ? SSL_AD_UNKNOWN_CA : deep ? SSL_AD_BAD_CERTIFICATE :
                    minimum ? SSL_AD_PROTOCOL_VERSION : SSL_AD_HANDSHAKE_FAILURE;
        assert(ERR_GET_REASON(ERR_peek_error()) == SSL_AD_REASON_OFFSET + alert);
    } else {
        if (connected != 1) ERR_print_errors_fp(stderr);
        assert(connected == 1 && SSL_version(s) == version && !SSL_session_reused(s));
        assert(!legacy || SSL_get_extms_support(s));
        assert(SSL_write(s, "ping", 4) == 4);
        assert(SSL_read(s, buf, sizeof buf) == 5 && !memcmp(buf, "reply", 5));
    }
    SSL_free(s);
    close(fd);
    EVP_PKEY_free(key);
    EC_KEY_free(ec);
    EC_KEY_free(other);
}

static const struct ClientCase *now;
static int offers;

static int ticket_key(SSL *s, unsigned char name[16], unsigned char *iv, EVP_CIPHER_CTX *c, EVP_MAC_CTX *mac, int seal) {
    (void)s;
    if (seal) {
        memset(name, now->issue, 16);
        memset(iv, 7, 16);
    }
    if (name[0] != now->issue && name[0] != now->older) return 0;
    unsigned char key[32];
    memset(key, name[0], sizeof key);
    OSSL_PARAM params[] = {
        OSSL_PARAM_construct_octet_string(OSSL_MAC_PARAM_KEY, key, sizeof key),
        OSSL_PARAM_construct_utf8_string(OSSL_MAC_PARAM_DIGEST, "SHA256", 0), OSSL_PARAM_END};
    assert(EVP_MAC_CTX_set_params(mac, params) && EVP_CipherInit_ex(c, EVP_aes_256_cbc(), NULL, key, iv, seal));
    // 2 also issues a fresh ticket after a resumption.
    return seal ? 1 : 2;
}

static int hello(SSL *s, int *alert, void *arg) {
    (void)alert; (void)arg;
    const unsigned char *p;
    size_t n;
    offers += SSL_client_hello_get0_ext(s, TLSEXT_TYPE_psk, &p, &n);
    return SSL_CLIENT_HELLO_SUCCESS;
}

static int any_client(int ok, X509_STORE_CTX *store) { (void)ok; (void)store; return 1; }

static int protocol(SSL *s, const unsigned char **out, unsigned char *n, const unsigned char *in, unsigned len, void *arg) {
    (void)s; (void)arg;
    return SSL_select_next_proto((unsigned char **)out, n, (const unsigned char *)"\002h2", 3, in, len)
        == OPENSSL_NPN_NEGOTIATED ? SSL_TLSEXT_ERR_OK : SSL_TLSEXT_ERR_ALERT_FATAL;
}

// Local port probes can reach the listener between cases. They close without a
// word or speak HTTP, so take the first connection that starts a TLS handshake.
static int accept_client(int listener) {
    for (;;) {
        unsigned char kind;
        int fd = accept(listener, NULL, NULL);
        assert(fd >= 0);
        if (recv(fd, &kind, 1, MSG_PEEK) == 1 && kind == 22) return fd;
        close(fd);
    }
}

static void front(int listener, const char *suite, int cached) {
    SSL_CTX *ctx = SSL_CTX_new(TLS_server_method());
    int version = now->tls12 ? TLS1_2_VERSION : TLS1_3_VERSION;
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, version) && SSL_CTX_set_max_proto_version(ctx, version));
    int beta = now->variant == OTHER_NAME;
    assert(SSL_CTX_use_certificate_file(ctx, beta ? "server/beta.der" : "server/alpha.der", SSL_FILETYPE_ASN1) == 1);
    assert(SSL_CTX_use_PrivateKey_file(ctx, beta ? "server/beta.p8" : "server/alpha.p8", SSL_FILETYPE_ASN1) == 1);
    assert(SSL_CTX_set_ciphersuites(ctx, suite) && SSL_CTX_set1_groups_list(ctx, now->retry ? "P-256" : "X25519"));
    assert(SSL_CTX_set_session_id_context(ctx, (const unsigned char *)"fronts", 6));
    assert(SSL_CTX_set_tlsext_ticket_key_evp_cb(ctx, ticket_key));
    SSL_CTX_set_client_hello_cb(ctx, hello, NULL);
    SSL_CTX_set_alpn_select_cb(ctx, protocol, NULL);
    if (now->variant == PRESENTING) SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, any_client);
    int fd = accept_client(listener);
    SSL *s = SSL_new(ctx);
    assert(s && SSL_set_fd(s, fd));
    offers = 0;
    if (SSL_accept(s) != 1) { ERR_print_errors_fp(stderr); assert(0); }
    if (offers != cached * now->offers || SSL_session_reused(s) != (cached && now->reused))
        fprintf(stderr, "%s case %td: offers=%d reused=%d\n", suite, now - client_cases, offers, SSL_session_reused(s));
    assert(offers == cached * now->offers && SSL_session_reused(s) == (cached && now->reused));
    const char *want = beta ? "ping" : BOUND_FINAL;
    char data[256];
    size_t n = 0;
    while (n < strlen(want)) {
        int rc = SSL_read(s, data + n, sizeof data - n);
        assert(rc > 0);
        n += rc;
    }
    assert(n == strlen(want) && !memcmp(data, want, n) && SSL_write(s, "reply", 5) == 5);
    assert(SSL_read(s, data, 1) <= 0);
    SSL_free(s);
    close(fd);
    SSL_CTX_free(ctx);
}

static void fronts(int cached) {
    int listeners[2];
    uint16_t ports[2];
    for (int i = 0; i < 2; i++) {
        struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK)};
        socklen_t len = sizeof addr;
        listeners[i] = socket(AF_INET, SOCK_STREAM, 0);
        assert(listeners[i] >= 0 && !bind(listeners[i], (void *)&addr, len) && !listen(listeners[i], 4));
        assert(!getsockname(listeners[i], (void *)&addr, &len));
        ports[i] = ntohs(addr.sin_port);
    }
    assert(write(STDOUT_FILENO, ports, sizeof ports) == sizeof ports);
    for (int suite = 0; suite < (cached ? PUBLIC_SUITES : 1); suite++) {
        for (int i = 0; i < (cached ? CLIENT_CASES : NO_CACHE_CASES); i++) {
            now = &client_cases[i];
            front(listeners[now->front], public_suites[now->other_hash ? !suite : suite], cached);
        }
    }
}

int main(int argc, char **argv) {
    assert(argc == 2 || argc == 3 || argc == 4);
    if (!strcmp(argv[1], "fronts")) {
        alarm(120);
        fronts(argc == 2);
        return 0;
    }
    SSL_CTX *ctx = SSL_CTX_new(TLS_client_method());
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION));
    assert(SSL_CTX_load_verify_locations(ctx, "server/ca.pem", NULL));
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);
    if (argc == 4) {
        present(ctx, atoi(argv[1]), argv[2], !strcmp(argv[3], "12"));
        SSL_CTX_free(ctx);
        return 0;
    }
    SSL_CTX_set_session_cache_mode(ctx, SSL_SESS_CACHE_CLIENT | SSL_SESS_CACHE_NO_INTERNAL_STORE);
    SSL_CTX_sess_set_new_cb(ctx, ticket);
    for (int i = 0; i < TICKET_GROUPS * PUBLIC_SUITES; i++) {
        group = &groups[i / PUBLIC_SUITES];
        assert(SSL_CTX_set1_groups_list(ctx, group->offer));
        preferred = public_suites[i % PUBLIC_SUITES];
        char order[128];
        snprintf(order, sizeof order, "%s:%s:%s", preferred, public_suites[(i + 1) % PUBLIC_SUITES],
                 public_suites[(i + 2) % PUBLIC_SUITES]);
        assert(SSL_CTX_set_ciphersuites(ctx, order));
        for (scenario = EMPTY; scenario < TICKET_CASES; scenario++) connect_case(ctx, atoi(argv[1]));
        SSL_SESSION_free(first);
        SSL_SESSION_free(rotated);
    }
    SSL_CTX_free(ctx);
    return 0;
}
