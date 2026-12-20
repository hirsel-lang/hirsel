#define _GNU_SOURCE
#include "hirsel_rt.h"
#include "../hirsel-rt-tls/tests/identity.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unwind.h>
#include <unistd.h>

static _Unwind_Reason_Code visit(struct _Unwind_Context *ctx, void *arg) {
    unsigned *depth = arg;
    uintptr_t start = _Unwind_GetRegionStart(ctx);
    if (*depth == 0 && start == (uintptr_t)hirsel_core_tls_advance) *depth = 1;
    else if (*depth == 1 && start == (uintptr_t)hirsel_core_tls_pump) *depth = 2;
    return _URC_NO_REASON;
}

static ht_result handshake(ht_connection *c, ht_input in, ht_output out) {
    unsigned depth = 0;
    _Unwind_Backtrace(visit, &depth);
    assert(depth == 2);
    return ht_handshake(c, in, out);
}

static hirsel_event next(void *r) {
    hirsel_event e;
    uint64_t count;
    do count = hirsel_core_reactor_turn(r, &e, 1, 1); while (!count);
    assert(count == 1 && (int64_t)e.result >= 0);
    return e;
}

static void exchange(void *r, hirsel_tls_stream s[2], int first, int second,
                     ht_output a, ht_output b) {
    int op[] = {first, second};
    ht_output plain[] = {a, b};
    uint64_t busy[2];
    for (int i = 0; i < 2; i++) {
        busy[i] = hirsel_core_tls_pump(r, &s[i], op[i], plain[i], NULL);
        assert(busy[i] <= 1);
    }
    while (busy[0] || busy[1]) {
        hirsel_event e = next(r);
        assert(e.token == 1 || e.token == 2);
        int i = e.token - 1;
        assert(busy[i]);
        if (s[i].pending == 6) {
            assert(e.committed == s[i].sent);
            if (op[i] == HIRSEL_WRITE)
                assert(!memmem(s[i].tx.p, e.committed, plain[i].p, plain[i].n));
        }
        busy[i] = hirsel_core_tls_pump(r, &s[i], op[i], plain[i], &e);
        assert(busy[i] <= 1);
    }
}

static void loopback(int mode, ht_context *client, ht_context *server) {
    void *r = calloc(1, hirsel_core_reactor_bytes(8));
    assert(r && !hirsel_core_reactor_init(r, 8, mode, 11));
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    uint32_t len = sizeof addr;
    uint64_t listener = hirsel_core_reactor_socket(AF_INET, SOCK_STREAM);
    assert(!hirsel_core_host_bind(listener, &addr, len));
    assert(!hirsel_core_host_getsockname(listener, &addr, &len) && addr.sin_port);
    assert(!hirsel_core_host_sys_listen(listener, 1));
    uint64_t fd[] = {hirsel_core_reactor_socket(AF_INET, SOCK_STREAM), UINT64_MAX};
    assert(!hirsel_core_reactor_submit(r, 1, 3, listener, NULL, 0, 0));
    assert(!hirsel_core_reactor_submit(r, 2, 4, fd[0], &addr, len, 0));
    for (int i = 0; i < 2; i++) {
        hirsel_event e = next(r);
        if (e.token == 1) fd[1] = e.result;
        else assert(e.token == 2 && !e.result);
    }
    assert(fd[1] != UINT64_MAX && !hirsel_core_host_close(listener));
    uint8_t rx[2][37], tx[2][83];
    hirsel_tls_stream s[2];
    for (int i = 0; i < 2; i++) {
        s[i] = (hirsel_tls_stream){
            .connection = ht_connect(i ? server : client), .fd = fd[i], .token = i + 1,
            .rx = OUT(rx[i]), .tx = OUT(tx[i]), .drain = ht_drain,
            .handshake = handshake, .seal = ht_seal, .open = ht_open
        };
        assert(s[i].connection);
    }
    exchange(r, s, HIRSEL_HANDSHAKE, HIRSEL_HANDSHAKE, (ht_output){0}, (ht_output){0});
    for (int i = 0; i < 2; i++) {
        ht_parameters p;
        assert(ht_negotiated(s[i].connection, &p) && p.version == 0x304);
        assert(p.alpn.n == 2 && !memcmp(p.alpn.p, "h2", 2));
    }
    uint8_t msg[] = "a private payload across multiple reactor turns";
    uint8_t echo[sizeof msg], reply[sizeof msg];
    exchange(r, s, HIRSEL_WRITE, HIRSEL_READ, OUT(msg), OUT(echo));
    assert(s[0].transferred == sizeof msg && s[1].transferred == sizeof msg);
    assert(!memcmp(msg, echo, sizeof msg));
    exchange(r, s, HIRSEL_READ, HIRSEL_WRITE, OUT(reply), OUT(echo));
    assert(s[0].transferred == sizeof msg && s[1].transferred == sizeof msg);
    assert(!memcmp(msg, reply, sizeof msg));
    assert(hirsel_core_tls_pump(r, s, HIRSEL_READ, OUT(reply), NULL) == 1);
    hirsel_event wrong = {.token = s[1].token};
    assert((int64_t)hirsel_core_tls_pump(r, s, HIRSEL_READ, OUT(reply), &wrong) == -EINVAL);
    assert(s[0].pending == 5 && s[0].transferred == 0);
    assert(!shutdown(fd[1], SHUT_WR));
    hirsel_event eof = next(r);
    assert((int64_t)hirsel_core_tls_pump(r, s, HIRSEL_READ, OUT(reply), &eof) == -ECONNRESET);
    assert(!s[0].transferred);
    for (int i = 0; i < 2; i++) {
        ht_free(s[i].connection);
        assert(!hirsel_core_host_close(fd[i]));
    }
    assert(!hirsel_core_reactor_stop(r));
    while (hirsel_core_reactor_pending(r)) {
        hirsel_event event;
        assert(!hirsel_core_reactor_turn(r, &event, 1, 1));
    }
    assert(!hirsel_core_reactor_destroy(r));
    free(r);
    printf("%s TCP TLS 1.3 h2 encrypted echo passed\n", mode == 1 ? "io_uring" : "epoll");
}

static void containment(void) {
    uint64_t args[11];
    int pidfd;
    int64_t child = hirsel_core_exec_clone(args, &pidfd);
    if (!child) _exit(42);
    siginfo_t info;
    assert(child > 0 && !hirsel_core_exec_wait(pidfd, &info, 0));
    assert(info.si_pid == child && info.si_code == CLD_EXITED && info.si_status == 42);
    assert(!hirsel_core_host_close(pidfd));
    struct stat group, guest;
    assert(!fstat(7, &group) && !fstat(9, &guest));
    uint64_t image = hirsel_core_contained_pin(9, guest.st_size);
    assert((int64_t)image >= 8);
    uint64_t request[] = {8, 3, 7, 1, 16777216, 1048576, group.st_ino + 1, 3000, 1};
    uint64_t reply[6];
    hirsel_core_contained_run(request, reply, image, 8, 7, 10, UINT64_MAX);
    assert(reply[4] == EPERM && reply[5] == 0);
    request[6] = group.st_ino;
    for (int i = 1; i <= 2; i++) {
        request[8] = i;
        hirsel_core_contained_run(request, reply, image, 8, 7, 10, UINT64_MAX);
        assert(!memcmp(request, reply, 32));
        assert(reply[4] == (i == 1 ? 0 : ENOMEM) && reply[5] == (i == 1 ? 42 : 0));
        assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    }
    assert(!hirsel_core_host_close(image));
    puts("Exec clone3, delegated cgroup v2, RLIMIT_AS and pidfd reaping passed");
}

__attribute__((noinline)) uint32_t sample_crc(const uint8_t *bytes, size_t n) {
    return hirsel_core_crc32(0, bytes, n) ^ UINT32_MAX;
}

static uint64_t word(const uint8_t *p) {
    uint64_t v;
    memcpy(&v, p, sizeof v);
    return v;
}

static void profile(uint64_t lo, uint64_t hi) {
    static uint64_t ring[266240 / 8];
    static uint8_t bytes[1 << 20];
    FILE *perf = tmpfile();
    assert(perf && !hirsel_core_prof_header(fileno(perf), ring));
    assert(!hirsel_core_prof_open(ring, 0, UINT64_MAX, 256, 0, 1, 0, 0, 997, 4096, 0));
    assert(!hirsel_core_prof_control(ring, 1));
    assert(sample_crc(bytes, sizeof bytes) == (0xa738ea1cU ^ UINT32_MAX));
    assert(!hirsel_core_prof_control(ring, 0));
    assert(!hirsel_core_prof_drain(ring, fileno(perf)));
    assert(ring[6] && !ring[5]);
    assert(!hirsel_core_prof_close(ring));
    printf("perf_event_open %" PRIu64 " samples, zero lost\n", ring[6]);
    assert(!fseek(perf, 8, SEEK_SET));
    uint32_t n;
    uint8_t frame[65564];
    while (fread(&n, 4, 1, perf)) {
        assert(n <= sizeof frame && n >= 23 && fread(frame, n, 1, perf));
        if (frame[16]) continue;
        const uint8_t *body = frame + 23;
        uint64_t pc = word(body);
        if (pc < lo || pc >= hi) continue;
        const uint8_t *regs = body + 48 + 8 * word(body + 40);
        assert(word(regs) == 2 && word(regs + 24) == pc);
        const uint8_t *stack = regs + 48;
        uint64_t saved = word(regs + 40);
        assert(saved && stack + saved + 8 == frame + n);
        uint64_t used = word(stack + saved);
        assert(used <= saved);
        FILE *out = fopen("sample", "wx");
        assert(out);
        fprintf(out, "%#" PRIx64 " %#" PRIx64 " %#" PRIx64 " ", pc, word(regs + 16), word(regs + 8));
        for (size_t j = 0; j < used; j++) fprintf(out, "%02x", stack[j]);
        fputc('\n', out);
        assert(!fclose(out));
        fclose(perf);
        return;
    }
    assert(0 && "no sampled CRC frame");
}

void core_checks(void);
void replay_checks(void);

int main(int argc, char **argv) {
    setbuf(stdout, NULL);
    containment();
    replay_checks();
    core_checks();
    identity id;
    EVP_PKEY *key = EVP_PKEY_Q_keygen(NULL, NULL, "ED25519");
    generate(&id, key, 1);
    EVP_PKEY_free(key);
    ht_config cfg = {HT_CLIENT, 0x100, 0x304, 0x304, HT_NO_CLIENT_CERT,
                     IN("localhost"), IN("\x02h2"), &id.der, 1};
    ht_context *client = ht_create(&cfg);
    cfg.role = HT_SERVER;
    cfg.root_count = 0;
    ht_context *server = ht_create(&cfg);
    assert(client && server && ht_import_key(server, &id.der, 1, id.pkcs8));
    loopback(1, client, server);
    loopback(2, client, server);
    ht_destroy(server);
    ht_destroy(client);
    assert(argc == 3);
    profile(strtoull(argv[1], NULL, 16), strtoull(argv[2], NULL, 16));
}
