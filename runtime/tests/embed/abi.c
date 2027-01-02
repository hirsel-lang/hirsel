#define _GNU_SOURCE
#include "hirsel_embed.h"
#include "fixture.h"
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

_Static_assert(HIRSEL_EMBED_ABI == 4 && sizeof(hirsel_runtime) == 8 && sizeof(hirsel_session) == 16, "v4");
_Static_assert(offsetof(hirsel_embed_inputs, argv) == 8 && offsetof(hirsel_embed_inputs, dirc) == 64 &&
               sizeof(hirsel_embed_inputs) == 72 && sizeof(hirsel_dir_handle) == 24, "input table");
_Static_assert(offsetof(hirsel_embed_config, inputs) == 128 && sizeof(hirsel_embed_config) == 136, "config");
_Static_assert(HIRSEL_OK == 0 && HIRSEL_ABI_MISMATCH == 1 && HIRSEL_REFUSED == 2 &&
               HIRSEL_STOPPED == 3 && HIRSEL_ALREADY_RUNNING == 4 && HIRSEL_AGAIN == 5 &&
               HIRSEL_TOO_SMALL == 6 && HIRSEL_TOO_LARGE == 7 && HIRSEL_ENDED == 8 &&
               HIRSEL_TIMEOUT == 9 && HIRSEL_FULL == 10 && HIRSEL_HOST_MEMORY == 11, "status");
_Static_assert(HIRSEL_END_STOPPED == 0 && HIRSEL_END_PLACE_FAILED == 2 && HIRSEL_END_RUN_STOP == 3 &&
               HIRSEL_END_HANGUP == 4 && HIRSEL_END_REFUSED == 5 && HIRSEL_END_PEER == 6 &&
               HIRSEL_END_PROTOCOL == 7, "terminal");
_Static_assert(HIRSEL_READY_RECV == 1 && HIRSEL_READY_SEND == 2 && HIRSEL_READY_END == 4 &&
               HIRSEL_READY_OPEN == 8 && HIRSEL_DIAL_TOKEN_MAX == 4089, "levels");

typedef struct { uint64_t charge, held, peak; } levels;
extern int hirsel_embed_gate_bytes(uint64_t, uint64_t, uint32_t, uintptr_t);
extern int hirsel_embed_gate_inject(uint64_t, uint64_t, uintptr_t, uint64_t);
extern int hirsel_embed_gate_reads(uint64_t, uint64_t, uint32_t);
extern int hirsel_embed_gate_pause_empty_recv(uint64_t, uint64_t);

static uint8_t reason[128];
static hirsel_buffer report = {reason, sizeof reason, 0};
static hirsel_embed_config cfg = {.size = sizeof cfg, .abi = HIRSEL_EMBED_ABI,
    .n_place = PLACE_BYTES, .client_bytes = FRAME + 64, .start_timeout_ms = 5000};

static void reject(const hirsel_embed_config *input, hirsel_status expected) {
    hirsel_runtime rt = {99};
    assert(hirsel_embed_v4_start(input, &rt, &report) == expected);
    assert(!rt.generation);
}

static hirsel_runtime start(void) {
    hirsel_runtime rt;
    assert(hirsel_embed_v4_start(&cfg, &rt, &report) == HIRSEL_OK && rt.generation);
    reject(&cfg, HIRSEL_ALREADY_RUNNING);
    return rt;
}

static void stop(hirsel_runtime rt) {
    static const uint8_t end[] = {HIRSEL_END_STOPPED, 0, 0, 0, 232, 3, 0, 0};
    assert(hirsel_embed_v4_stop(rt, &report) == HIRSEL_OK);
    assert(report.len == sizeof end && !memcmp(reason, end, sizeof end));
    assert(hirsel_embed_v4_stop(rt, &report) == HIRSEL_STOPPED);
    assert_idle();
}

static void ordinary_programs(void) {
    uint64_t baseline = host_blocks;
    hirsel_embed_config program = cfg;
    program.client_bytes = 0;
    assert(run_archive(&program, &report, 2, 0) == HIRSEL_REFUSED && !ordinary_calls);
    assert(run_archive(&cfg, &report, 1, 0) == HIRSEL_REFUSED && ordinary_calls == 1);
    assert(run_archive(&program, &report, 0, 1) == HIRSEL_REFUSED);
    assert_idle();
    for (unsigned i = 0; i < 100; ++i) {
        refuse_launch = i % 2;
        assert(run_archive(&program, &report, 0, 0) == (refuse_launch ? HIRSEL_REFUSED : HIRSEL_OK));
        assert(ordinary_calls == i + 2 && host_blocks == baseline);
        assert_idle();
    }
    refuse_launch = 0;
    hirsel_runtime rt = start();
    assert(run_archive(&program, &report, 0, 0) == HIRSEL_ALREADY_RUNNING && ordinary_calls == 101);
    stop(rt);
    assert(run_archive(&program, &report, 0, 0) == HIRSEL_OK && ordinary_calls == 102);
    assert_idle();
}

static hirsel_session dial(hirsel_runtime rt) {
    uint64_t max;
    hirsel_session s;
    assert(!hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &s));
    assert(max == FRAME && s.session && s.generation == rt.generation);
    return s;
}

static void arguments(void) {
    size_t page = (size_t)sysconf(_SC_PAGESIZE);
    uint8_t *p = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(p != MAP_FAILED && !mprotect(p + page, page, PROT_NONE));
    uint32_t *prefix = (uint32_t *)(p + page - 8);
    *prefix = 4;
    reject((const void *)prefix, HIRSEL_ABI_MISMATCH);
    cfg.inputs = (const void *)prefix;
    reject(&cfg, HIRSEL_ABI_MISMATCH);
    assert(!munmap(p, 2 * page));
    struct { hirsel_embed_inputs inputs; uint64_t tail; } ext = {
        .inputs = {.size = sizeof ext, .abi = 4}, .tail = 1};
    cfg.inputs = &ext.inputs;
    reject(&cfg, HIRSEL_ABI_MISMATCH);
    ext.tail = 0;
    ext.inputs.abi = 3;
    reject(&cfg, HIRSEL_ABI_MISMATCH);
    ext.inputs.abi = 4;
    ext.inputs.argc = 1;
    reject(&cfg, HIRSEL_ABI_MISMATCH);
    hirsel_bytes value = {(const uint8_t *)"x", SIZE_MAX};
    ext.inputs.argv = &value;
    reject(&cfg, HIRSEL_TOO_LARGE);
    ext.inputs.argc = SIZE_MAX;
    reject(&cfg, HIRSEL_TOO_LARGE);
    cfg.inputs = NULL;
    hirsel_embed_config bad = cfg;
    bad.abi--;
    reject(&bad, HIRSEL_ABI_MISMATCH);
    bad = cfg;
    bad.start_timeout_ms = 0;
    reject(&bad, HIRSEL_ABI_MISMATCH);
    bad = cfg;
    bad.digest.len = 32;
    reject(&bad, HIRSEL_ABI_MISMATCH);
    struct { hirsel_embed_config config; uint64_t tail; } more = {cfg, 1};
    more.config.size = sizeof more;
    reject(&more.config, HIRSEL_ABI_MISMATCH);
    assert(!launches);
    more.tail = 0;
    hirsel_runtime rt;
    assert(!hirsel_embed_v4_start(&more.config, &rt, &report));
    stop(rt);
    refuse_launch = 1;
    reject(&cfg, HIRSEL_REFUSED);
    assert_idle();
    refuse_launch = 0;
    --cfg.client_bytes;
    reject(&cfg, HIRSEL_REFUSED);
    assert(report.len == 19 && !memcmp(reason, "ClientBytesTooSmall", 19));
    assert_idle();
    ++cfg.client_bytes;
}

static void frames(void) {
    hirsel_runtime rt = start();
    hirsel_session s, other;
    uint64_t max, seq;
    uint32_t flags;
    uint8_t token[HIRSEL_DIAL_TOKEN_MAX + 1];
    memset(token, 't', sizeof token);
    assert(hirsel_embed_v4_dial(rt, (hirsel_bytes){token, sizeof token}, &max, &s) == HIRSEL_TOO_LARGE);
    assert(!max && !s.session && !opens);
    assert(!hirsel_embed_v4_dial(rt, (hirsel_bytes){token, sizeof token - 1}, &max, &s));
    assert(max == FRAME && opens == 1);
    assert(hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &other) == HIRSEL_FULL);
    assert(!max && !other.generation && !other.session);
    assert(!hirsel_embed_v4_wait(s, 0, 0, 0, &seq, &flags));
    assert(seq == 1 && flags == (HIRSEL_READY_OPEN | HIRSEL_READY_SEND));
    assert(hirsel_embed_v4_wait(s, HIRSEL_READY_RECV, seq, 1, &seq, &flags) == HIRSEL_TIMEOUT);
    assert(hirsel_embed_v4_wait(s, 16, 0, 0, &seq, &flags) == HIRSEL_ABI_MISMATCH);
    assert(hirsel_embed_v4_recv(s, NULL) == HIRSEL_ABI_MISMATCH);
    assert(hirsel_embed_v4_send(s, (hirsel_bytes){NULL, 1}) == HIRSEL_ABI_MISMATCH);
    assert(!hirsel_embed_gate_pause_empty_recv(s.generation, s.session));
    assert(hirsel_embed_v4_send(s, (hirsel_bytes){0}) == HIRSEL_AGAIN);
    assert(!hirsel_embed_gate_reads(s.generation, s.session, 1));
    uint8_t *copy = malloc(FRAME);
    assert(copy);
    hirsel_buffer buf = {copy, FRAME, 0};
    for (unsigned round = 1; round <= 2; ++round) {
        uint8_t *p = malloc(FRAME + 1);
        assert(p);
        memset(p, round, FRAME + 1);
        assert(hirsel_embed_v4_send(s, (hirsel_bytes){p, FRAME + 1}) == HIRSEL_TOO_LARGE);
        assert(!hirsel_embed_v4_send(s, (hirsel_bytes){p, FRAME}));
        memset(p, 0, FRAME);
        free(p);
        assert(hirsel_embed_v4_send(s, (hirsel_bytes){0}) == HIRSEL_AGAIN);
        assert(!hirsel_embed_v4_wait(s, HIRSEL_READY_RECV, seq, 0, &seq, &flags));
        assert(flags == (HIRSEL_READY_RECV | HIRSEL_READY_OPEN) && seq == last_sequence + 1);
        levels level;
        assert(!hirsel_embed_gate_bytes(s.generation, s.session, 0, (uintptr_t)&level));
        assert(level.held == FRAME && level.peak == FRAME && level.charge == cfg.client_bytes);
        memset(copy, 0xa5, FRAME);
        buf.cap = FRAME - 1;
        assert(hirsel_embed_v4_recv(s, &buf) == HIRSEL_TOO_SMALL && buf.len == FRAME);
        for (size_t i = 0; i < FRAME; ++i) assert(copy[i] == 0xa5);
        buf.cap = FRAME;
        assert(!hirsel_embed_v4_recv(s, &buf) && buf.len == FRAME);
        for (size_t i = 0; i < FRAME; ++i) assert(copy[i] == round);
        assert(hirsel_embed_v4_recv(s, &buf) == HIRSEL_AGAIN && !buf.len);
    }
    assert(send_attempts == 2);
    assert(!hirsel_embed_v4_hangup(s));
    other = dial(rt);
    assert(other.session != s.session && hirsel_embed_v4_hangup(s) == HIRSEL_STOPPED);
    uint8_t binary[] = {0x82, 2, 'a', 'b'};
    assert(!hirsel_embed_gate_inject(rt.generation, other.session, (uintptr_t)binary, sizeof binary));
    assert(!hirsel_embed_v4_recv(other, &report) && report.len == 2 && !memcmp(reason, "ab", 2));
    binary[0] = 0x83;
    assert(!hirsel_embed_gate_inject(rt.generation, other.session, (uintptr_t)binary, sizeof binary));
    assert(hirsel_embed_v4_wait(other, 0, 0, 0, &seq, &flags) == HIRSEL_ENDED && (flags & HIRSEL_READY_END));
    assert(hirsel_embed_v4_send(other, (hirsel_bytes){0}) == HIRSEL_ENDED);
    hirsel_buffer small = {0};
    assert(hirsel_embed_v4_recv(other, &small) == HIRSEL_TOO_SMALL && small.len == 8);
    for (int i = 0; i < 2; ++i) {
        const uint8_t end[] = {HIRSEL_END_PROTOCOL, 0, 0, 0, 234, 3, 0, 0};
        assert(hirsel_embed_v4_recv(other, &report) == HIRSEL_ENDED);
        assert(report.len == 8 && !memcmp(reason, end, 8));
    }
    unsigned before = stops;
    assert(hirsel_embed_v4_stop(rt, &small) == HIRSEL_TOO_SMALL && small.len == 8 && stops == before);
    assert(!hirsel_embed_v4_hangup(other));
    stop(rt);
    hirsel_runtime next = start();
    assert(next.generation != rt.generation);
    assert(hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &s) == HIRSEL_STOPPED);
    assert(hirsel_embed_v4_recv(other, &report) == HIRSEL_STOPPED);
    for (size_t i = 0; i < FRAME; ++i) assert(copy[i] == 2);
    free(copy);
    stop(next);
}

typedef struct {
    hirsel_session session;
    hirsel_runtime rt;
    int hangup;
    pthread_barrier_t rendezvous;
    atomic_int done;
} Race;

static void arrive(Race *r) {
    int result = pthread_barrier_wait(&r->rendezvous);
    assert(!result || result == PTHREAD_BARRIER_SERIAL_THREAD);
}

static void *send_one(void *arg) {
    Race *r = arg;
    uint8_t payload[] = {9, 8, 7};
    assert(!hirsel_embed_v4_send(r->session, (hirsel_bytes){payload, sizeof payload}));
    return NULL;
}

static void *wait_end(void *arg) {
    Race *r = arg;
    uint64_t seq = 0;
    uint32_t flags;
    assert(!hirsel_embed_v4_wait(r->session, 0, 0, 0, &seq, &flags) && seq == 1);
    arrive(r);
    hirsel_status status;
    do {
        status = hirsel_embed_v4_wait(r->session, HIRSEL_READY_END, seq, 5000, &seq, &flags);
    } while (status == HIRSEL_OK);
    assert(status == HIRSEL_STOPPED);
    return NULL;
}

static void *retire(void *arg) {
    Race *r = arg;
    arrive(r);
    if (r->hangup) assert(!hirsel_embed_v4_hangup(r->session));
    stop(r->rt);
    atomic_store(&r->done, 1);
    return NULL;
}

static void stop_race(int hangup) {
    Race r = {.rt = start(), .hangup = hangup};
    r.session = dial(r.rt);
    pthread_t sender, waiter, stopper;
    assert(!pthread_barrier_init(&r.rendezvous, NULL, 2));
    hold_send();
    assert(!pthread_create(&waiter, NULL, wait_end, &r));
    arrive(&r);
    assert(!pthread_create(&sender, NULL, send_one, &r));
    await_send();
    assert(!pthread_create(&stopper, NULL, retire, &r));
    arrive(&r);
    assert(!atomic_load(&r.done));
    release_send();
    assert(!pthread_join(sender, NULL) && !pthread_join(waiter, NULL) && !pthread_join(stopper, NULL));
    assert(!pthread_barrier_destroy(&r.rendezvous));
    assert(atomic_load(&r.done));
    assert(hirsel_embed_v4_send(r.session, (hirsel_bytes){0}) == HIRSEL_STOPPED);
    assert(hirsel_embed_v4_recv(r.session, &report) == HIRSEL_STOPPED);
}

static void independent_sessions(void) {
    cfg.client_bytes *= 2;
    hirsel_runtime rt = start();
    hirsel_session a = dial(rt), b = dial(rt), extra;
    uint64_t max;
    assert(hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &extra) == HIRSEL_FULL);
    uint8_t bytes[] = {41, 42};
    assert(!hirsel_embed_v4_send(a, (hirsel_bytes){bytes, 1}));
    assert(!hirsel_embed_v4_send(b, (hirsel_bytes){bytes + 1, 1}));
    assert(!hirsel_embed_v4_hangup(a));
    hirsel_session c = dial(rt);
    assert(c.session != a.session && c.session != b.session);
    assert(hirsel_embed_v4_recv(c, &report) == HIRSEL_AGAIN);
    assert(!hirsel_embed_v4_recv(b, &report) && report.len == 1 && reason[0] == 42);
    assert(!hirsel_embed_v4_send(c, (hirsel_bytes){0}));
    assert(!hirsel_embed_v4_recv(c, &report) && !report.len);
    stop(rt);
    assert(hirsel_embed_v4_hangup(b) == HIRSEL_STOPPED && hirsel_embed_v4_hangup(c) == HIRSEL_STOPPED);
    cfg.client_bytes /= 2;
}

static volatile sig_atomic_t forwarded;

static void preceding(int sig, siginfo_t *info, void *context) {
    sigset_t mask;
    if (sig == SIGSEGV && info && info->si_signo == sig && context &&
        !sigprocmask(SIG_SETMASK, NULL, &mask) && sigismember(&mask, SIGUSR1))
        ++forwarded;
}

static void count(int sig) {
    if (sig == SIGSEGV) forwarded += 10;
}

static void die_by(struct sigaction action) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        const struct rlimit none = {0, 0};
        assert(!setrlimit(RLIMIT_CORE, &none));
        alarm(20);
        assert(!sigaction(SIGSEGV, &action, NULL));
        stop(start());
        if (action.sa_handler != SIG_DFL) assert(!raise(SIGSEGV));
        assert(forwarded == (action.sa_handler == count ? 10 : 0));
        if (action.sa_handler == SIG_IGN) {
            const volatile char *p = mmap(NULL, 1, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
            assert(p != MAP_FAILED);
            (void)*p;
        } else {
            (void)raise(SIGSEGV);
        }
        _exit(0);
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status) && WTERMSIG(status) == SIGSEGV);
}

static void exec_grant(void) {
    const char grant[] = "# Exec=/a b\n Exec=/policy tool", why[] = "TargetCapabilityUnsupported(Exec)";
    cfg.exec_helper = (hirsel_bytes){(const uint8_t *)"/usr/bin/yes", 12};
    stop(start());
    cfg.grants = (hirsel_bytes){(const uint8_t *)grant, sizeof grant - 1};
    unsigned before = launches;
    reject(&cfg, HIRSEL_REFUSED);
    assert(report.len == sizeof why - 1 && !memcmp(reason, why, sizeof why - 1) && launches == before);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    cfg.grants = cfg.exec_helper = (hirsel_bytes){0};
    assert_idle();
}

static void replaced_handler(void) {
    struct sigaction host = {.sa_handler = count}, ours, live;
    assert(!raise(SIGSEGV) && forwarded == 1);
    assert(!sigemptyset(&host.sa_mask) && !sigaction(SIGSEGV, &host, &ours));
    unsigned before = launches;
    reject(&cfg, HIRSEL_REFUSED);
    assert(report.len == 20 && !memcmp(reason, "FaultHandlerReplaced", 20) && launches == before);
    assert(!sigaction(SIGSEGV, NULL, &live) && live.sa_handler == count);
    assert(!raise(SIGSEGV) && forwarded == 11);
    assert(!sigaction(SIGSEGV, &ours, NULL));
    stop(start());
    assert(!raise(SIGSEGV) && forwarded == 12);
}

int main(void) {
    uint8_t fp[32];
    install_image(ECHO, fp);
    cfg.manifest_fp = (hirsel_bytes){fp, sizeof fp};
    hirsel_bytes manifest = hirsel_embed_v4_manifest();
    const char expected[] = "{\"entries\":[],\"tables\":[],\"version\":2}";
    assert(manifest.len == sizeof expected - 1 && !memcmp(manifest.ptr, expected, manifest.len));
    die_by((struct sigaction){.sa_handler = SIG_DFL});
    die_by((struct sigaction){.sa_handler = SIG_IGN});
    die_by((struct sigaction){.sa_handler = count, .sa_flags = SA_RESETHAND});
    struct sigaction prior = {.sa_sigaction = preceding, .sa_flags = SA_SIGINFO};
    assert(!sigemptyset(&prior.sa_mask) && !sigaddset(&prior.sa_mask, SIGUSR1));
    assert(!sigaction(SIGSEGV, &prior, NULL));
    arguments();
    frames();
    independent_sessions();
    stop_race(0);
    stop_race(1);
    exec_grant();
    ordinary_programs();
    replaced_handler();
    assert(!memcmp(manifest.ptr, expected, manifest.len));
    puts("embed v4 ABI, retained frames and cooperative stop passed");
}
