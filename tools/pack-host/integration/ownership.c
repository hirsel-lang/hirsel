#define _GNU_SOURCE
#include "native.h"
#include "pack_exec.h"
#include <assert.h>
#include <errno.h>
#include <netinet/in.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

extern uint64_t hirsel_core_secret_share(HirselCoreContext *, uint64_t);
extern void hirsel_core_secret_drop(HirselCoreContext *, uint64_t);
static int listeners[2];
static uint16_t tcp_port;

// NET-7: TCP halves become their socket again. A Unix stream's halves come back unchanged.
static uint8_t rejoin(HirselCoreContext *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *result) {
    assert(config->grants_len == 1 && !result->kind);
    uint64_t net = config->grants[0];
    HirselCoreBuffer label = {(uint8_t *)"peer", 4, 4}, path = {(uint8_t *)"peer.sock", 9, 9};
    for (int tcp = 0; tcp < 2; tcp++) {
        HirselCoreHostOutcome s = tcp
            ? hirsel_core_host_connect(ctx, net, 0, 0, INADDR_LOOPBACK, tcp_port, 0, 0, 0, 0)
            : hirsel_core_host_connect_unix(ctx, net, &label, &path, 0, 0, 0, 0);
        assert(!s.error.tag && !s.status);
        int peer = accept4(listeners[tcp], NULL, NULL, SOCK_CLOEXEC);
        assert(peer >= 0);
        HirselCoreHostOutcome halves = hirsel_core_net_split(ctx, s.value, 0);
        assert(!halves.error.tag);
        HirselCoreHostOutcome joined = hirsel_core_net_join(ctx, halves.value, halves.written, 0);
        if (tcp) {
            assert(!joined.error.tag && joined.value == s.value);
            halves = hirsel_core_net_split(ctx, joined.value, 0);
            assert(!halves.error.tag);
        } else {
            assert(joined.error.tag == 1);
            assert(joined.value == halves.value && joined.written == halves.written);
        }
        uint8_t sent = '>', got = 0;
        HirselCoreBuffer out = {&sent, 1, 1}, none = {0}, in = {&got, 0, 1};
        assert(hirsel_core_host_send_pair(ctx, halves.written, &out, &none, 0, 0, 0, 0).written == 1);
        assert(read(peer, &got, 1) == 1 && got == '>');
        assert(write(peer, "<", 1) == 1);
        assert(hirsel_core_host_recv_bounded(ctx, halves.value, &in, 1, 0, 0, 0, 0).written == 1 && got == '<');
        hirsel_core_socket_drop(ctx, halves.value);
        hirsel_core_socket_drop(ctx, halves.written);
        assert(read(peer, &got, 1) == 0 && !close(peer));
    }
    return 0;
}

// An unread item closes its socket and gives up one of the two holds on its Secret.
static uint8_t unread(HirselCoreContext *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *result) {
    assert(config->grants_len == 1 && !result->kind);
    uint8_t raw[] = {1, 2, 3, 4}, got;
    HirselCoreBuffer bytes = {raw, 4, 0}, policy = {(uint8_t *)"mac", 3, 0};
    uint64_t socket = hirsel_core_host_connect(ctx, config->grants[0], 0, 0, INADDR_LOOPBACK, tcp_port, 0, 0, 0, 0).value;
    uint64_t key = hirsel_core_secret_seal(ctx, &bytes, &policy, 0).value;
    int peer = accept4(listeners[1], NULL, NULL, SOCK_CLOEXEC);
    assert(socket && key && peer >= 0 && hirsel_core_secret_share(ctx, key) == key);
    const uint64_t rows[] = {0, 4, 0, 0, 8, 5, 0, 0}, cross[] = {16, (uintptr_t)rows, 2};
    uint64_t item[] = {socket, key};
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 16, 0);
    assert(c.sender && c.receiver && !c.status);
    HirselCoreConnSend sent = hirsel_core_conn_send(ctx, c.sender, item, 0, false);
    assert(!sent.kind && !sent.status);
    assert(recv(peer, &got, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    assert(recv(peer, &got, 1, MSG_DONTWAIT) == 0 && !close(peer));
    int holds = 0;
    for (; hirsel_core_secret_share(ctx, key); holds++) {
        hirsel_core_secret_drop(ctx, key);
        hirsel_core_secret_drop(ctx, key);
    }
    assert(holds == 1);
    return 0;
}

static void joins(void) {
    struct sockaddr_un local = {.sun_family = AF_UNIX, .sun_path = "peer.sock"};
    struct sockaddr_in loopback = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t size = sizeof loopback;
    listeners[0] = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    listeners[1] = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    assert(!bind(listeners[0], (void *)&local, sizeof local) && !listen(listeners[0], 1));
    assert(!bind(listeners[1], (void *)&loopback, size) && !listen(listeners[1], 1));
    assert(!getsockname(listeners[1], (void *)&loopback, &size));
    tcp_port = ntohs(loopback.sin_port);
    const HirselCoreNetRule rules[] = {
        {.ip = {.kind = HIRSEL_CORE_NET_CONNECT, .lo = INADDR_LOOPBACK, .bits = 32, .first = tcp_port, .last = tcp_port}},
        {.unix_rule = {.kind = HIRSEL_CORE_NET_UNIX, .label_len = 4, .text = (const uint8_t *)"peerpeer.sock", .text_len = 13}},
        {.unix_rule = {.kind = HIRSEL_CORE_NET_UNIX_ROOT, .label_len = 4, .text = (const uint8_t *)"peer.", .text_len = 5}},
    };
    const HirselCoreEntryRequirement net = {.kind = 1};
    const HirselCoreOsConfig launch = {.root_limit = 8 << 20, .grant_mask = 1 << 1,
        .parameters = &net, .parameters_len = 1,
        .net_rules = rules, .net_rules_len = sizeof rules / sizeof *rules};
    assert(!hirsel_core_os_run(&launch, NULL, rejoin));
    assert(!hirsel_core_os_run(&launch, NULL, unread));
    assert(!close(listeners[0]) && !close(listeners[1]) && !unlink("peer.sock"));
    puts("TCP halves rejoined, and a Unix stream's halves stayed apart and still carried bytes both ways");
}

// A provider ends with the limit that paid for it while one client's call is held
// and another's is pending. Neither client may touch the cell's memory again.
static uint64_t ended_port;

static uint8_t nothing(HirselCoreContext *ctx, void *result, void *input) {
    (void)ctx, (void)result, (void)input;
    return 0;
}

static uint8_t client(HirselCoreContext *ctx, void *result, void *input) {
    (void)input;
    HirselCoreBuffer path = {(uint8_t *)"a", 1, 0};
    HirselCoreHostOutcome got = hirsel_core_host_op(ctx, 8, ended_port, &path, 0, 0);
    *(uint64_t *)result = got.error.tag;
    return got.status;
}

static HirselCoreTask *task(HirselCoreContext *ctx, HirselCoreTaskBody body) {
    uint64_t input = 0;
    const HirselCoreTaskLayout layout = {.input = {.bytes = 8, .alignment = 8}, .result = {.bytes = 8, .alignment = 8, .logical = 8}};
    HirselCoreSpawn made = hirsel_core_spawn(ctx, 0, 1 << 16, &input, body, layout, 0);
    assert(made.task && !made.status);
    return made.task;
}

static uint8_t ended(HirselCoreContext *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *result) {
    (void)config;
    assert(!result->kind);
    uint64_t answer = 0;
    HirselCoreTask *held = task(ctx, client), *pending = task(ctx, client);
    assert(hirsel_core_limit_enter(ctx, 1 << 20).pointer);
    HirselCoreHostOutcome port = hirsel_core_provide_dir(ctx, 0, 0);
    ended_port = port.value;
    assert(!hirsel_core_join(ctx, task(ctx, nothing), &answer, 0).kind);
    assert(hirsel_core_port_next(ctx, port.written, 0).written == 1);
    hirsel_core_limit_exit(ctx);
    for (int i = 0; i < 64; i++) {
        void *reused = hirsel_core_alloc(ctx, NULL, 136, 8, 448, false, 0).pointer;
        assert(reused);
        memset(reused, 0xff, 136);
    }
    hirsel_core_cancel(ctx, held);
    HirselCoreJoin stopped = hirsel_core_join(ctx, held, &answer, 0);
    assert(stopped.kind == 2);
    hirsel_core_causes_drop(stopped.causes);
    assert(!hirsel_core_join(ctx, pending, &answer, 0).kind && answer == 4);
    return 0;
}

static void ends(void) {
    const HirselCoreOsConfig launch = {.root_limit = 8 << 20};
    assert(!hirsel_core_os_run(&launch, NULL, ended));
    puts("a provider that ended under two waiting clients refused one and let the other be cancelled");
}

int main(void) {
    joins();
    ends();
}
