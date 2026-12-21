#include "tls_api.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <unistd.h>

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Word __real_hirsel_core_host_setsockopt(Word, Word, Word, Word, Word);
extern Outcome __real_hirsel_core_poll_port(Word, Word, Word);

static const Word unsupported = 0x4000000200000008;
static const Word loopback = 0x7f000001;
static const Word tuned[10] = {0, 0, 0x7f000001, 0, 128, 7, 8192 | (16384UL << 32),
    5000 | (16384UL << 32), 60UL << 32, 7 | (3UL << 32)};
static int observed = -1, inject;
static unsigned calls;

Word __wrap_hirsel_core_host_setsockopt(Word fd, Word level, Word opt, Word value, Word size) {
    observed = (int)fd;
    calls++;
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

static void refusals(Word ctx) {
    Word args[10] = {0, 0, loopback, 0, 128, 1};
    unsigned before = calls;
    refuse(ctx, 2, args, 1, 1);
    refuse(ctx, 0, args, 0, 1);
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
    assert(first.written == 1 && polls);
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

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    refusals(ctx);
    live(ctx);
    Word port = ok(hirsel_core_provide_net(ctx, 4096, 0)), args[10], done = 0;
    Address live_listener = hirsel_core_host_listen(ctx, 2, 0, 0, loopback, 0, 4, 0);
    assert(!live_listener.status && !live_listener.error && live_listener.port);
    delayed_port = live_listener.port;
    Value word = {8, 8, 8, 0};
    Spawn task = hirsel_core_spawn(ctx, 0, 65536, &port, provider, (Layout){word,word}, 0);
    assert(!task.status && task.task);
    Address peer = hirsel_core_host_accept(ctx, live_listener.value, 0, 0, 0, 0);
    assert(!peer.status && !peer.error && peer.value && !delayed_port);
    assert(!pthread_join(dialer, 0));
    hirsel_core_socket_drop(ctx, peer.value);
    memcpy(args, tuned, sizeof(args));
    args[8] |= 25;
    unsigned before = calls;
    Word listener = ok(hirsel_core_host_io(ctx, 245, port, args, 0, 0));
    assert(listener && args[3] == 6060 && calls == before);
    hirsel_core_socket_drop(ctx, listener);
    Join joined = hirsel_core_join(ctx, task.task, &done, 0);
    assert(!joined.status && !joined.kind && done);
    // Neither an open listener nor a reactor that once had a waiter is live work.
    Outcome idle = hirsel_core_port_next(ctx, port, 0);
    assert(!ok(idle) && !idle.written);
    hirsel_core_socket_drop(ctx, live_listener.value);
    return 0;
}

int main(void) {
    Word grant[] = {1,0}, rule[11] = {1,0,loopback,32 | (1UL<<16) | (65535UL<<32)};
    Word input[40] = {4194304, [5]=2, [7]=(Word)grant, [8]=1, [9]=(Word)rule, [10]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct listen_with live and served options passed");
}
