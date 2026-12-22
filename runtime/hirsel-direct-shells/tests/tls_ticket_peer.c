#include "tls_tickets.h"
#include <arpa/inet.h>
#include <assert.h>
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
        assert(SSL_get_negotiated_group(s) == group->chosen);
        assert(SSL_session_reused(s) == (scenario == ROTATE || scenario == NEW_KEY || scenario == READ_ONLY));
        const unsigned char *proto;
        unsigned int len;
        SSL_get0_alpn_selected(s, &proto, &len);
        assert(len == 2 && !memcmp(proto, "h2", 2));
        char buf[8];
        assert(SSL_read(s, buf, sizeof buf) == 8 && !memcmp(buf, "accepted", 8));
        assert(received == ((scenario >= FIRST && scenario <= NEW_KEY) || scenario == OTHER_SNI ||
                            scenario == OTHER_LEAF ? 2 : 0));
        assert(SSL_write(s, "ok", 2) == 2);
    }
    SSL_free(s);
    close(fd);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    SSL_CTX *ctx = SSL_CTX_new(TLS_client_method());
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION));
    assert(SSL_CTX_load_verify_locations(ctx, "server/ca.pem", NULL));
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);
    SSL_CTX_set_session_cache_mode(ctx, SSL_SESS_CACHE_CLIENT | SSL_SESS_CACHE_NO_INTERNAL_STORE);
    SSL_CTX_sess_set_new_cb(ctx, ticket);
    for (int i = 0; i < TICKET_GROUPS * PUBLIC_SUITES; i++) {
        group = &groups[i / PUBLIC_SUITES];
        assert(SSL_CTX_set1_groups_list(ctx, group->offer));
        assert(SSL_CTX_set_ciphersuites(ctx, public_suites[i % PUBLIC_SUITES]));
        for (scenario = EMPTY; scenario < TICKET_CASES; scenario++) connect_case(ctx, atoi(argv[1]));
        SSL_SESSION_free(first);
        SSL_SESSION_free(rotated);
    }
    SSL_CTX_free(ctx);
    return 0;
}
