#include "tls_api.h"
#include "rsa.h"
#include <arpa/inet.h>
#include <sys/wait.h>
#include <unistd.h>

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_tls_server_verify(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_key(Word, Word, Word, Buffer *, Buffer *, Word);

enum { RS256 = 2, LIVE = 4 };

static Word ok(Outcome r) {
    if (r.status || r.error) fprintf(stderr, "RSA outcome status=%u error=%lx\n", r.status, r.error);
    assert(!r.status && !r.error);
    return r.value;
}

static void refused(Outcome r, Word error) {
    if (r.error != error) fprintf(stderr, "RSA refusal error=%lx, expected %lx\n", r.error, error);
    assert(!r.status && r.error == error && !r.value && !r.written);
}

static Word seal(Word ctx, unsigned char *doc, Word n, const char *uses) {
    Buffer key = {doc, n, 0}, policy = {(char *)uses, strlen(uses), 0};
    return ok(hirsel_core_secret_seal(ctx, &key, &policy, 0));
}

static Outcome sign(Word ctx, Word key, unsigned char *msg, Word n, Buffer *out) {
    Buffer text = {msg, n, 0};
    return hirsel_core_secret_sign(ctx, key, RS256, LIVE, &text, out, 0);
}

static Outcome public_key(Word ctx, Word key, Buffer *out) {
    Word args[] = {RS256, (Word)out};
    return hirsel_core_host_io(ctx, 227, key, args, 0, 0);
}

static Buffer file(const char *name, const char *suffix, void *p, Word cap) {
    char path[64];
    snprintf(path, sizeof path, "%s%s", name, suffix);
    FILE *f = fopen(path, "rb");
    assert(f);
    Buffer b = {p, fread(p, 1, cap, f), 0};
    assert(b.len && feof(f) && !fclose(f));
    return b;
}

static void untouched(const Buffer *b, Word cap) {
    assert(b->len == 1);
    for (Word i = 0; i < cap; i++) assert(((unsigned char *)b->data)[i] == 0x5a);
}

static int vectors(Word ctx, const char *path) {
    unsigned char doc[4096], public[1024], msg[1024], sig[1024], bytes[1024];
    FILE *f = fopen(path, "rb");
    Vector v;
    int seen = 0;
    assert(f);
    for (; fread(&v, sizeof v, 1, f) == 1; seen++) {
        assert(v.key <= sizeof doc && v.public <= sizeof public && v.msg <= sizeof msg && v.sig <= sizeof sig);
        assert(fread(doc, 1, v.key, f) == v.key && fread(public, 1, v.public, f) == v.public);
        assert(fread(msg, 1, v.msg, f) == v.msg && fread(sig, 1, v.sig, f) == v.sig);
        Word key = seal(ctx, doc, v.key, "sign(rs256)");
        memset(bytes, 0x5a, sizeof bytes);
        Buffer out = {bytes, 1, sizeof bytes};
        if (v.kind == MALFORMED) {
            refused(public_key(ctx, key, &out), 2);
        } else {
            assert(ok(public_key(ctx, key, &out)) == v.public && out.len == v.public + 1);
            assert(bytes[0] == 0x5a && !memcmp(bytes + 1, public, v.public) && bytes[out.len] == 0x5a);
            memset(bytes, 0x5a, sizeof bytes);
            out.len = 1;
        }
        if (v.kind == SIGNS) {
            out.cap = v.sig;
            Outcome r = sign(ctx, key, msg, v.msg, &out);
            assert(!r.status && r.error == 4 && r.value == v.sig && r.written == v.sig - 1);
            untouched(&out, sizeof bytes);
            out.cap++;
            assert(ok(sign(ctx, key, msg, v.msg, &out)) == v.sig && out.len == v.sig + 1);
            assert(bytes[0] == 0x5a && !memcmp(bytes + 1, sig, v.sig) && bytes[out.len] == 0x5a);
        } else {
            refused(sign(ctx, key, msg, v.msg, &out), 2);
            untouched(&out, sizeof bytes);
        }
        hirsel_core_secret_drop(ctx, key);
    }
    assert(feof(f) && !fclose(f));
    return seen;
}

static void malformed(Word ctx) {
    unsigned char doc[4096], bytes[1024];
    Word n = file("rsa2048", ".p8", doc, sizeof doc).len;
    memset(bytes, 0x5a, sizeof bytes);
    Buffer out = {bytes, 1, sizeof bytes};
    for (Word i = 0; i <= n; i++) {
        // A changed byte at each position, then a missing and an extra last byte.
        doc[i] ^= i < n ? 1 << i % 8 : 0;
        Word key = seal(ctx, doc, i < n ? n : n - 1, "sign(rs256)");
        refused(public_key(ctx, key, &out), 2);
        if (i % 64 == 0 || i == n) refused(sign(ctx, key, doc, 32, &out), 2);
        hirsel_core_secret_drop(ctx, key);
        doc[i] ^= i < n ? 1 << i % 8 : 0;
    }
    doc[n] = 0;
    Word key = seal(ctx, doc, n + 1, "sign(rs256)");
    refused(sign(ctx, key, doc, 32, &out), 2);
    hirsel_core_secret_drop(ctx, key);
    untouched(&out, sizeof bytes);
}

static void denied(Word ctx) {
    static const char *const other[] = {"tls_serve", "sign(p256)", "tls_serve sign(p256)", "mtls_client_id(alpha.test)", "mac"};
    unsigned char doc[4096], bytes[1024], hash[32] = {0};
    Word n = file("rsa2048", ".p8", doc, sizeof doc).len;
    memset(bytes, 0x5a, sizeof bytes);
    Buffer out = {bytes, 1, sizeof bytes}, digest = {hash, 32, 0}, uses = {"sign(rs256)", 11, 0};
    for (size_t i = 0; i < sizeof other / sizeof *other; i++) {
        Word key = seal(ctx, doc, n, other[i]);
        refused(sign(ctx, key, hash, 32, &out), 1);
        refused(public_key(ctx, key, &out), 1);
        hirsel_core_secret_drop(ctx, key);
    }
    Word key = seal(ctx, doc, n, "sign(rs256)");
    Word both = seal(ctx, doc, n, "tls_serve sign(rs256)");
    for (Word alg = 0; alg < 4; alg++) if (alg != RS256)
        refused(hirsel_core_secret_sign(ctx, key, alg, LIVE, &digest, &out, 0), 1);
    refused(hirsel_core_secret_sign(ctx, key, RS256, 0, &digest, &out, 0), 1);
    // The raw TLS signing entry signs P-256 and Ed25519 only.
    refused(hirsel_core_secret_sign_tls_server_verify(ctx, both, RS256, LIVE, &digest, &out, 0), 2);
    refused(hirsel_core_secret_sign_key(ctx, RS256, LIVE, &uses, &out, 0), 2);
    untouched(&out, sizeof bytes);
    hirsel_core_secret_drop(ctx, key);
    refused(sign(ctx, key, hash, 32, &out), 1);
    out.len = 0;
    assert(ok(sign(ctx, both, hash, 32, &out)) == 256);
    hirsel_core_secret_drop(ctx, both);
}

static uint16_t announced(int pipe) {
    uint16_t port;
    assert(read(pipe, &port, 2) == 2);
    return ntohs(port);
}

// Skips strays: the peer announces its source port once it has connected.
static Word accept_peer(Word ctx, Word listener, uint16_t source) {
    for (;;) {
        Address a = hirsel_core_host_accept(ctx, listener, 0,0,0,0);
        assert(!a.status && !a.error);
        if (a.family == 0 && a.lo == 0x7f000001 && a.port == source) return a.value;
        hirsel_core_socket_drop(ctx, a.value);
    }
}

static void serve(Word ctx, Word socket, int i) {
    unsigned char der[4096], doc[4096];
    Buffer leaf = file(accepts[i].leaf, ".der", der, sizeof der), *certs[] = {&leaf}, chain = {certs, 1, 0};
    Buffer key = file(accepts[i].key, ".p8", doc, sizeof doc), alpn = {0};
    Word secret = seal(ctx, key.data, key.len, accepts[i].uses);
    Word hello[] = {socket, 0,0,0};
    Word req[] = {ok(hirsel_core_host_io(ctx, 224, 0, hello, 0, 0)), (Word)&chain, secret, (Word)&alpn, 0,0,0,0,0};
    Outcome r = hirsel_core_host_io(ctx, 224, 0, req, 3, 0);
    hirsel_core_secret_drop(ctx, secret);
    if (accepts[i].error) {
        if (r.error != accepts[i].error) fprintf(stderr, "accept %d: ", i);
        refused(r, accepts[i].error);
        assert(hirsel_core_net_split(ctx, socket, 0).error == 1);
        return;
    }
    Outcome halves = hirsel_core_net_split(ctx, ok(r), 0);
    Buffer reply = {"ok", 2, 0};
    assert(ok(halves) && ok(hirsel_core_host_send_pair(ctx, halves.written, &reply, &(Buffer){0}, 0,0,0,0)) == 2);
    hirsel_core_socket_drop(ctx, halves.written);
    hirsel_core_socket_drop(ctx, halves.value);
}

static void present(Word ctx, uint16_t port, int i) {
    unsigned char der[4096], doc[4096], pem[4096];
    Buffer leaf = file(presents[i].leaf, ".der", der, sizeof der), *certs[] = {&leaf}, chain = {certs, 1, 0};
    Buffer key = file(presents[i].leaf, ".p8", doc, sizeof doc), roots = file("server/ca", ".pem", pem, sizeof pem);
    Buffer name = {"alpha.test", 10, 0}, alpn = {0};
    Word secret = seal(ctx, key.data, key.len, "mtls_client_id(alpha.test)");
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, port, 0,0,0,0));
    Word req[] = {socket, (Word)&name, 1, (Word)&roots, (Word)&alpn, 0,0,0, 0x100, 0,0,0,0,0, (Word)&chain, secret};
    Outcome r = hirsel_core_host_io(ctx, 220, 2, req, 1, 0);
    hirsel_core_secret_drop(ctx, secret);
    if (!presents[i].hash) {
        refused(r, KEY_ERROR);
        return;
    }
    Outcome halves = hirsel_core_net_split(ctx, ok(r), 0);
    char data[2];
    Buffer b = {data, 0, 2};
    while (b.len < 2) assert(ok(hirsel_core_host_recv_bounded(ctx, ok(halves), &b, 2 - b.len, 0,0,0,0)));
    assert(!memcmp(data, "ok", 2));
    hirsel_core_socket_drop(ctx, halves.written);
    hirsel_core_socket_drop(ctx, halves.value);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(vectors(ctx, "rsa.vector") == 27);
    Address a = hirsel_core_host_listen(ctx, 2, 0,0,0x7f000001, 0, 4, 0);
    assert(!a.status && !a.error && a.port);
    int ports[2], status;
    assert(!pipe(ports));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(dup2(ports[1], STDOUT_FILENO) == STDOUT_FILENO);
        close(ports[0]);
        close(ports[1]);
        char port[16];
        snprintf(port, sizeof port, "%u", a.port);
        execl("./rsa_peer", "./rsa_peer", port, (char *)NULL);
        _exit(127);
    }
    close(ports[1]);
    for (int i = 0; i < ACCEPTS; i++) serve(ctx, accept_peer(ctx, a.value, announced(ports[0])), i);
    uint16_t port = announced(ports[0]);
    for (int i = 0; i < PRESENTS; i++) present(ctx, port, i);
    assert(waitpid(pid, &status, 0) == pid && status == 0);
    close(ports[0]);
    hirsel_core_socket_drop(ctx, a.value);
    assert(vectors(ctx, "rsa-openssl.vector") == 20 + 3 * 8);
    malformed(ctx);
    denied(ctx);
    return 0;
}

int main(void) {
    // Loopback connections and listeners, and TLS names below .test with explicit roots.
    Word grants[] = {1,0, 3,0}, rules[3][11] = {
        {0,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {2,0,0,(1UL<<16) | (65535UL<<32),(Word)"*.test",6,1}
    };
    unsigned char pin[] = {0x92,0x4e,0xd5,0x61,0x7f,0x2b,0x56,0x74,0x9a,0x7b,0x1f,0x21,0x74,0xd9,0x51,0x09,
                           0xb7,0xd9,0xbd,0xde,0xa1,0x71,0x12,0x05,0x55,0x71,0xe7,0x14,0xf6,0xdc,0x7b,0x4e};
    memcpy((char *)rules[2]+49, pin, sizeof pin);
    Word input[40] = {4194304, [5]=10, [7]=(Word)grants, [8]=2, [9]=(Word)rules, [10]=3};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("RS256 vectors, OpenSSL signatures, TLS 1.3 RSA identities, malformed and faulty keys passed");
}
