// External OpenSSL memory-BIO oracle. The exec boundary carries only public
// identity fixtures followed by complete TLS records.
#include "identity.h"
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

static pid_t child;

static void transfer(int fd, void *p, size_t n, int send_bytes) {
    unsigned char *b = p;
    while (n) {
        ssize_t r = send_bytes ? write(fd, b, n) : read(fd, b, n);
        if (r <= 0) {
            int status;
            assert(waitpid(child, &status, 0) == child);
            fprintf(stderr, "Hirsel endpoint status %d\n", status);
            exit(1);
        }
        n -= (size_t)r;
        b += r;
    }
}

static ht_input record(int fd, unsigned char *buf) {
    transfer(fd, buf, 5, 0);
    size_t n = 256 * buf[3] + buf[4];
    assert(n && n <= 16640);
    transfer(fd, buf + 5, n, 0);
    return (ht_input){buf, n + 5};
}

static void interop(const char *endpoint, int server, int hybrid) {
    int pair[2];
    assert(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    int fd = pair[0];
    child = fork();
    assert(child >= 0);
    if (!child) {
        close(fd);
        assert(dup2(pair[1], 0) == 0 && dup2(pair[1], 1) == 1);
        close(pair[1]);
        execl(endpoint, endpoint, (char *)NULL);
        _exit(127);
    }
    close(pair[1]);
    unsigned char mode[] = {server, hybrid};
    transfer(fd, mode, 2, 1);
    identity id;
    uint16_t len;
    if (server) {
        transfer(fd, &len, 2, 0);
        assert(len && len <= sizeof id.cert);
        transfer(fd, id.cert, len, 0);
        id.der = (ht_input){id.cert, len};
    } else {
        EVP_PKEY *key = EVP_PKEY_Q_keygen(NULL, NULL, "ED25519");
        generate(&id, key, 1);
        unsigned char pk[32];
        size_t n = sizeof pk;
        assert(EVP_PKEY_get_raw_public_key(key, pk, &n) && n == 32);
        EVP_PKEY_free(key);
        len = (uint16_t)id.der.n;
        transfer(fd, &len, 2, 1);
        transfer(fd, id.cert, len, 1);
        transfer(fd, pk, n, 1);
    }

    ht_config cfg = {server ? HT_CLIENT : HT_SERVER, hybrid ? 0x101 : 0x100,
                     0x304, 0x304, HT_NO_CLIENT_CERT, IN("localhost"), IN("\x02h2"),
                     &id.der, server ? 1 : 0};
    ht_context *ctx = ht_create(&cfg);
    assert(ctx && (server || ht_import_key(ctx, &id.der, 1, id.pkcs8)));
    ht_connection *s = ht_connect(ctx);
    assert(s);
    unsigned char wire[32768], buf[16645], plain[32];
    ht_input input = EMPTY;
    for (;;) {
        ht_result r = ht_handshake(s, input, OUT(wire));
        if (r.status >= HT_ALERT) ERR_print_errors_fp(stderr);
        assert(r.consumed == input.n && (r.status == HT_READY || r.status == HT_NEED_INPUT));
        transfer(fd, wire, r.wire_produced, 1);
        if (r.status == HT_READY) break;
        input = record(fd, buf);
    }
    ht_parameters params;
    assert(ht_negotiated(s, &params) && params.version == 0x304 && !params.resumed &&
           params.group == (hybrid ? 0x11ec : 29) && params.cipher == (hybrid ? 0x1302 : 0x1301) &&
           params.alpn.n == 2 && !memcmp(params.alpn.p, "h2", 2));
    const char *outgoing = server ? "ping" : "pong";
    const char *incoming = server ? "pong" : "ping";
    for (int turn = 0; turn < 2; ++turn) {
        if (server != turn) {
            ht_result r = ht_seal(s, (ht_input){(const unsigned char *)outgoing, 4}, OUT(wire));
            assert(r.status == HT_READY && r.consumed == 4 && r.wire_produced);
            transfer(fd, wire, r.wire_produced, 1);
        } else {
            ht_result r = ht_open(s, record(fd, buf), OUT(plain), OUT(wire));
            assert(r.status == HT_READY && r.produced == 4 && !memcmp(plain, incoming, 4));
        }
    }
    ht_result r = ht_close_notify(s, EMPTY, OUT(wire));
    assert(r.status == HT_NEED_INPUT && r.wire_produced);
    transfer(fd, wire, r.wire_produced, 1);
    r = ht_close_notify(s, record(fd, buf), OUT(wire));
    assert(r.status == HT_CLOSED);
    ht_free(s);
    ht_destroy(ctx);
    close(fd);
    int status;
    assert(waitpid(child, &status, 0) == child && status == 0);
    printf("Hirsel %s / OpenSSL %s TLS 1.3 %s, h2, records and close passed\n",
           server ? "server" : "client", server ? "client" : "server",
           hybrid ? "X25519MLKEM768" : "X25519");
}

int main(int argc, char **argv) {
    assert(argc == 2);
    for (int hybrid = 0; hybrid <= 1; ++hybrid)
        for (int server = 0; server <= 1; ++server)
            interop(argv[1], server, hybrid);
}
