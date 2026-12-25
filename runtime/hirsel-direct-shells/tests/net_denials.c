#define _GNU_SOURCE
#include "tls_api.h"
#include <arpa/inet.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <linux/rtnetlink.h>
#include <stdbool.h>
#include <sys/socket.h>
#include <unistd.h>

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_udp_bind(Word, Word, uint8_t, Word, Word, uint16_t, Word *, Word);
extern Outcome hirsel_core_host_udp_open(Word, Word, bool, Word *, Word);
extern Outcome hirsel_core_host_udp_send(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_narrow_begin(Word, Word, Word);
extern Outcome hirsel_core_net_narrow_end(Word, Word, Word);

typedef struct { Outcome outcome; Word input, output, err; } Process;
extern Outcome hirsel_core_provide_exec(Word, Word, Word);
extern Process hirsel_core_exec_spawn(Word, Word, Buffer *, Buffer *, Buffer *, Buffer *, Buffer *,
                                     uint8_t, uint16_t, uint16_t, Word);

static const Word own = 0xc01fc401, loopback = 0x7f000001;
static unsigned snapshots;
static Word mine = own;
static struct ifaddrs local;
static struct sockaddr_in ip;

int __wrap_getifaddrs(struct ifaddrs **head) {
    ++snapshots;
    ip.sin_family = AF_INET;
    ip.sin_addr.s_addr = htonl(mine);
    local.ifa_addr = (struct sockaddr *)&ip;
    *head = &local;
    return 0;
}

void __wrap_freeifaddrs(struct ifaddrs *head) { assert(head == &local); }

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static void denied(Outcome r) {
    assert(!r.status && r.error == 1 && !r.value && !r.written);
}

static void check(Word ctx, Word net, Word *expected) {
    Word words[11];
    memset(words, 0xa5, sizeof words);
    Outcome r = hirsel_core_host_io(ctx, 241, net, words + 1, 0, 0);
    assert(!ok(r) && !r.written && !r.kind);
    assert(!memcmp(words + 1, expected, 9 * sizeof(Word)));
    assert(words[0] == UINT64_C(0xa5a5a5a5a5a5a5a5) && words[10] == words[0]);
}

static Word narrow(Word ctx, Word net) {
    Word rule[15] = {[12]=7000, [13]=7000, [14]=1};
    Buffer rules = {rule, 1, 1};
    return ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
}

static void connect_denied(Word ctx, Word net, Word host, uint16_t port) {
    denied(hirsel_core_host_connect(ctx, net, 0, 0, host, port, 0, 0, 0, 0));
}

static void live(Word ctx) {
    Word n = narrow(ctx, narrow(ctx, 2));
    Word none[9] = {0}, out[9] = {99};
    check(ctx, n, none);
    denied(hirsel_core_host_io(ctx, 241, n, out, 1, 0));
    denied(hirsel_core_host_io(ctx, 241, 10, out, 0, 0));
    denied(hirsel_core_host_io(ctx, 241, UINT64_MAX, out, 0, 0));
    denied(hirsel_core_host_io(ctx, 241, n, NULL, 0, 0));
    assert(!memcmp(out, (Word[9]){99}, sizeof out));
    Word probe[] = {0, 0, own, 7000};
    assert(ok(hirsel_core_host_io(ctx, 243, n, probe, 0, 0)) == 1);
    probe[2] = loopback;
    assert(!ok(hirsel_core_host_io(ctx, 243, n, probe, 0, 0)));
    probe[3] = 443;
    assert(!ok(hirsel_core_host_io(ctx, 243, n, probe, 0, 0)));
    check(ctx, 2, none);
    assert(!snapshots);
    connect_denied(ctx, n, loopback, 7000);
    check(ctx, 2, (Word[9]){1});
    assert(!snapshots);
    connect_denied(ctx, n, own, 7000);
    check(ctx, n, (Word[9]){1,1});
    assert(snapshots == 1);
    connect_denied(ctx, n, loopback, 443);
    check(ctx, 2, (Word[9]){1,1,1,1,0,0,0,loopback,443});
    Word hi = 0x20010db8abcdefff, lo = 0x8796543210fedcba;
    Address a = hirsel_core_host_listen(ctx, 2, 1, hi, lo, 5000, 4, 0);
    assert(!a.status && a.error == 1);
    check(ctx, n, (Word[9]){1,1,2,1,1,1,hi,lo,5000});
    Word opts[4] = {4UL | (1536UL << 32)};
    a = hirsel_core_host_udp_bind(ctx, n, 0, 0, loopback, 8000, opts, 0);
    assert(!a.status && a.error == 1);
    check(ctx, 2, (Word[9]){1,1,3,1,2,0,0,loopback,8000});
    Word socket = ok(hirsel_core_host_udp_open(ctx, n, false, opts, 0));
    uint8_t tx[2][48] = {{[16]=1,[26]=192,[28]=2,[29]=7,[42]=0xbb,[43]=1},
                         {[16]=1,[26]=127,[29]=1,[42]=80}};
    Buffer bytes = {"x",1,1}, packets = {tx,2,2};
    denied(hirsel_core_host_udp_send(ctx, socket, &bytes, &packets, 0, 0, 0, 0));
    hirsel_core_socket_drop(ctx, socket);
    check(ctx, n, (Word[9]){1,1,4,1,3,0,0,0xc0000207,443});
    connect_denied(ctx, n, loopback, 7000);
    Word builder = ok(hirsel_core_net_narrow_begin(ctx, n, 0));
    denied(hirsel_core_host_io(ctx, 241, builder, out, 0, 0));
    Word child = ok(hirsel_core_net_narrow_end(ctx, builder, 0));
    check(ctx, child, (Word[9]){2,1,4,1,3,0,0,0xc0000207,443});
}

// The run keeps one table of the host's addresses until its source reports a change. The
// test puts its own socket in the source's place, because only root can change an address.
static void followed(Word ctx) {
    Word n = narrow(ctx, 2), was[9], now[9];
    ok(hirsel_core_host_io(ctx, 241, 2, was, 0, 0));
    unsigned before = snapshots;
    for (unsigned i = 0; i < 100; ++i) connect_denied(ctx, n, own, 7000);
    // Another process can change an address meanwhile.
    assert(snapshots - before < 50);
    int source = -1, ends[2];
    for (int fd = 3; fd < 1024 && source < 0; ++fd) {
        struct sockaddr_nl addr = {0};
        socklen_t size = sizeof addr;
        if (!getsockname(fd, (void *)&addr, &size) && addr.nl_family == AF_NETLINK &&
            addr.nl_groups == (RTMGRP_IPV4_IFADDR | RTMGRP_IPV6_IFADDR)) source = fd;
    }
    assert(source >= 0 && !socketpair(AF_UNIX, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0, ends));
    assert(dup3(ends[0], source, O_CLOEXEC) == source && !close(ends[0]));
    connect_denied(ctx, n, own, 7000);
    before = snapshots;
    mine = own + 1;
    for (unsigned i = 0; i < 3; ++i) assert(send(ends[1], "change", 6, 0) == 6);
    for (unsigned i = 0; i < 2; ++i) connect_denied(ctx, n, mine, 7000);
    assert(snapshots == before + 1);
    // A source that fails leaves no address known to be remote.
    int null = open("/dev/null", O_RDONLY | O_CLOEXEC);
    assert(null >= 0 && dup3(null, source, O_CLOEXEC) == source && !close(null) && !close(ends[1]));
    connect_denied(ctx, n, own + 2, 7000);
    ok(hirsel_core_host_io(ctx, 241, 2, now, 0, 0));
    assert(now[1] == was[1] + 104 && now[0] == was[0]);
}

static uint8_t server(Word ctx, Word *result, Word *port) {
    for (unsigned i = 0; i < 2; ++i) {
        Word call = ok(hirsel_core_port_next(ctx, *port, 0));
        Word expected[] = {0, 0, 0, own, 7000, 1-i};
        for (Word j = 0; j < 6; ++j)
            assert(ok(hirsel_core_call_word(ctx, call, j, 0)) == expected[j]);
        assert(!ok(hirsel_core_port_reply(ctx, *port, call, 1, 1, 0, 0, 0, 0, 0, 0)));
    }
    *result = 2;
    return 0;
}

// Both kinds of narrowed grant are on one list, and neither may be read as the other.
static void crossed(Word ctx, Word net) {
    Buffer sh = {"sh", 2, 2}, none = {0};
    Word programs[3] = {0, (Word)&sh}, rule[15] = {[12]=7000, [13]=7000, [14]=1};
    Buffer rules = {rule, 1, 1};
    Word exec = ok(hirsel_core_host_io(ctx, 75, ok(hirsel_core_provide_exec(ctx, 0, 0)), programs, 0, 0));
    assert(ok(hirsel_core_host_io(ctx, 75, exec, programs, 0, 0)));
    denied(hirsel_core_host_io(ctx, 24, exec, &rules, 0, 0));
    connect_denied(ctx, exec, own, 7000);
    // A connect with options reads every layer's option limits before its address rules.
    Word tuned[14] = {0, 0, loopback, 7000, 0, 1};
    denied(hirsel_core_host_io(ctx, 246, exec, tuned, 7, 0));
    Address a = hirsel_core_host_listen(ctx, exec, 0, 0, loopback, 7000, 4, 0);
    assert(!a.status && a.error == 1);
    Word opts[4] = {4UL | (1536UL << 32)};
    a = hirsel_core_host_udp_bind(ctx, exec, 0, 0, loopback, 7000, opts, 0);
    assert(!a.status && a.error == 1);
    denied(hirsel_core_host_io(ctx, 75, net, programs, 0, 0));
    denied(hirsel_core_exec_spawn(ctx, net, &sh, &none, &none, &none, &none, 0, 0, 0, 0).outcome);
}

static uint8_t run(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    live(ctx);
    Outcome port = hirsel_core_provide_net(ctx, 129, 0);
    Word net = ok(port), n = narrow(ctx, net);
    check(ctx, n, (Word[9]){0});
    Value v = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port.written, server, (Layout){v,v}, 0);
    assert(!s.status && s.task);
    connect_denied(ctx, n, loopback, 7000);
    connect_denied(ctx, n, own, 7001);
    connect_denied(ctx, n, own, 7000);
    check(ctx, net, (Word[9]){1,1,1,1,0,0,0,own,7001});
    connect_denied(ctx, net, own, 7000);
    Word result = 0;
    Join j = hirsel_core_join(ctx, s.task, &result, 0);
    assert(!j.status && !j.kind && result == 2);
    check(ctx, n, (Word[9]){1,1,1,1,0,0,0,own,7001});
    check(ctx, ok(hirsel_core_provide_net(ctx, 0, 0)), (Word[9]){0});
    check(ctx, 2, (Word[9]){2,1,4,1,3,0,0,0xc0000207,443});
    crossed(ctx, n);
    crossed(ctx, narrow(ctx, 2));
    followed(ctx);
    return 0;
}

int main(void) {
    Word params[] = {1,0,9,0}, rules[11] = {[3] = (1UL << 16) | (65535UL << 32)};
    Word input[40] = {1048576, [5]=514, [7]=(Word)params, [8]=2, [9]=(Word)rules, [10]=1};
    assert(!hirsel_core_os_run(input, 0, run));
    puts("Net denial counters, address changes, endpoint packing, provider sharing and refusal passed");
}
