#define _GNU_SOURCE
#include "tls_api.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <semaphore.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Word hirsel_core_direct_reactor(Word, Word, Word *);
extern Word hirsel_core_io_watch(Word, Word *, Word, Word, Word, Word);
extern void hirsel_core_io_unwatch(Word, Word *);
extern Word __real_hirsel_core_host_setsockopt(Word, Word, Word, Word, Word);
extern Outcome __real_hirsel_core_poll_port(Word, Word, Word);
extern Word __real_hirsel_core_host_accept4(Word, Word, Word, Word);
extern Word __real_hirsel_core_host_sys_connect(Word, Word, Word);

static const Word unsupported = 0x4000000200000008;
static const Word loopback = 0x7f000001;
static const Word tuned[10] = {0, 0, 0x7f000001, 0, 128, 7, 8192 | (16384UL << 32),
    5000 | (16384UL << 32), 60UL << 32, 7 | (3UL << 32)};
static int observed = -1, inject;
static unsigned calls;
static int accept_error, accept_faults, doomed, dead = -1, connect_error;
static unsigned accepts, connects;

Word __wrap_hirsel_core_host_accept4(Word fd, Word addr, Word size, Word flags) {
    accepts++;
    if (accept_faults) {
        accept_faults--;
        return (Word)-accept_error;
    }
    Word peer = __real_hirsel_core_host_accept4(fd, addr, size, flags);
    if ((int64_t)peer >= 0) {
        dead = doomed ? (int)peer : -1;
        doomed = 0;
    }
    return peer;
}

Word __wrap_hirsel_core_host_sys_connect(Word fd, Word addr, Word size) {
    connects++;
    Word rc = __real_hirsel_core_host_sys_connect(fd, addr, size);
    if (connect_error && (!rc || rc == (Word)-EINPROGRESS)) rc = (Word)-connect_error;
    return rc;
}

Word __wrap_hirsel_core_host_setsockopt(Word fd, Word level, Word opt, Word value, Word size) {
    observed = (int)fd;
    calls++;
    if ((int)fd == dead && level == IPPROTO_TCP) return (Word)-EINVAL;
    if (level == IPPROTO_TCP && opt == TCP_NOTSENT_LOWAT && inject) {
        int error = inject;
        inject = 0;
        return (Word)-error;
    }
    return __real_hirsel_core_host_setsockopt(fd, level, opt, value, size);
}

static int get(int fd, int level, int name) {
    int value;
    socklen_t len = sizeof(value);
    assert(!getsockopt(fd, level, name, &value, &len) && len == sizeof(value));
    return value;
}

static void configured(int fd) {
    assert(get(fd, IPPROTO_TCP, TCP_NODELAY) == 1);
    assert(get(fd, IPPROTO_TCP, TCP_QUICKACK) == 1);
    assert(get(fd, IPPROTO_TCP, TCP_NOTSENT_LOWAT) == 16384);
    assert(get(fd, IPPROTO_TCP, TCP_USER_TIMEOUT) == 5000);
    assert(get(fd, SOL_SOCKET, SO_KEEPALIVE) == 1);
    assert(get(fd, IPPROTO_TCP, TCP_KEEPIDLE) == 60);
    assert(get(fd, IPPROTO_TCP, TCP_KEEPINTVL) == 7);
    assert(get(fd, IPPROTO_TCP, TCP_KEEPCNT) == 3);
    assert(get(fd, SOL_SOCKET, SO_RCVBUF) >= 16384);
    assert(get(fd, SOL_SOCKET, SO_SNDBUF) >= 32768);
}

static Word ok(Outcome o) {
    assert(!o.status && !o.error);
    return o.value;
}

static void refuse(Word ctx, Word net, Word *args, uint8_t mode, Word error) {
    Word before[10];
    memcpy(before, args, sizeof(before));
    Outcome r = hirsel_core_host_io(ctx, 245, net, args, mode, 0);
    assert(!r.status && !r.value && !r.written && r.error == error);
    assert(!memcmp(before, args, sizeof(before)));
}

static void closed(int fd) {
    assert(fd >= 0 && fcntl(fd, F_GETFD) == -1 && errno == EBADF);
}

static int dial(Word port) {
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(loopback),
                               .sin_port=htons(port)};
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0 && !connect(fd, (struct sockaddr *)&addr, sizeof(addr)));
    return fd;
}

// Make the listener ready from outside the run, once the provider has found
// its port empty. Nothing inside the run props up the port: the dispatcher is
// free to sleep until the pending accept completes.
static Word delayed_port;
static unsigned polls;
static pthread_t dialer;
static void *late_dial(void *port) {
    assert(!poll(0, 0, 20));
    int peer = dial((Word)port);
    assert(!close(peer));
    return 0;
}
Outcome __wrap_hirsel_core_poll_port(Word ctx, Word port, Word site) {
    Outcome r = __real_hirsel_core_poll_port(ctx, port, site);
    if (delayed_port && !polls++) {
        assert(!r.status && !r.written);
        assert(!pthread_create(&dialer, 0, late_dial, (void *)delayed_port));
        delayed_port = 0;
    }
    return r;
}

static void live(Word ctx) {
    Word args[10] = {0, 0, loopback, 0, 128, 1};
    Address plain = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 128, 0);
    assert(!plain.status && !plain.error && plain.port && plain.lo == loopback);
    assert(get(observed, IPPROTO_TCP, TCP_NODELAY) == 1);
    hirsel_core_socket_drop(ctx, plain.value);
    Word listener = ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0));
    struct sockaddr_in addr;
    socklen_t len = sizeof(addr);
    assert(!getsockname(observed, (struct sockaddr *)&addr, &len) && len == sizeof(addr));
    assert(listener && args[3] && args[3] == ntohs(addr.sin_port));
    assert(addr.sin_family == AF_INET && args[2] == ntohl(addr.sin_addr.s_addr));
    assert(args[0] == plain.family && args[1] == plain.hi && args[2] == plain.lo);
    assert(get(observed, IPPROTO_TCP, TCP_NODELAY) == 1 && !get(observed, SOL_SOCKET, SO_KEEPALIVE));
    hirsel_core_socket_drop(ctx, listener);
    closed(observed);

    memcpy(args, tuned, sizeof(args));
    inject = EINTR;
    listener = ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0));
    int server = observed;
    assert(listener && !inject && get(server, SOL_SOCKET, SO_ACCEPTCONN) == 1);
    configured(server);
    Word port = args[3];
    memset(args, 0, sizeof(args));
    int client = dial(port);
    inject = ENOPROTOOPT;
    Address failed = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!failed.status && failed.error == unsupported && !failed.value && !inject);
    closed(observed);
    close(client);
    client = dial(port);
    Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!peer.error && !peer.status && peer.value && observed != server);
    configured(observed);
    hirsel_core_socket_drop(ctx, peer.value);
    closed(observed);
    close(client);
    hirsel_core_socket_drop(ctx, listener);
    closed(server);
}

static int local_port(int fd) {
    struct sockaddr_in addr;
    socklen_t len = sizeof(addr);
    assert(!getsockname(fd, (struct sockaddr *)&addr, &len));
    return ntohs(addr.sin_port);
}

static void accept_faulted(Word ctx) {
    Word args[10] = {0, 0, loopback, 0, 128, 1};
    Word listener = ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0));
    int client = dial(args[3]);
    int skipped[] = {EINTR, ECONNABORTED, ECONNRESET, EPERM, EPROTO, ENETDOWN, ENOPROTOOPT,
                     EHOSTDOWN, ENONET, EHOSTUNREACH, EOPNOTSUPP, ENETUNREACH};
    for (unsigned i = 0; i < sizeof(skipped) / sizeof(*skipped); i++) {
        accept_error = skipped[i];
        accept_faults = 1;
        Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
        assert(!accept_faults && !peer.status && !peer.error && peer.port == local_port(client));
        hirsel_core_socket_drop(ctx, peer.value);
        close(client);
        client = dial(args[3]);
    }
    int exhausted[] = {ENOBUFS, ENOMEM, EMFILE, ENFILE};
    for (unsigned i = 0; i < 4; i++) {
        accept_error = exhausted[i];
        accept_faults = 1;
        unsigned before = accepts;
        Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
        assert(!peer.status && peer.error == 13 && !peer.value && accepts == before + 1);
    }
    accept_error = ECONNABORTED;
    accept_faults = 1 << 20;
    Address failed = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!failed.status && failed.error == 7 && !failed.value && accept_faults);
    accept_faults = 0;

    int next = dial(args[3]);
    doomed = 1;
    Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!doomed && !peer.status && !peer.error && peer.port == local_port(next));
    char byte;
    assert(recv(client, &byte, 1, 0) <= 0);
    assert(recv(next, &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    hirsel_core_socket_drop(ctx, peer.value);
    close(client);
    close(next);

    connect_error = EINTR;
    unsigned before = connects;
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0, 0, loopback, args[3], 0, 0, 0, 0));
    assert(socket && connects == before + 1);
    connect_error = 0;
    hirsel_core_socket_drop(ctx, socket);
    hirsel_core_socket_drop(ctx, listener);
}

static Word *provider_slot(Word ctx) {
    return (Word *)(*(Word *)(ctx + 160) + 40);
}

static void recorded(Word ctx, Word handle, uint8_t op, uint8_t mode, Word *args) {
    Word before[14];
    if (args) memcpy(before, args, sizeof(before));
    Outcome r = hirsel_core_host_io(ctx, op, handle, args, mode, 0);
    assert(!r.status && !r.value && !r.written && r.error == 0x4000000300000008);
    assert(!args || !memcmp(before, args, sizeof(before)));
}

// Direct never records. A foreign provider in the handle-list slot stands for a tape.
static void recording(Word ctx) {
    static Word tape[6];
    Word *slot = provider_slot(ctx), own = *slot;
    *slot = (Word)tape;
    Word args[14] = {0, 0, loopback, 0, 128, 1};
    hirsel_core_socket_drop(ctx, ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0)));
    args[3] = 0;
    Word listener = ok(hirsel_core_host_io(ctx, 246, 2, args, 8, 0));
    Word port = args[3];
    assert(port);
    args[4] = 0;
    Word socket = ok(hirsel_core_host_io(ctx, 246, 2, args, 7, 0));
    unsigned sets = calls, dials = connects;
    static const Word changed[][2] = {{5, 0}, {5, 3}, {6, 4096}, {6, 4096UL << 32}, {7, 9}, {7, 9UL << 32}, {8, 1}};
    for (unsigned i = 0; i < sizeof(changed) / sizeof(*changed); i++) {
        Word tried[14] = {0, 0, loopback, 0, 0, 1};
        tried[changed[i][0]] = changed[i][1];
        recorded(ctx, 2, 245, 0, tried);
        recorded(ctx, 2, 246, 8, tried);
        tried[3] = port;
        recorded(ctx, 2, 246, 7, tried);
    }
    Word out[14] = {0};
    recorded(ctx, socket, 246, 0, out);
    recorded(ctx, socket, 246, 1, out);
    recorded(ctx, socket, 246, 3, out);
    Word invalid[14] = {0, 0, loopback, 0, 0, 5};
    Outcome r = hirsel_core_host_io(ctx, 246, 2, invalid, 8, 0);
    assert(!r.status && r.error == 0x1600000008);
    assert(calls == sets && connects == dials);
    hirsel_core_socket_drop(ctx, socket);
    hirsel_core_socket_drop(ctx, listener);
    *slot = own;
}

static void refusals(Word ctx) {
    Word args[10] = {0, 0, loopback, 0, 128, 1};
    unsigned before = calls;
    for (unsigned mode = 1; mode <= UINT8_MAX; ++mode)
        refuse(ctx, 2, args, mode, 1);
    Word invalid[] = {0, 1, 3, UINT64_MAX};
    for (unsigned i = 0; i < sizeof invalid / sizeof *invalid; ++i)
        refuse(ctx, invalid[i], args, 0, 1);
    args[2]++;
    refuse(ctx, 2, args, 0, 1);
    args[2] = loopback;
    args[5] = 9;
    refuse(ctx, 2, args, 0, unsupported);
    args[5] = 5;
    refuse(ctx, 2, args, 0, 0x1600000008);
    args[5] = 1;
    args[8] = 1;
    refuse(ctx, 2, args, 0, 13);
    Word rules[30] = {[1]=1, [3]=127, [6]=1, [11]=32, [12]=1, [13]=65535, [15]=5};
    Buffer empty_exclusions = {0};
    rules[14] = (Word)&empty_exclusions;
    Buffer scope = {rules, 2, 2};
    Word child = ok(hirsel_core_host_io(ctx, 24, 2, &scope, 0, 0));
    args[8] = 0;
    args[7] = 16384UL << 32;
    refuse(ctx, child, args, 0, 1);
    assert(before == calls);
    args[7] = 0;
    hirsel_core_socket_drop(ctx, ok(hirsel_core_host_io(ctx, 245, child, args, 0, 0)));
    memcpy(args, tuned, sizeof(args));
    int errors[] = {EINVAL, EOPNOTSUPP, ENOPROTOOPT};
    for (unsigned i = 0; i < 3; i++) {
        inject = errors[i];
        refuse(ctx, 2, args, 0, unsupported);
        assert(!inject);
        closed(observed);
    }
}

static uint8_t provider(Word ctx, Word *out, Word *input) {
    Word port = *input;
    Outcome first = hirsel_core_port_next(ctx, port, 0);
    assert(first.written == 1);
    Word call = ok(first);
    assert(ok(hirsel_core_call_word(ctx, call, 0, 0)) == 32);
    for (Word i = 0; i < 10; i++) {
        Word expected = tuned[i] | (i == 8 ? 25 : 0);
        assert(ok(hirsel_core_call_word(ctx, call, i + 1, 0)) == expected);
    }
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 10, 81, 0, 0, loopback, 6060, 0, 0)));
    call = ok(hirsel_core_port_next(ctx, port, 0));
    assert(ok(hirsel_core_call_word(ctx, call, 0, 0)) == 8);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 0, 0, 0, 0, 0, 0, 0, 0)));
    *out = 1;
    return 0;
}

static Word serve(Word ctx, Word *port) {
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 0, 65536, port, provider, (Layout){word,word}, 0);
    assert(!task.status && task.task);
    return task.task;
}

static void served(Word ctx, Word port, Word task) {
    Word args[10], done = 0;
    memcpy(args, tuned, sizeof(args));
    args[8] |= 25;
    unsigned before = calls;
    // A served Net needs no tape entry, so its tuned listener stays reachable.
    Word *slot = provider_slot(ctx), own = *slot, tape[6] = {0};
    *slot = (Word)tape;
    Word listener = ok(hirsel_core_host_io(ctx, 245, port, args, 0, 0));
    *slot = own;
    assert(listener && args[3] == 6060 && calls == before);
    hirsel_core_socket_drop(ctx, listener);
    Join joined = hirsel_core_join(ctx, task, &done, 0);
    assert(!joined.status && !joined.kind && done);
}

typedef struct {
    Word ctx, fd, ticket[10];
    sem_t armed;
    atomic_bool done;
} Watch;

static void *arm(void *arg) {
    Watch *w = arg;
    assert(!sched_setscheduler(0, SCHED_IDLE, &(struct sched_param){0}));
    assert(!hirsel_core_io_watch(w->ctx, w->ticket, w->fd, 1, 0, 0));
    assert(!sem_post(&w->armed));
    while (!atomic_load(&w->done)) {}
    return NULL;
}

static void rebind(Word ctx) {
    Word snapshot[6];
    assert(!hirsel_core_direct_reactor(ctx, 0, snapshot));
    Address a = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 4, 0);
    assert(!a.status && !a.error && a.port);
    Watch w = {.ctx = ctx, .fd = observed};
    assert(!sem_init(&w.armed, 0, 0));
    cpu_set_t saved, one;
    assert(!sched_getaffinity(0, sizeof saved, &saved));
    CPU_ZERO(&one);
    CPU_SET(sched_getcpu(), &one);
    assert(!sched_setaffinity(0, sizeof one, &one));
    pthread_t thread;
    assert(!pthread_create(&thread, NULL, arm, &w));
    // The idle armer loses its only CPU when it wakes the closer.
    assert(!sem_wait(&w.armed));
    assert(w.ticket[4]);
    hirsel_core_io_unwatch(ctx, w.ticket);
    hirsel_core_socket_drop(ctx, a.value);
    Address b = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, a.port, 4, 0);
    atomic_store(&w.done, true);
    assert(!sched_setaffinity(0, sizeof saved, &saved));
    assert(!pthread_join(thread, NULL) && !sem_destroy(&w.armed));
    assert(!b.status && !b.error && b.port == a.port);
    hirsel_core_socket_drop(ctx, b.value);
    printf("Immediate listener rebind on backend %lu passed\n", snapshot[0]);
}

static uint8_t ring_rebind(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word rc = hirsel_core_direct_reactor(ctx, 1, NULL);
    if (rc) fprintf(stderr, "io_uring reactor error=%ld\n", (long)rc);
    // Every ring of this user counts against one RLIMIT_MEMLOCK, so another process can use it up.
    struct rlimit locked;
    assert(!getrlimit(RLIMIT_MEMLOCK, &locked));
    if (rc == (Word)-ENOSYS || rc == (Word)-EPERM || rc == (Word)-EOPNOTSUPP
        || (rc == (Word)-ENOMEM && locked.rlim_cur != RLIM_INFINITY)) {
        puts("io_uring is unavailable; its listener rebind was not checked");
        return 0;
    }
    assert(!rc);
    rebind(ctx);
    return 0;
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    refusals(ctx);
    live(ctx);
    accept_faulted(ctx);
    recording(ctx);
    Word port = ok(hirsel_core_provide_net(ctx, 4096, 0));
    Address live_listener = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 4, 0);
    assert(!live_listener.status && !live_listener.error && live_listener.port);
    delayed_port = live_listener.port;
    Word task = serve(ctx, &port);
    Address peer = hirsel_core_host_accept(ctx, live_listener.value, 0, 0, 0, 0);
    assert(!peer.status && !peer.error && peer.value && !delayed_port && polls);
    assert(!pthread_join(dialer, 0));
    hirsel_core_socket_drop(ctx, peer.value);
    served(ctx, port, task);
    // Neither an open listener nor a reactor that once had a waiter is live work.
    Outcome idle = hirsel_core_port_next(ctx, port, 0);
    assert(!ok(idle) && !idle.written);
    hirsel_core_socket_drop(ctx, live_listener.value);
    rebind(ctx);
    return 0;
}

// The parent's socket is at descriptor 3 in a forked child, as a launcher passes it.
static int inherited;

static uint8_t adopted(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    assert(!getenv("LISTEN_PID") && !getenv("LISTEN_FDS"));
    assert(!getenv("LISTEN_FDNAMES") && !getenv("LISTEN_PIDFDID"));
    assert(fcntl(3, F_GETFD) == FD_CLOEXEC);
    Word port = ok(hirsel_core_provide_net(ctx, 4096, 0));
    served(ctx, port, serve(ctx, &port));

    Word other = inherited == 65535 ? 65534 : inherited + 1;
    Word rules[30] = {[1]=1, [3]=127, [6]=1, [11]=32, [12]=other, [13]=other, [15]=5};
    Buffer empty_exclusions = {0};
    rules[14] = (Word)&empty_exclusions;
    Buffer scope = {rules, 2, 2};
    Word child = ok(hirsel_core_host_io(ctx, 24, 2, &scope, 0, 0));
    Word args[10] = {0, 0, loopback, other, 128, 1};
    refuse(ctx, child, args, 0, 1);
    args[3] = 0;
    // Activation must preserve the parent's smaller buffer and report both sizes.
    Word actual = get(3, SOL_SOCKET, SO_RCVBUF);
    args[6] = 1 << 28;
    assert(actual < args[6]);
    args[7] = 16384UL << 32;
    unsigned before = calls;
    Word listener = ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0));
    assert(listener && args[2] == loopback && args[3] == (Word)inherited && calls == before);
    Word options[6] = {0};
    ok(hirsel_core_host_io(ctx, 246, listener, options, 10, 0));
    assert(options[1] == (args[6] | (actual << 32)));
    assert(get(3, SOL_SOCKET, SO_RCVBUF) == (int)actual);
    struct tcp_info info;
    socklen_t len = sizeof(info);
    // QEMU user emulation returns only the first word, without the backlog.
    assert(!getsockopt(3, IPPROTO_TCP, TCP_INFO, &info, &len));
    assert(len == sizeof(int) || info.tcpi_sacked == 7);
    Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    char byte;
    assert(!peer.status && !peer.error && observed != 3);
    assert(get(observed, IPPROTO_TCP, TCP_NOTSENT_LOWAT) == 16384);
    assert(recv(observed, &byte, 1, 0) == 1 && byte == 'q');
    hirsel_core_socket_drop(ctx, peer.value);

    Address second = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 4, 0);
    assert(!second.status && !second.error && second.port && second.port != inherited);
    hirsel_core_socket_drop(ctx, second.value);
    hirsel_core_socket_drop(ctx, listener);
    closed(3);
    return 0;
}

static uint8_t ignored(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Address own = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 4, 0);
    assert(!own.status && !own.error && own.port && own.port != inherited);
    hirsel_core_socket_drop(ctx, own.value);
    assert(!fcntl(3, F_GETFD) && get(3, SOL_SOCKET, SO_ACCEPTCONN) == 1);
    return 0;
}

static uint8_t dual_stack(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word args[10] = {1, 0, 1, 0, 4, 1};
    refuse(ctx, 2, args, 0, 1);
    refuse(ctx, 2, args, 0, 1);
    return 0;
}

static uint8_t started(Word ctx, Word cfg, Word out) {
    (void)ctx;
    (void)cfg;
    (void)out;
    abort();
}

static void activate(int fd, const char *pid, const char *count,
                     uint8_t (*entry)(Word, Word, Word), uint8_t status) {
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        char self[16];
        snprintf(self, sizeof(self), "%d", getpid());
        assert(dup2(fd, 3) == 3 && !fcntl(3, F_SETFD, 0));
        assert(!setenv("LISTEN_FDNAMES", "web", 1) && !setenv("LISTEN_PIDFDID", "1", 1));
        assert(!pid || !setenv("LISTEN_PID", *pid ? pid : self, 1));
        assert(!count || !setenv("LISTEN_FDS", count, 1));
        Word grant[] = {1, 0};
        Word rule[22] = {1, 0, loopback, 32 | (1UL << 16) | (65535UL << 32),
                         [11]=257, [14]=(1UL << 16) | (65535UL << 32)};
        Word input[40] = {4194304, [5]=2, [7]=(Word)grant, [8]=1, [9]=(Word)rule, [10]=2};
        _exit(hirsel_core_os_run(input, 0, entry) == status ? 0 : 1);
    }
    int end;
    assert(waitpid(child, &end, 0) == child && WIFEXITED(end) && !WEXITSTATUS(end));
}

static int bound(int type) {
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(loopback)};
    int fd = socket(AF_INET, type, 0);
    assert(fd > 3 && !bind(fd, (struct sockaddr *)&addr, sizeof(addr)));
    return fd;
}

static void activation(void) {
    int hold = open("/dev/null", O_RDONLY), web = bound(SOCK_STREAM);
    assert(!listen(web, 7));
    inherited = local_port(web);
    int queued = dial(inherited);
    assert(send(queued, "q", 1, 0) == 1);
    activate(web, "", "1", adopted, 0);
    close(queued);
    int late = dial(inherited), peer = accept(web, 0, 0);
    assert(peer >= 0 && !close(peer) && !close(late));

    char parent[16];
    snprintf(parent, sizeof(parent), "%d", getpid());
    activate(web, parent, "1", ignored, 0);
    activate(web, 0, 0, ignored, 0);
    activate(web, "1x", "1", started, 103);
    activate(web, "", 0, started, 103);
    activate(web, "", "1x", started, 103);
    activate(web, "", "2", started, 103);

    int idle = bound(SOCK_STREAM), datagram = bound(SOCK_DGRAM);
    int local = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un name = {.sun_family=AF_UNIX};
    assert(!bind(local, (struct sockaddr *)&name, sizeof(sa_family_t)) && !listen(local, 1));
    activate(idle, "", "1", started, 103);
    activate(datagram, "", "1", started, 103);
    activate(local, "", "1", started, 103);

    struct sockaddr_in6 any = {.sin6_family=AF_INET6};
    int six = socket(AF_INET6, SOCK_STREAM, 0), off = 0;
    if (six >= 0 && !setsockopt(six, IPPROTO_IPV6, IPV6_V6ONLY, &off, sizeof(off))
        && !bind(six, (struct sockaddr *)&any, sizeof(any))) {
        assert(!listen(six, 1));
        activate(six, "", "1", dual_stack, 0);
    } else puts("IPv6 is unavailable; the dual-stack listener was not checked");
    int all[] = {hold, web, idle, datagram, local, six};
    for (unsigned i = 0; i < sizeof(all) / sizeof(*all); i++) close(all[i]);
    puts("Inherited listener passed");
}

#define SETTINGS "/tmp/hirsel-listen-with.hdata"
#define SET "--hirsel-set=host."
static const Word sized[10] = {0, 0, loopback, 0, 128, 1, 8192 | (16384UL << 32)};
static Word *launched;

// The allowance holds one listener and one peer of these sizes.
static uint8_t funds_two(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word args[10];
    memcpy(args, sized, sizeof(args));
    Word listener = ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0));
    int first = dial(args[3]);
    Address held = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!held.status && !held.error && held.port == local_port(first));
    int next = dial(args[3]);
    unsigned before = accepts;
    Address refused = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!refused.status && refused.error == 13 && !refused.value && accepts == before);
    char byte;
    assert(recv(next, &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    hirsel_core_socket_drop(ctx, held.value);
    for (unsigned i = 0; i < 3; i++) {
        accept_error = i ? EMFILE : ECONNABORTED;
        accept_faults = 1;
        Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
        assert(!accept_faults && !peer.status);
        if (i) {
            assert(peer.error == 13);
            continue;
        }
        assert(!peer.error && peer.port == local_port(next));
        hirsel_core_socket_drop(ctx, peer.value);
        close(next);
        next = dial(args[3]);
    }
    held = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!held.status && !held.error && held.port == local_port(next));
    hirsel_core_socket_drop(ctx, held.value);
    hirsel_core_socket_drop(ctx, listener);
    close(first);
    close(next);
    return 0;
}

static uint8_t defaults_only(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word args[10] = {0, 0, loopback, 0, 128, 1};
    Word listener = ok(hirsel_core_host_io(ctx, 245, 2, args, 0, 0));
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0, 0, loopback, args[3], 0, 0, 0, 0));
    Address peer = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0);
    assert(!peer.status && !peer.error && peer.value);
    memcpy(args, sized, sizeof(args));
    assert(hirsel_core_host_io(ctx, 245, 2, args, 0, 0).error == 13);
    hirsel_core_socket_drop(ctx, peer.value);
    hirsel_core_socket_drop(ctx, socket);
    hirsel_core_socket_drop(ctx, listener);
    return 0;
}

static uint8_t disabled(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Address plain = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 128, 0);
    assert(!plain.status && plain.error == 13);
    assert(hirsel_core_host_connect(ctx, 2, 0, 0, loopback, 1, 0, 0, 0, 0).error == 13);
    return 0;
}

static void allowed(const char *document, const char *setting,
                    uint8_t (*entry)(Word, Word, Word), uint8_t status) {
    if (document) {
        FILE *file = fopen(SETTINGS, "w");
        assert(file && fputs(document, file) >= 0 && !fclose(file));
        assert(!setenv("HIRSEL_NETWORK_SETTINGS", SETTINGS, 1));
    }
    Word view[] = {(Word)setting, setting ? strlen(setting) : 0};
    launched[1] = (Word)view;
    launched[2] = setting != 0;
    assert(hirsel_core_os_run(launched, 0, entry) == status);
    launched[1] = launched[2] = 0;
    if (document) assert(!unlink(SETTINGS) && !unsetenv("HIRSEL_NETWORK_SETTINGS"));
}

static void allowances(void) {
#define DOCUMENT(udp, tcp) "host_v1.Network(udp: Some(UdpSettings(kernel_bytes: Some(" udp \
    "))), tcp: Some(TcpSettings(kernel_bytes: Some(" tcp "))))"
    allowed(0, SET "tcp.kernel_bytes=49152", funds_two, 0);
    allowed(0, SET "tcp.kernel_bytes=1", defaults_only, 0);
    allowed(0, SET "tcp.kernel_bytes=0", disabled, 0);
    allowed(DOCUMENT("0", "49_152"), 0, funds_two, 0);
    allowed(DOCUMENT("1", "0"), 0, disabled, 0);
    allowed(DOCUMENT("1", "65536"), SET "tcp.kernel_bytes=49152", funds_two, 0);
    allowed(DOCUMENT("65536", "49152"), SET "tcp.kernel_bytes=49153", started, 103);
    allowed(DOCUMENT("1", "0"), SET "udp.kernel_bytes=2", started, 103);
    allowed(DOCUMENT("1", "9223372036854775808"), 0, started, 103);
    allowed(DOCUMENT("1", "18446744073709551617"), 0, started, 103);
    allowed("host_v1.Network(tcp: Some(TcpSettings(", 0, started, 103);
    puts("Socket allowances passed");
}

int main(void) {
    activation();
    Word grant[] = {1,0}, rule[22] = {1,0,loopback,32 | (1UL<<16) | (65535UL<<32)};
    memcpy(rule + 11, rule, 88);
    rule[11] = 0;
    Word input[40] = {4194304, [5]=2, [7]=(Word)grant, [8]=1, [9]=(Word)rule, [10]=2};
    assert(!hirsel_core_os_run(input, 0, exercise));
    launched = input;
    allowances();
    assert(!hirsel_core_os_run(input, 0, ring_rebind));
    puts("Direct listen_with live and served options passed");
}
