#include "tls_api.h"
#include "tls_tickets.h"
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

static void serve(Word ctx, Address a, Word old, Word fresh, int scenario) {
    Word input[] = {a.value, 0,0,0};
    Word hello = ok(hirsel_core_host_io(ctx, 224, 0, input, 0, 0));
    char der[4096], doc[4096];
    int alternate = scenario == OTHER_LEAF;
    Buffer leaf = file(alternate ? "server/alpha-ed25519.der" : "server/alpha.der", der);
    Buffer key = file(alternate ? "server/alpha-ed25519.p8" : "server/alpha.p8", doc);
    Buffer *certs[] = {&leaf}, chain = {certs,1,0}, policy = {"tls_serve",9,0};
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
    Word args[] = {hello, (Word)&chain, signing, (Word)&alpn, 0,0,0,0,0, scenario == NULL_KEYS ? 0 : (Word)&keys};
    Outcome r = hirsel_core_host_io(ctx, 224, scenario == BAD_HANDLE, args, 4, 0);
    assert(hirsel_core_host_io(ctx, 224, 0, args, 4, 0).error == 1);
    hirsel_core_secret_drop(ctx, signing);
    if (scenario >= BAD_BINDER) {
        assert(!r.status && r.error == (scenario == BAD_BINDER ? (9UL | (4UL << 32)) : 1UL));
        assert(!r.value && !r.written && hirsel_core_net_split(ctx, a.value, 0).error == 1);
    } else {
        assert(ok(r) == a.value && r.written == 1 && !args[8]);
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

int main(void) {
    Word grants[] = {1,0,3,0}, rule[11] = {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)};
    Word input[40] = {4194304, [5]=10, [7]=(Word)grants, [8]=2, [9]=(Word)rule, [10]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct TLS tickets, rotation, PSK binders, scope, expiry and Hello consumption passed");
}
