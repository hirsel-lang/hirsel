#define _GNU_SOURCE
#include "tls_api.h"
#include "tls_tickets.h"
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_secret_ticket_key(Word, Word, Word);
extern Word hirsel_core_secret_share(Word, Word);
extern Word __real_hirsel_core_host_clock_gettime(Word, Word *);

#define TLS(code) (9 | ((Word)(code) << 32))
#define SETTINGS "tls-tickets.settings"
static const Word issued = 1800000000000, hour = 3600000;
static Word time_ms;

Word __wrap_hirsel_core_host_clock_gettime(Word which, Word *ts) {
    if (which) return __real_hirsel_core_host_clock_gettime(which, ts);
    ts[0] = time_ms / 1000;
    ts[1] = time_ms % 1000 * 1000000;
    return 0;
}

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Buffer file(const char *path, void *p) {
    FILE *f = fopen(path, "rb");
    assert(f);
    Buffer b = {p, fread(p, 1, 4096, f), 0};
    assert(b.len && feof(f) && !fclose(f));
    return b;
}

// Local port probes can reach the listener between cases. Select the connection
// announced by the child before handing any bytes to the TLS implementation.
static Address accept_peer(Word ctx, Word listener, int ports) {
    uint16_t source;
    assert(read(ports, &source, sizeof source) == sizeof source);
    for (;;) {
        Address a = hirsel_core_host_accept(ctx, listener, 0,0,0,0);
        assert(!a.status && !a.error);
        if (a.family == 0 && a.lo == 0x7f000001 && a.port == source) return a;
        hirsel_core_socket_drop(ctx, a.value);
    }
}

// The certificate under a signature that alone fills two records and more.
static Buffer oversized(Buffer cert) {
    enum { SIGNATURE = 40000 };
    static unsigned char wide[SIGNATURE + 4096];
    const unsigned char *der = cert.data;
    size_t n = 8 + (der[6] << 8 | der[7]);
    n += 2 + der[n + 1];
    memcpy(wide, der, n);
    unsigned char head[] = {3, 0x82, SIGNATURE >> 8, SIGNATURE & 255};
    memcpy(wide + n, head, sizeof head);
    n += sizeof head + SIGNATURE;
    wide[2] = (n - 4) >> 8;
    wide[3] = (n - 4) & 255;
    return (Buffer){wide, n, 0};
}

static void serve(Word ctx, Address a, Word old, Word fresh, int scenario) {
    Word input[] = {a.value, 0,0,0};
    Word hello = ok(hirsel_core_host_io(ctx, 224, 0, input, 0, 0));
    char der[4096], doc[4096];
    int alternate = scenario == OTHER_LEAF;
    Buffer leaf = file(alternate ? "server/alpha-ed25519.der" : "server/alpha.der", der);
    Buffer key = file(alternate ? "server/alpha-ed25519.p8" : "server/alpha.p8", doc);
    Buffer extra = oversized(leaf), *certs[] = {&leaf, &extra};
    Buffer chain = {certs, scenario == LONG_CHAIN ? 2 : 1, 0}, policy = {"tls_serve",9,0};
    Word signing = ok(hirsel_core_secret_seal(ctx, &key, &policy, 0));
    Buffer http = {"h2",2,0}, *protocols[] = {&http}, alpn = {protocols,1,0};
    time_ms = issued;
    Word rows[][2] = {{old, issued}, {old, issued}};
    Buffer keys = {rows,1,2};
    if (scenario == EMPTY) keys = (Buffer){0};
    if (scenario == FUTURE) time_ms--;
    if (scenario == ROTATE || scenario == NEW_KEY) {
        time_ms += hour;
        rows[0][0] = fresh;
        rows[0][1] = time_ms;
        if (scenario == ROTATE) keys.len = 2;
    }
    if (scenario == READ_ONLY) time_ms += 12 * hour;
    if (scenario == EXPIRED) time_ms += 24 * hour;
    if (scenario == CHANGED_TIME) { time_ms += 12 * hour; rows[0][1]--; }
    if (scenario == WRONG_USE) { keys.len = 2; rows[1][0] = signing; }
    if (scenario == INVALID_HANDLE) rows[0][0] = UINT64_MAX;
    if (scenario == NULL_ROWS) keys.data = NULL;
    Word args[] = {hello, (Word)&chain, signing, (Word)&alpn, 0,0,0, 0x100, 0, scenario == NULL_KEYS ? 0 : (Word)&keys};
    Outcome r = hirsel_core_host_io(ctx, 224, scenario == BAD_HANDLE, args, 4, 0);
    assert(hirsel_core_host_io(ctx, 224, 0, args, 4, 0).error == 1);
    hirsel_core_secret_drop(ctx, signing);
    if (scenario >= BAD_BINDER) {
        assert(!r.status && r.error == (scenario == BAD_BINDER ? (9UL | (4UL << 32)) : 1UL));
        assert(!r.value && !r.written && hirsel_core_net_split(ctx, a.value, 0).error == 1);
    } else {
        Word resumed = scenario == ROTATE || scenario == NEW_KEY || scenario == READ_ONLY;
        assert(ok(r) == a.value && r.written == 1 && args[8] >> 48 == (3 | resumed << 8));
        Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
        Word read_half = ok(halves);
        Buffer reply = {"accepted",8,0};
        assert(ok(hirsel_core_host_send_pair(ctx, halves.written, &reply, &(Buffer){0}, 0,0,0,0)) == 8);
        char data[2];
        Buffer b = {data,0,2};
        while (b.len < 2) assert(ok(hirsel_core_host_recv_bounded(ctx, read_half, &b, 2-b.len, 0,0,0,0)));
        assert(!memcmp(data, "ok", 2));
        hirsel_core_socket_drop(ctx, halves.written);
        hirsel_core_socket_drop(ctx, read_half);
    }
    assert(hirsel_core_secret_share(ctx, old) == old && hirsel_core_secret_share(ctx, fresh) == fresh);
    hirsel_core_secret_drop(ctx, old);
    hirsel_core_secret_drop(ctx, fresh);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Address a = hirsel_core_host_listen(ctx, 2, 0,0,0x7f000001, 0, 4, 0);
    assert(!a.status && !a.error && a.port);
    int ports[2];
    assert(!pipe(ports));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        close(ports[0]);
        assert(dup2(ports[1], STDOUT_FILENO) == STDOUT_FILENO);
        close(ports[1]);
        char port[16];
        snprintf(port, sizeof port, "%u", a.port);
        execl("./tls_ticket_peer", "./tls_ticket_peer", port, (char *)NULL);
        _exit(127);
    }
    close(ports[1]);
    Word old = ok(hirsel_core_secret_ticket_key(ctx, 4, 0));
    Word fresh = ok(hirsel_core_secret_ticket_key(ctx, 4, 0));
    for (int suite = 0; suite < TICKET_GROUPS * PUBLIC_SUITES; suite++) {
        for (int scenario = EMPTY; scenario < TICKET_CASES; scenario++) {
            serve(ctx, accept_peer(ctx, a.value, ports[0]), old, fresh, scenario);
        }
    }
    close(ports[0]);
    int status;
    assert(waitpid(pid, &status, 0) == pid && status == 0);
    hirsel_core_secret_drop(ctx, fresh);
    hirsel_core_secret_drop(ctx, old);
    hirsel_core_socket_drop(ctx, a.value);
    return 0;
}

static Word seal(Word ctx, Buffer b, char *uses) {
    Buffer policy = {uses, strlen(uses), 0};
    return ok(hirsel_core_secret_seal(ctx, &b, &policy, 0));
}

static Outcome secure(Word ctx, Word socket, int variant, Word *receipt, Word *digest) {
    char pem[4096], der[4096], doc[4096];
    Buffer roots = file("server/ca.pem", pem), leaf = file("server/alpha.der", der);
    Buffer *certs[] = {&leaf}, chain = {certs,1,0};
    Buffer name = {variant == OTHER_NAME ? "beta.test" : "alpha.test", variant == OTHER_NAME ? 9 : 10, 0};
    Buffer h2 = {"h2",2,0}, http = {"http/1.1",8,0}, *offers[] = {&h2, &http}, *swapped[] = {&http, &h2};
    Buffer alpn = {variant == OTHER_ALPN ? swapped : offers, 2, 0};
    Word key = variant == PRESENTING ? seal(ctx, file("server/alpha.p8", doc), "mtls_client_id(alpha.test)") : 0;
    Word req[] = {socket, (Word)&name, variant != OTHER_ROOTS, (Word)&roots, (Word)&alpn, 0,0,0,
                  variant == OTHER_PROFILE ? 0 : 0x100, 0,0,0,0,0, (Word)&chain, key};
    Outcome r = hirsel_core_host_io(ctx, 220, 2, req, variant == PRESENTING, 0);
    if (key) hirsel_core_secret_drop(ctx, key);
    *receipt = req[9];
    *digest = req[10];
    return r;
}

static int cached;

static void resume_case(Word ctx, uint16_t port, const struct ClientCase *t) {
    // OpenSSL tickets live for 7200 seconds.
    if (t->late) time_ms += 7200 * 1000;
    Word receipt, digest, socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, port, 0,0,0,0));
    Outcome halves = hirsel_core_net_split(ctx, ok(secure(ctx, socket, t->variant, &receipt, &digest)), 0);
    assert(receipt >> 56 == ((cached && t->reused) | (t->variant == PRESENTING ? 4 : 0)));
    Word read_half = ok(halves);
    if (t->variant == OTHER_NAME) {
        Buffer ping = {"ping",4,0};
        assert(ok(hirsel_core_host_send_pair(ctx, halves.written, &ping, &(Buffer){0}, 0,0,0,0)) == 4);
    } else {
        assert(digest == UINT64_C(0x8b3111cfc81c633c));
        Buffer a = {"p=tls-server-end-point,,n=,r=A",30,0}, b = {"r=AB,s=c2FsdA==,i=4096",22,0}, none = {0};
        Word secret = seal(ctx, (Buffer){"pencil",6,0}, "tls_send(alpha.test)");
        Word args[] = {halves.written, secret, (Word)&a, (Word)&b, (Word)&none, (Word)&none, 4096, 1000000, 0,0,0};
        Word pending = ok(hirsel_core_host_io(ctx, 238, 0, args, 0, 0));
        assert(!ok(hirsel_core_host_io(ctx, 238, pending, NULL, 3, 0)));
        hirsel_core_secret_drop(ctx, secret);
    }
    char data[5];
    Buffer reply = {data,0,5};
    while (reply.len < 5) assert(ok(hirsel_core_host_recv_bounded(ctx, read_half, &reply, 5-reply.len, 0,0,0,0)));
    assert(!memcmp(data, "reply", 5));
    hirsel_core_socket_drop(ctx, halves.written);
    hirsel_core_socket_drop(ctx, read_half);
}

static uint8_t resume(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    int pair[2], status;
    uint16_t ports[2];
    assert(!pipe(pair));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(dup2(pair[1], STDOUT_FILENO) == STDOUT_FILENO);
        close(pair[0]);
        close(pair[1]);
        execl("./tls_ticket_peer", "./tls_ticket_peer", "fronts", cached ? NULL : "uncached", (char *)NULL);
        _exit(127);
    }
    close(pair[1]);
    assert(read(pair[0], ports, sizeof ports) == sizeof ports);
    close(pair[0]);
    time_ms = issued;
    for (int suite = 0; suite < (cached ? PUBLIC_SUITES : 1); suite++) {
        for (int i = 0; i < (cached ? CLIENT_CASES : NO_CACHE_CASES); i++)
            resume_case(ctx, ports[client_cases[i].front], &client_cases[i]);
    }
    assert(waitpid(pid, &status, 0) == pid && status == 0);
    return 0;
}

static Word refusal;

static uint8_t refuse(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Address a = hirsel_core_host_listen(ctx, 2, 0,0,0x7f000001, 0, 4, 0);
    assert(!a.status && !a.error);
    Word receipt, digest, socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, a.port, 0,0,0,0));
    time_ms = issued;
    Outcome r = secure(ctx, socket, SAME, &receipt, &digest);
    assert(!r.status && r.error == refusal && !r.value && !digest);
    hirsel_core_socket_drop(ctx, a.value);
    return 0;
}

// Run with a settings document and return what the run reports of its cache.
static void bounded(Word *input, const char *setting, Entry entry, const char *report) {
    FILE *f = fopen(SETTINGS, "w");
    assert(f && fprintf(f, "host_v1.Network(tls: Some(TlsSettings(ticket_cache: %s", setting) > 0 && !fclose(f));
    char text[64] = {0};
    FILE *log = tmpfile();
    int saved = dup(STDERR_FILENO);
    assert(log && saved >= 0 && dup2(fileno(log), STDERR_FILENO) == STDERR_FILENO);
    uint8_t rc = hirsel_core_os_run(input, 0, entry);
    assert(dup2(saved, STDERR_FILENO) == STDERR_FILENO && !close(saved));
    rewind(log);
    size_t n = fread(text, 1, sizeof text - 1, log);
    fclose(log);
    if (rc || n != strlen(report) || strcmp(text, report)) fprintf(stderr, "%s: %s\n", setting, text);
    assert(!rc && n == strlen(report) && !strcmp(text, report));
}

static void client_tickets(Word *input) {
    assert(!setenv("SSL_CERT_FILE", "server/ca.pem", 1));
    cached = 1;
    assert(!hirsel_core_os_run(input, 0, resume));
    cached = 0;
    assert(!setenv("HIRSEL_NETWORK_SETTINGS", SETTINGS, 1) && !setenv("HIRSEL_XSTATS", "1", 1));
    bounded(input, "Some(0))))", resume, "tls_cache_refused=0\n");
    // OpenSSL sends two tickets after each full handshake.
    bounded(input, "Some(64))))", resume, "tls_cache_refused=4\n");
    refusal = TLS(9 | 2<<8);
    bounded(input, "Some(67_108_865))))", refuse, "");
    refusal = TLS(9);
    bounded(input, "Some(-1))))", refuse, "");
    assert(!unlink(SETTINGS) && !unsetenv("HIRSEL_NETWORK_SETTINGS") && !unsetenv("HIRSEL_XSTATS"));
}

int main(void) {
    Word grants[] = {1,0,3,0}, rules[4][11] = {
        {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {0,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {2,0,0,(1UL<<16) | (65535UL<<32),(Word)"*.test",6,1},
        {2,0,0,(1UL<<16) | (65535UL<<32),(Word)"*.test",6,0}
    };
    unsigned char pin[] = {0x92,0x4e,0xd5,0x61,0x7f,0x2b,0x56,0x74,0x9a,0x7b,0x1f,0x21,0x74,0xd9,0x51,0x09,
                           0xb7,0xd9,0xbd,0xde,0xa1,0x71,0x12,0x05,0x55,0x71,0xe7,0x14,0xf6,0xdc,0x7b,0x4e};
    memcpy((char *)rules[2]+49, pin, sizeof pin);
    Word input[40] = {4194304, [5]=10, [7]=(Word)grants, [8]=2, [9]=(Word)rules, [10]=4};
    assert(!hirsel_core_os_run(input, 0, exercise));
    client_tickets(input);
    puts("Direct TLS tickets, rotation, PSK binders, scope, expiry, client resumption and Hello consumption passed");
}
