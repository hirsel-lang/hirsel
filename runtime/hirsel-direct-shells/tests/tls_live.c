#include "tls_api.h"
#include <arpa/inet.h>
#include <unistd.h>
#include <sys/wait.h>

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern Outcome hirsel_core_host_send_secret(Word, Word, Buffer *, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);

#define TLS(code) (9 | ((Word)(code) << 32))
static Word ok(Outcome r) {
    if (r.status || r.error) fprintf(stderr, "TLS outcome status=%u error=%lx\n", r.status, r.error);
    assert(!r.status && !r.error);
    return r.value;
}

static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

static Buffer file(char *path, void *p) {
    FILE *f = fopen(path, "rb");
    assert(f);
    Buffer b = {p, fread(p, 1, 4096, f), 0};
    assert(b.len && feof(f) && !fclose(f));
    return b;
}

static Word seal(Word ctx, Buffer b, char *uses) {
    Buffer policy = text(uses);
    return ok(hirsel_core_secret_seal(ctx, &b, &policy, 0));
}

static void send_text(Word ctx, Word w, char *msg) {
    Buffer b = text(msg);
    assert(ok(hirsel_core_host_send_pair(ctx, w, &b, &(Buffer){0}, 0,0,0,0)) == b.len);
}

static void receive(Word ctx, Word r, char *msg) {
    char data[160];
    Buffer b = {data, 0, sizeof data};
    while (b.len < strlen(msg)) assert(ok(hirsel_core_host_recv_bounded(ctx, r, &b, 3, 0,0,0,0)));
    assert(b.len == strlen(msg) && !memcmp(data, msg, b.len));
}

static void send_secret(Word ctx, Word w) {
    Buffer wire = text("::||");
    Word ids[] = {seal(ctx, text("a b"), "tls_send(alpha.test)"),
                  seal(ctx, text("\\\n"), "tls_send(beta.test)")};
    Word groups[] = {0,2,2,4, 1,3,2,4, 2,0,0,0, 3,1,0,0, 4,4,0,2, 4,5,1,0};
    Buffer secrets = {ids,2,0}, marks = {groups,24,0};
    Outcome r = hirsel_core_host_send_secret(ctx,w,&wire,&secrets,&marks,0,0,0,0);
    assert(r.error == 1 && !r.written);
    hirsel_core_secret_drop(ctx, ids[1]);
    ids[1] = seal(ctx, text("\\\n"), "tls_send(*.test)");
    r = hirsel_core_host_send_secret(ctx,w,&wire,&secrets,&marks,0,0,0,0);
    assert(!ok(r) && !r.written);
    hirsel_core_secret_drop(ctx, ids[0]);
    hirsel_core_secret_drop(ctx, ids[1]);
}

static Word rejoin(Word ctx, Word s) {
    Outcome halves = hirsel_core_net_split(ctx, s, 0);
    return ok(hirsel_core_net_join(ctx, ok(halves), halves.written, 0));
}

static Word receipt(Word profile, Word auth) {
    Word group = profile == 0x101 ? 0x11ec : profile == 0x102 ? 0x202 : 29;
    return profile ? 0x304 | group << 16 | (Word)0x1302 << 32 | auth << 48 : 0;
}

enum { PLAIN, PUBLIC, HYBRID, KEM, ED25519, NAME, BAD_SIGNATURE, DECLINE, UNREQUESTED, PRESENT, WRONG_SCOPE };
static Word profile(int test) {
    return test == PLAIN ? 0 : test == HYBRID ? 0x101 : test == KEM ? 0x102 : 0x100;
}

static Buffer chain, roots, private_key;
static int scenario;

// RFC 5929 binding to SHA-256(server/alpha.der), password "pencil".
#define BOUND_FINAL "c=cD10bHMtc2VydmVyLWVuZC1wb2ludCwsizERz8gcYzxR5CAADP5l+VZaXoSZazlL/BQOyhmbxlI=" \
                    ",r=AB,p=7m3oXsHyiqKXoHGMqX8nw4IyB6LjJutvXw2ogPvwIZk="

static void bound_scram(Word ctx, Word w) {
    Buffer a = text("p=tls-server-end-point,,n=,r=A"), b = text("r=AB,s=c2FsdA==,i=4096");
    Word lengths[] = {w, (Word)&a, (Word)&b};
    assert(ok(hirsel_core_host_io(ctx, 238, 0, lengths, 1, 0)) == strlen(BOUND_FINAL));
    Word secret = seal(ctx, text("pencil"), "tls_send(alpha.test)");
    Buffer empty = {0}, final = text("v=ez190Wxnpg83knwAZV4+wk2CS3ZFsktnrK1pGZaSL7o=");
    Word args[] = {w, secret, (Word)&a, (Word)&b, (Word)&empty, (Word)&empty, 0,0,0};
    Word handle = ok(hirsel_core_host_io(ctx, 238, 0, args, 0, 0));
    hirsel_core_secret_drop(ctx, secret);
    Word verify[] = {(Word)&final};
    assert(ok(hirsel_core_host_io(ctx, 238, handle, verify, 2, 0)) == 1);
}

static uint8_t serve(Word ctx, Word *result, Word *arg) {
    Address a = hirsel_core_host_accept(ctx, *arg, 0,0,0,0);
    assert(!a.status && !a.error);
    Word hello[] = {rejoin(ctx, a.value), 0,0,0};
    Word h = ok(hirsel_core_host_io(ctx, 224, 0, hello, 0, 0));
    assert(h && hirsel_core_net_split(ctx, a.value, 0).error == 1);
    Buffer b;
    Word view[] = {h, (Word)&b};
    assert(ok(hirsel_core_host_io(ctx, 224, 0, view, 1, 0)) == (Word)&b);
    assert(b.len == 10 && !memcmp(b.data, scenario == NAME ? "wrong.test" : "alpha.test", 10));
    assert(ok(hirsel_core_host_io(ctx, 224, 0, view, 2, 0)) == (Word)&b);
    Buffer **offers = b.data;
    assert(b.len == 2 && offers[0]->len == 2 && !memcmp(offers[0]->data, "h2", 2));
    assert(offers[1]->len == 8 && !memcmp(offers[1]->data, "http/1.1", 8));
    *result = 1;
    if (scenario == DECLINE) {
        hirsel_core_hostfile_drop(ctx, h);
        assert(hirsel_core_host_io(ctx, 224, 0, view, 1, 0).error == 1);
        return 0;
    }
    Buffer http = text("http/1.1"), *items[] = {&http}, list = {items, 1, 0};
    Word key = seal(ctx, private_key, "tls_serve");
    Word req[] = {h, (Word)&chain, key, (Word)&list, 0,0,0,profile(scenario),0};
    Outcome r = hirsel_core_host_io(ctx, 224, 0, req, 3, 0);
    hirsel_core_secret_drop(ctx, key);
    assert(hirsel_core_host_io(ctx, 224, 0, view, 1, 0).error == 1);
    if (scenario == NAME || scenario == BAD_SIGNATURE || scenario == UNREQUESTED) {
        assert(r.error && !r.value);
        return 0;
    }
    assert(ok(r) == a.value && r.written == 1 && req[8] == receipt(profile(scenario), 3));
    Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
    receive(ctx, ok(halves), "ping");
    receive(ctx, halves.value, "20:14:a b|a+b|YSBiXAo=\\\\\\n");
    if (scenario == PLAIN) receive(ctx, halves.value, BOUND_FINAL);
    send_text(ctx, halves.written, "reply");
    hirsel_core_socket_drop(ctx, halves.written);
    hirsel_core_socket_drop(ctx, halves.value);
    return 0;
}

static void client(Word ctx, uint16_t port) {
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, port, 0,0,0,0));
    Buffer name = text(scenario == NAME ? "wrong.test" : "Alpha.Test.");
    Buffer h2 = text("h2"), http = text("http/1.1"), *items[] = {&h2,&http}, list = {items, 2, 0};
    Word key = seal(ctx, private_key, scenario == WRONG_SCOPE ? "mtls_client_id(beta.test)" : "mtls_client_id(alpha.test)");
    Word req[] = {rejoin(ctx, socket), (Word)&name, 1, (Word)&roots, (Word)&list, 0,0,0,
                  profile(scenario), 0,0,0,0,0, (Word)&chain, key};
    Outcome r = hirsel_core_host_io(ctx, 220, 2, req, scenario >= UNREQUESTED, 0);
    hirsel_core_secret_drop(ctx, key);
    if (scenario == NAME || scenario == BAD_SIGNATURE || scenario == DECLINE || scenario == UNREQUESTED || scenario == WRONG_SCOPE) {
        Word expected = scenario == NAME ? TLS(256) : scenario == BAD_SIGNATURE ? TLS(1024) : scenario == DECLINE ? TLS(4 | 112<<8) :
                        scenario == WRONG_SCOPE ? 1 : TLS(10);
        assert(r.error == expected && !r.value && !req[9] && !req[10]);
        assert(hirsel_core_net_split(ctx, socket, 0).error == 1);
        return;
    }
    assert(ok(r) == socket && r.written == 2 && req[10] ==
           (scenario == ED25519 ? UINT64_C(0xb7ad36d7547bea23) : UINT64_C(0x8b3111cfc81c633c)));
    if (scenario != PRESENT) assert(req[9] == receipt(profile(scenario), 2));
    Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
    send_text(ctx, halves.written, "ping");
    if (scenario != PRESENT) send_secret(ctx, halves.written);
    if (scenario == PLAIN) bound_scram(ctx, halves.written);
    receive(ctx, ok(halves), "reply");
    if (scenario == PRESENT) send_text(ctx, halves.written, "done");
    hirsel_core_socket_drop(ctx, halves.written);
    hirsel_core_socket_drop(ctx, halves.value);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    char pem[4096], leaf[4096], doc[4096];
    roots = file("server/ca.pem", pem);
    Buffer cert = file("server/alpha.der", leaf), *items[] = {&cert};
    chain = (Buffer){items, 1, 0};
    private_key = file("server/alpha.p8", doc);
    Address a = hirsel_core_host_listen(ctx, 2, 0,0,0x7f000001, 0, 4, 0);
    assert(!a.status && !a.error && a.port);
    Value v = {8,8,8,0};
    for (scenario = PLAIN; scenario <= UNREQUESTED; ++scenario) {
        if (scenario == ED25519) {
            cert = file("server/alpha-ed25519.der", leaf);
            private_key = file("server/alpha-ed25519.p8", doc);
        } else if (scenario == NAME) {
            cert = file("server/alpha.der", leaf);
            private_key = file("server/alpha.p8", doc);
        }
        if (scenario == BAD_SIGNATURE) leaf[cert.len-1] ^= 1;
        Spawn s = hirsel_core_spawn(ctx, 10, 262144, &a.value, serve, (Layout){v,v}, 0);
        assert(!s.status && s.task);
        client(ctx, a.port);
        Word done = 0;
        Join j = hirsel_core_join(ctx, s.task, &done, 0);
        assert(!j.status && !j.kind && !j.causes && done);
        if (scenario == BAD_SIGNATURE) leaf[cert.len-1] ^= 1;
    }
    int pair[2], status;
    assert(!pipe(pair));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        close(pair[0]);
        assert(dup2(pair[1], 1) == 1);
        close(pair[1]);
        execl("./tls_request", "./tls_request", (char *)NULL);
        _exit(127);
    }
    close(pair[1]);
    uint16_t port;
    assert(read(pair[0], &port, 2) == 2);
    close(pair[0]);
    scenario = PRESENT;
    client(ctx, ntohs(port));
    assert(waitpid(pid, &status, 0) == pid && status == 0);
    scenario = WRONG_SCOPE;
    client(ctx, a.port);
    hirsel_core_socket_drop(ctx, a.value);
    return 0;
}

int main(void) {
    Word grants[] = {9,0,1,0}, rules[3][11] = {
        {0,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {2,0,0,(1UL<<16) | (65535UL<<32),(Word)"*.test",6,1}
    };
    unsigned char pin[] = {0x92,0x4e,0xd5,0x61,0x7f,0x2b,0x56,0x74,0x9a,0x7b,0x1f,0x21,0x74,0xd9,0x51,0x09,
                           0xb7,0xd9,0xbd,0xde,0xa1,0x71,0x12,0x05,0x55,0x71,0xe7,0x14,0xf6,0xdc,0x7b,0x4e};
    memcpy((char *)rules[2]+49, pin, sizeof pin);
    Word input[40] = {4194304, [5]=514, [7]=(Word)grants, [8]=2, [9]=(Word)rules, [10]=3};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct TLS client, Hello views, server, profiles, plaintext, refusals and drop passed");
}
