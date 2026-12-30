// Eight units share one socket table. They open, split, pass and drop sockets while
// others try designations that have retired. The peers are plain descriptors, so what
// they send and see is the oracle.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <assert.h>
#include <errno.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word *, uint8_t, Word);
extern Outcome hirsel_core_host_connect(Word, Word, uint8_t, Word, Word, uint16_t, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Address hirsel_core_host_udp_bind_group(Word, Word, uint8_t, Word, Word, uint16_t, Word *, uint16_t, uint32_t, Buffer *, Word);
extern Outcome hirsel_core_host_udp_open(Word, Word, bool, Word *, Word);
extern Outcome hirsel_core_host_udp_try_recv(Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_host_udp_recv(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Word hirsel_core_io_wait(Word, Word, Word, Word, Word, Word, bool);
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Transfer hirsel_core_send(Word, Word, Word *, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern uint8_t hirsel_core_step_out(Word, Word);
extern uint8_t hirsel_core_work_steps(Word, Word, Word, Word, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern Word hirsel_core_live_sockets(Word);

// Local port probes reach listeners on 127.0.0.1.
#define HOST 0x7f0a1407

enum { UNITS = 8, PAIRS = UNITS / 2, ROUNDS = 400, GROUPS = 60, SENDS = 48, BURSTS = 1500, EACH = 4, LAPS = 200 };
static const Layout words = {{8, 8, 8, 0}, {8, 8, 8, 0}};
static struct { _Alignas(128) _Atomic Word half; _Atomic unsigned meet; } pairs[PAIRS];
static _Atomic Word retired[PAIRS];
static Word members[UNITS];
static uint16_t group_port;
static int left_open;
static atomic_uchar seen[UNITS][SENDS];

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static struct sockaddr_in loopback(uint16_t port) {
    return (struct sockaddr_in){.sin_family = AF_INET, .sin_port = htons(port),
                                .sin_addr.s_addr = htonl(HOST)};
}

static int listener(uint16_t *port) {
    int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_in addr = loopback(0);
    socklen_t len = sizeof addr;
    assert(fd >= 0 && !bind(fd, (void *)&addr, len) && !listen(fd, 1));
    assert(!getsockname(fd, (void *)&addr, &len));
    *port = ntohs(addr.sin_port);
    return fd;
}

static void meet(unsigned pair, unsigned count) {
    atomic_fetch_add(&pairs[pair].meet, 1);
    while (atomic_load(&pairs[pair].meet) < count) sched_yield();
}

static void expect(Word ctx, Word key, Word tag) {
    Word got = 0;
    Buffer buf = {&got, 0, sizeof got};
    while (buf.len < sizeof got)
        assert(ok(hirsel_core_host_recv_bounded(ctx, key, &buf, sizeof got, 0, 0, 0, 0)));
    assert(got == tag);
}

static void refused(Word ctx, unsigned pair) {
    Word key = atomic_load(&retired[pair]), tag = 0;
    for (Word half = 0; key && half < 3; ++half) {
        Buffer buf = {&tag, 0, sizeof tag}, data = {&tag, sizeof tag, sizeof tag}, none = {&tag, 0, 0};
        assert(hirsel_core_host_recv_bounded(ctx, key | half, &buf, sizeof tag, 0, 0, 0, 0).error == 1);
        assert(hirsel_core_host_send_pair(ctx, key | half, &data, &none, 0, 0, 0, 0).error == 1);
        hirsel_core_socket_drop(ctx, key | half);
    }
    if (key) {
        assert(hirsel_core_net_split(ctx, key, 0).error == 1);
        assert(hirsel_core_net_join(ctx, key | 1, key | 2, 0).error == 1);
    }
}

static void ended(int peer) {
    char byte;
    struct pollfd p = {peer, POLLIN, 0};
    assert(poll(&p, 1, 20000) == 1 && !recv(peer, &byte, 1, 0));
}

// Only a closed descriptor answers later data with a reset. A leaked one accepts it.
static void closed(int peer) {
    struct pollfd p = {peer, 0, 0};
    assert(send(peer, "x", 1, MSG_NOSIGNAL) == 1 || errno == EPIPE || errno == ECONNRESET);
    assert(poll(&p, 1, 20000) == 1 && (p.revents & (POLLERR | POLLHUP)));
    close(peer);
}

static uint8_t opens(Word ctx, unsigned pair) {
    uint16_t port;
    int accepting = listener(&port);
    for (Word round = 0; round < ROUNDS; ++round) {
        Word key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        int peer = accept4(accepting, NULL, NULL, SOCK_CLOEXEC), on = 1;
        assert(peer >= 0 && !setsockopt(peer, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
        Word tag = (Word)pair << 32 | round, back = 0;
        assert(send(peer, &tag, sizeof tag, MSG_NOSIGNAL) == sizeof tag);
        refused(ctx, (pair + 1 + round % (PAIRS - 1)) % PAIRS);
        Outcome halves = hirsel_core_net_split(ctx, key, 0);
        assert(ok(halves) == key + 1 && halves.written == key + 2);
        expect(ctx, halves.value, tag);
        size_t cut = round % (sizeof tag + 1);
        Buffer prefix = {&tag, cut, cut};
        Buffer tail = {(uint8_t *)&tag + cut, sizeof tag - cut, sizeof tag - cut};
        assert(ok(hirsel_core_host_send_pair(ctx, halves.written, &prefix, &tail, 0, 0, 0, 0)) == sizeof tag);
        assert(recv(peer, &back, sizeof back, MSG_WAITALL) == sizeof back && back == tag);
        atomic_store(&pairs[pair].half, halves.value);
        if (round & 1) {
            // The writer goes while the other unit waits in its receive.
            hirsel_core_socket_drop(ctx, halves.written);
            ended(peer);
            assert(send(peer, &tag, sizeof tag, MSG_NOSIGNAL) == sizeof tag);
            meet(pair, 2 * round + 2);
        } else {
            // Both halves go at once, and one of the two drops closes the descriptor.
            meet(pair, 2 * round + 2);
            hirsel_core_socket_drop(ctx, halves.written);
            ended(peer);
        }
        while (atomic_load(&pairs[pair].half)) sched_yield();
        closed(peer);
        atomic_store(&retired[pair], key);
    }
    close(accepting);
    return 0;
}

static uint8_t takes(Word ctx, unsigned pair) {
    for (Word round = 0; round < ROUNDS; ++round) {
        Word half;
        while (!(half = atomic_load(&pairs[pair].half))) sched_yield();
        if (round & 1) expect(ctx, half, (Word)pair << 32 | round);
        meet(pair, 2 * round + 2);
        hirsel_core_socket_drop(ctx, half);
        refused(ctx, (pair + 1 + round % (PAIRS - 1)) % PAIRS);
        atomic_store(&pairs[pair].half, 0);
    }
    return 0;
}

static uint8_t streams(Word ctx, Word *result, Word *input) {
    *result = 0;
    return *input & 1 ? takes(ctx, *input >> 1) : opens(ctx, *input >> 1);
}

// Every unit opens and drops sockets as fast as it can, so the table's free rows pass from
// unit to unit. A row has one owner at a time and never the same designation twice.
enum { HELD = 6, OPENS = 6000, ROWS = 4096 };
static _Atomic Word owner[ROWS], last[ROWS];

static uint8_t churns(Word ctx, Word *result, Word *input) {
    Word held[HELD] = {0}, opts[4] = {4UL | (1536UL << 32)}, seed = *input + 1;
    for (Word i = 0; i < OPENS + HELD; ++i) {
        seed = seed * 6364136223846793005 + 1442695040888963407;
        Word *slot = held + (i < OPENS ? (seed >> 33) % HELD : i - OPENS);
        if (*slot) {
            assert(atomic_exchange(&owner[*slot >> 2 & 0x7ffffff], 0) == *input + 1);
            hirsel_core_socket_drop(ctx, *slot);
            *slot = 0;
        }
        if (i >= OPENS) continue;
        Word key = *slot = ok(hirsel_core_host_udp_open(ctx, 2, false, opts, 0)), row = key >> 2 & 0x7ffffff;
        assert(key >> 57 == 1 && row < ROWS && !atomic_exchange(&owner[row], *input + 1));
        assert(atomic_exchange(&last[row], key) < key);
    }
    *result = 0;
    return 0;
}

// Members leave a UDP group while the rest still move its packets between queues.
static uint8_t datagrams(Word ctx, Word *result, Word *input) {
    Word unit = *input;
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    struct sockaddr_in to = loopback(group_port);
    assert(fd >= 0);
    for (Word i = 0; i < SENDS; ++i) {
        Word tag[2] = {unit << 32 | i, ~(unit << 32 | i)};
        assert(sendto(fd, tag, sizeof tag, 0, (void *)&to, sizeof to) == sizeof tag);
        Word bytes[8][2], records[8][8];
        Buffer data = {bytes, 0, sizeof bytes}, packets = {records, 0, 8};
        if (i >= SENDS / 2 + unit) continue;
        Word count = ok(hirsel_core_host_udp_try_recv(ctx, members[unit], &data, &packets, 0));
        assert(count <= 8 && data.len == count * sizeof *bytes);
        for (Word j = 0; j < count; ++j) {
            Word from = bytes[j][0] >> 32, index = (uint32_t)bytes[j][0];
            assert(bytes[j][1] == ~bytes[j][0] && from < UNITS && index < SENDS);
            assert(!atomic_exchange(&seen[from][index], 1));
        }
        if (i == SENDS / 2 + unit - 1) hirsel_core_socket_drop(ctx, members[unit]);
    }
    close(fd);
    *result = 0;
    return 0;
}

// A burst goes to parked members and the next waits until every packet has arrived, so
// no later traffic can hide a lost wake. Each packet names its member by the group's steering.
typedef struct { uint8_t form, unused; uint16_t member; uint32_t burst; Word index; } Steered;
static _Atomic Word burst;
static _Atomic unsigned arrived;
static _Atomic Word taken[UNITS][EACH];

static Word nanos(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_MONOTONIC, &t));
    return (Word)t.tv_sec * 1000000000 + (Word)t.tv_nsec;
}

static Outcome send_range(Word ctx, Word writer, int fd, Buffer head, Word at, Word size, Word until) {
    Word args[] = {(Word)&head, (1UL << 32) | fd, at, size, !!until, 3, until};
    return hirsel_core_host_io(ctx, 216, writer, args, 1, 0);
}

static void file_stream(Word ctx) {
    uint16_t port;
    int accepting = listener(&port);
    Word key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
    int peer = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
    assert(peer >= 0 && !close(accepting));
    Outcome halves = hirsel_core_net_split(ctx, key, 0);
    Word w = halves.written;
    assert(ok(halves) && w);
    char path[] = "source-XXXXXX", replacement[] = "next-XXXXXX";
    int src = mkstemp(path), next = mkstemp(replacement);
    char body[] = "abcdefghijk", got[sizeof body];
    Buffer head = {body, 2, 2}, empty = {0};
    assert(src >= 0 && next >= 0 && write(src, body, sizeof body) == sizeof body);
    assert(write(next, "new", 3) == 3 && !close(next));
    Word *slot = (Word *)(*(Word *)(ctx + 160) + 40), own = *slot, tape[6] = {0};
    *slot = (Word)tape;
    Outcome refused = send_range(ctx, w, src, head, 2, 2, 0);
    *slot = own;
    assert(!refused.status && refused.error == 0x4000000400000008 && !refused.value && !refused.written);
    Word args[] = {(Word)&head, (Word)src, 2, 2, 0, 0, 0};
    assert(hirsel_core_host_io(ctx, 216, w, args, 1, 0).error == 1);
    assert(ok(send_range(ctx, w, src, head, 2, 2, 0)) == 4);
    assert(!rename(replacement, path) && !unlink(path));
    assert(ok(send_range(ctx, w, src, empty, 4, UINT64_MAX, 0)) == sizeof body - 4);
    assert(recv(peer, got, sizeof got, MSG_WAITALL) == sizeof got && !memcmp(got, body, sizeof got));
    assert(lseek(src, 0, SEEK_CUR) == sizeof body);
    assert(ok(send_range(ctx, w, src, empty, 0, 5, 0)) == 5);
    assert(recv(peer, got, 5, MSG_WAITALL) == 5 && !memcmp(got, body, 5));
    assert(!ftruncate(src, 5));
    assert(!ok(send_range(ctx, w, src, empty, 5, 10, 0)));
    assert(!ok(send_range(ctx, w, src, empty, UINT64_MAX, UINT64_MAX, 0)));
    assert(ok(send_range(ctx, w, src, head, 5, 10, 0)) == head.len);
    struct pollfd read_head = {peer, POLLIN, 0};
    assert(poll(&read_head, 1, 100) == 1 && recv(peer, got, 2, MSG_WAITALL) == 2 && !memcmp(got, body, 2));

    assert(!ftruncate(src, 1048576));
    Word until = nanos() + 50000000, total = 0;
    for (;;) {
        Outcome r = send_range(ctx, w, src, empty, 0, 1048576, until);
        if (r.error) {
            assert(!r.status && r.error == 6 && !r.written && nanos() >= until && total);
            break;
        }
        total += ok(r);
        assert(r.value && r.value == r.written && total < 128UL * 1048576);
    }
    assert(!close(peer));
    // A reset may surface once before EPIPE. Neither may terminate an embedding process.
    struct sigaction prior, now, action = {.sa_handler = SIG_DFL};
    assert(!sigemptyset(&action.sa_mask) && !sigaction(SIGPIPE, &action, &prior));
    for (int i = 0; i < 2; ++i) {
        Outcome r = send_range(ctx, w, src, empty, 0, 5, nanos() + 1000000000);
        assert(!r.status && r.error == 5 && !r.written);
    }
    sigset_t mask, saved, pending;
    assert(!sigemptyset(&mask) && !sigaddset(&mask, SIGPIPE));
    assert(!pthread_sigmask(SIG_BLOCK, &mask, &saved) && !raise(SIGPIPE));
    assert(send_range(ctx, w, src, empty, 0, 5, 0).error == 5);
    assert(!sigpending(&pending) && sigismember(&pending, SIGPIPE));
    int sig = 0;
    assert(!sigwait(&mask, &sig) && sig == SIGPIPE && !pthread_sigmask(SIG_SETMASK, &saved, NULL));
    assert(!sigaction(SIGPIPE, &prior, &now) && now.sa_handler == SIG_DFL);
    hirsel_core_socket_drop(ctx, halves.value);
    hirsel_core_socket_drop(ctx, w);
    assert(!close(src));
}

static void nap(Word ns) {
    nanosleep(&(struct timespec){.tv_nsec = (long)ns}, NULL);
}

// A worker that only naps would hold back a unit queued behind this one.
static void rest(Word ctx) {
    nap(20000);
    hirsel_core_direct_yield(ctx);
}

static void steer(int fd, Word unit, Word round, Word index) {
    struct sockaddr_in to = loopback(group_port);
    Steered packet = {0, 0, htons((uint16_t)unit), (uint32_t)round, index};
    assert(sendto(fd, &packet, sizeof packet, 0, (void *)&to, sizeof to) == sizeof packet);
}

static Outcome before(Word ctx, Word unit, Steered *got, Word at) {
    Word records[1][8];
    Buffer data = {got, 0, sizeof *got}, packets = {records, 0, 1};
    Outcome r = hirsel_core_host_udp_recv(ctx, members[unit], &data, &packets, 1, 3, at, 0);
    assert(!r.status && packets.len == !r.error && data.len == packets.len * sizeof *got);
    return r;
}

// Packets for siblings neither end a quiet member's wait nor hide its deadline. Then one
// packet at a time passes around the group, and each must end a wait before its deadline.
static uint8_t deadlines(Word ctx, Word *result, Word *input) {
    static _Atomic unsigned quiet;
    Word unit = *input;
    Steered got;
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    assert(fd >= 0);
    for (Word round = 0; round < LAPS; ++round) {
        if (unit % 2) {
            Word at = nanos() + 200000 + round * 7919 % 300000;
            assert(before(ctx, unit, &got, at).error == 6 && nanos() >= at);
        } else {
            steer(fd, unit, round, 0);
            assert(!before(ctx, unit, &got, nanos() + 10000000000).error);
            assert(ntohs(got.member) == unit && got.burst == round);
        }
    }
    atomic_fetch_add(&quiet, 1);
    while (atomic_load(&quiet) < UNITS) rest(ctx);
    for (Word round = 0; round < LAPS; ++round) {
        if (!unit) steer(fd, 1, round, 1);
        assert(!before(ctx, unit, &got, nanos() + 10000000000).error);
        assert(ntohs(got.member) == unit && got.burst == round && got.index == 1);
        if (unit) steer(fd, (unit + 1) % UNITS, round, 1);
    }
    close(fd);
    *result = 0;
    return 0;
}

static unsigned share(Word round, Word unit) { return 1 + (round * 7 + unit * 3) % EACH; }

// Returns once its share has arrived. A cancelled or expired receive holds no packet.
static uint8_t receives(Word ctx, Word *left, Word *input) {
    Word unit = input[0], round = input[1], wait = input[2];
    *left = input[3];
    while (*left) {
        // Two packets fill the buffer, which can leave the rest of a kernel batch untaken.
        Steered got[2];
        Word records[8][8];
        Buffer data = {got, 0, sizeof got}, packets = {records, 0, 8};
        Outcome r = hirsel_core_host_udp_recv(ctx, members[unit], &data, &packets, wait != 0,
                                              wait ? 3 : 0, wait ? nanos() + wait : 0, 0);
        assert(data.len == packets.len * sizeof *got && packets.len <= *left);
        for (Word i = 0; i < packets.len; ++i) {
            assert(ntohs(got[i].member) == unit && got[i].burst == round && got[i].index < share(round, unit));
            assert(atomic_exchange(&taken[unit][got[i].index], round + 1) != round + 1);
        }
        *left -= packets.len;
        atomic_fetch_add(&arrived, (unsigned)packets.len);
        if (r.status) return r.status;
        assert(!r.error || (wait && r.error == 6) || r.error == 7);
        if (r.error) break;
    }
    return 0;
}

static uint8_t parks(Word ctx, Word *result, Word *input) {
    static const Layout child = {{32, 8, 32, 0}, {8, 8, 8, 0}};
    Word unit = *input;
    for (Word round = 0; round < BURSTS; ++round) {
        while (atomic_load(&burst) < round) rest(ctx);
        Word left = share(round, unit), mode = (round + unit) % 3;
        // Leave some waits by cancellation and some by deadline before the last stays.
        for (Word turn = 0; left; ++turn) {
            bool cancel = mode == 1 && turn < 8;
            Word before = left;
            Word args[4] = {unit, round, mode == 2 && turn < 8 ? 1 + (round * 7919 + turn * 104729) % 60000 : 0, left};
            Spawn s = hirsel_core_spawn(ctx, 10, 65536, args, receives, child, 0);
            assert(s.task && !s.status);
            for (Word i = 0; cancel && i < (round + turn) % 64; ++i) hirsel_core_direct_yield(ctx);
            if (cancel) hirsel_core_cancel(ctx, s.task);
            Join j = hirsel_core_join(ctx, s.task, &left, 0);
            assert(!j.status && (!j.kind || (cancel && j.kind == 2)));
            if (j.kind) {
                hirsel_core_causes_drop(j.causes);
                left = 0;
                for (Word i = 0; i < share(round, unit); ++i) left += atomic_load(&taken[unit][i]) != round + 1;
            }
            assert(left <= before);
        }
    }
    hirsel_core_socket_drop(ctx, members[unit]);
    *result = 0;
    return 0;
}

static uint8_t waits(Word ctx, Word *result, Word *half) {
    char byte = 0;
    Buffer buf = {&byte, 0, 1};
    Outcome r = hirsel_core_host_recv_bounded(ctx, *half, &buf, 1, 1, 3, nanos() + 10000000000, 0);
    assert(!r.status && buf.len == !r.error);
    *result = r.error ? r.error : (Word)byte;
    return 0;
}

static int next_descriptor(void) {
    int fd = dup(0);
    assert(fd >= 0 && !close(fd));
    return fd;
}

// A socket goes away under a parked receive and the next one takes its descriptor. The
// old receive must end refused, without the new socket's byte.
static void reissued(Word ctx) {
    uint16_t port;
    int accepting = listener(&port), peers[2], number = next_descriptor();
    Word tasks[2], got[2];
    Outcome halves[2];
    for (unsigned i = 0; i < 2; ++i) {
        assert(next_descriptor() == number);
        Word key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        peers[i] = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
        assert(peers[i] >= 0);
        halves[i] = hirsel_core_net_split(ctx, key, 0);
        ok(halves[i]);
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &halves[i].value, waits, words, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
        for (unsigned turn = 0; turn < 64; ++turn) hirsel_core_direct_yield(ctx);
        if (!i) {
            hirsel_core_socket_drop(ctx, halves[i].value);
            hirsel_core_socket_drop(ctx, halves[i].written);
        }
    }
    assert(send(peers[1], "x", 1, MSG_NOSIGNAL) == 1);
    for (unsigned i = 0; i < 2; ++i) {
        Join j = hirsel_core_join(ctx, tasks[i], &got[i], 0);
        assert(!j.kind && !j.status && !j.causes);
        close(peers[i]);
    }
    assert(got[0] == 1 && got[1] == 'x');
    hirsel_core_socket_drop(ctx, halves[1].value);
    hirsel_core_socket_drop(ctx, halves[1].written);
    close(accepting);
}

typedef struct { Word key; int peer; } Stream;

static void leave(Word ctx, Word key) {
    hirsel_core_socket_drop(ctx, key | 1);
    hirsel_core_socket_drop(ctx, key | 2);
}

static Stream stream(Word ctx, int accepting, uint16_t port) {
    Stream s = {ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0)), 0};
    s.peer = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
    assert(s.peer >= 0);
    ok(hirsel_core_net_split(ctx, s.key, 0));
    return s;
}

static bool readable(Word ctx, Word key, Word millis) {
    return hirsel_core_io_wait(ctx, key, 1, 0, nanos() + millis * 1000000, 0, false) != 0;
}

static char byte_of(Word ctx, Word key) {
    char byte = 0;
    Buffer buf = {&byte, 0, 1};
    assert(ok(hirsel_core_host_recv_bounded(ctx, key | 1, &buf, 1, 0, 0, 0, 0)) == 1);
    return byte;
}

// What has come for every socket is in the poller's hands once this returns.
static void settle(Word ctx, Stream other) {
    assert(send(other.peer, "s", 1, MSG_NOSIGNAL) == 1 && readable(ctx, other.key, 10000));
    assert(byte_of(ctx, other.key) == 's');
    assert(!readable(ctx, other.key, 1));
}

// A wait reports what came while nobody waited, and an end however often it is asked.
// A socket's late events never answer for the next one on its row and descriptor, even
// while a duplicate keeps the old one open.
static void remembered(Word ctx) {
    uint16_t port;
    int accepting = listener(&port);
    Stream other = stream(ctx, accepting, port);
    assert(!readable(ctx, other.key, 1));
    for (unsigned reset = 0; reset < 2; ++reset) {
        int number = next_descriptor();
        Stream old = stream(ctx, accepting, port);
        assert(!readable(ctx, old.key, 1));
        assert(send(old.peer, "a", 1, MSG_NOSIGNAL) == 1);
        settle(ctx, other);
        assert(readable(ctx, old.key, 10000) && byte_of(ctx, old.key) == 'a');
        assert(!readable(ctx, old.key, 1));

        int held = dup(number);
        assert(held >= 0);
        leave(ctx, old.key);
        assert(next_descriptor() == number);
        Stream new = stream(ctx, accepting, port);
        assert(new.key != old.key && (uint32_t)(new.key & 0x1fffffff) == (old.key & 0x1fffffff));
        assert(!readable(ctx, new.key, 1));
        for (unsigned waiting = 0; waiting < 2; ++waiting) {
            assert(send(old.peer, "b", 1, MSG_NOSIGNAL) == 1);
            if (!waiting) settle(ctx, other);
            assert(!readable(ctx, new.key, 20));
        }
        close(held);
        close(old.peer);

        struct linger now = {1, 0};
        assert(send(new.peer, "c", 1, MSG_NOSIGNAL) == 1);
        if (!reset) assert(!shutdown(new.peer, SHUT_WR));
        assert(readable(ctx, new.key, 10000) && byte_of(ctx, new.key) == 'c');
        if (reset) {
            assert(!setsockopt(new.peer, SOL_SOCKET, SO_LINGER, &now, sizeof now) && !close(new.peer));
            settle(ctx, other);
        }
        for (unsigned again = 0; again < 3; ++again) {
            assert(readable(ctx, new.key, 10000));
            char byte;
            Buffer buf = {&byte, 0, 1};
            Outcome r = hirsel_core_host_recv_bounded(ctx, new.key | 1, &buf, 1, 0, 0, 0, 0);
            assert(!r.status && !buf.len && (again || !r.error == !reset));
        }
        leave(ctx, new.key);
        if (!reset) close(new.peer);
    }
    leave(ctx, other.key);
    close(other.peer);
    close(accepting);
}

static atomic_uint edge_mask;
static Word edge_key;

static uint8_t share_edge(Word ctx, Word *result, Word *input) {
    Word event = hirsel_core_io_wait(ctx, edge_key, 1, 0, UINT64_MAX, 0, false);
    assert(event == 1);
    unsigned bit = 1u << *input;
    assert(!(atomic_fetch_or(&edge_mask, bit) & bit));
    Word until = nanos() + 10000000000;
    while (atomic_load(&edge_mask) != (1u << (UNITS - 1)) - 1) {
        assert(nanos() < until);
        sched_yield();
    }
    *result = bit;
    return 0;
}

// A single event must put the whole cohort on CPUs. No reader yields a
// worker, consumes the connection or arms a timeout before every peer runs.
static uint8_t one_edge(Word ctx, Word cfg, Word out) {
    (void)out;
    Address at = hirsel_core_host_listen(ctx, 2, 0, 0, HOST, 0, 128, 0);
    assert(!at.status && !at.error && at.port);
    edge_key = at.value;
    struct sockaddr_in to = loopback(at.port);
    Unit unit = {.bridge = share_edge, .layout = words, .input = {8}, .output = {8}};
    for (unsigned r = 0; r < 8; ++r) {
        Word tasks[UNITS - 1];
        atomic_store(&edge_mask, 0);
        for (Word i = 0; i < UNITS - 1; ++i) {
            UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 65536, &i, &unit, 0);
            assert(s.task && !s.status);
            tasks[i] = s.task;
        }
        Word until = nanos() + 10000000000;
        for (Word i = 0; i < UNITS - 1; ++i) {
            while (!(__atomic_load_n((Word *)(tasks[i] + 192), __ATOMIC_ACQUIRE) & (1UL << 19))) {
                assert(nanos() < until);
                sched_yield();
            }
        }
        int peer = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        assert(peer >= 0 && !connect(peer, (void *)&to, sizeof to));
        for (Word i = 0; i < UNITS - 1; ++i) {
            Word answer = 0;
            Join j = hirsel_core_join(ctx, tasks[i], &answer, 0);
            assert(!j.kind && !j.status && !j.causes && answer == (1UL << i));
        }
        Address a = hirsel_core_host_accept(ctx, at.value, 0, 0, 0, 0);
        assert(!a.status && !a.error);
        hirsel_core_socket_drop(ctx, a.value);
        close(peer);
    }
    hirsel_core_socket_drop(ctx, at.value);
    assert(!hirsel_core_live_sockets(cfg));
    return 0;
}

enum { CALLERS = 24 };

static uint8_t answers(Word ctx, Word *result, Word *key) {
    for (Word i = 0; i < CALLERS; ++i) {
        Address a = hirsel_core_host_accept(ctx, *key, 1, 3, nanos() + 10000000000, 0);
        assert(!a.status && !a.error);
        Buffer data = {"y", 1, 1}, none = {"", 0, 0};
        ok(hirsel_core_net_split(ctx, a.value, 0));
        assert(ok(hirsel_core_host_send_pair(ctx, a.value | 2, &data, &none, 0, 0, 0, 0)) == 1);
        leave(ctx, a.value);
    }
    *result = 0;
    return 0;
}

// Connections that arrive together can share one event. A server that takes one at a time
// still answers them all.
static void crowd(Word ctx) {
    Address at = hirsel_core_host_listen(ctx, 2, 0, 0, HOST, 0, 128, 0);
    assert(!at.status && !at.error && at.port);
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &at.value, answers, words, 0);
    assert(s.task && !s.status);
    for (unsigned turn = 0; turn < 64; ++turn) hirsel_core_direct_yield(ctx);
    int callers[CALLERS];
    struct sockaddr_in to = loopback(at.port);
    for (unsigned i = 0; i < CALLERS; ++i) {
        callers[i] = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        assert(callers[i] >= 0 && !connect(callers[i], (void *)&to, sizeof to));
    }
    Word result;
    Join j = hirsel_core_join(ctx, s.task, &result, 0);
    assert(!j.kind && !j.status && !j.causes);
    for (unsigned i = 0; i < CALLERS; ++i) {
        char byte;
        assert(recv(callers[i], &byte, 1, 0) == 1 && byte == 'y');
        close(callers[i]);
    }
    // One waiter uses up the event of two connections and takes one of them. The next
    // waiter must still find the other.
    assert(!readable(ctx, at.value, 1));
    for (unsigned i = 0; i < 2; ++i) {
        callers[i] = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        assert(callers[i] >= 0 && !connect(callers[i], (void *)&to, sizeof to));
    }
    for (unsigned i = 0; i < 2; ++i) {
        assert(readable(ctx, at.value, 10000));
        Address a = hirsel_core_host_accept(ctx, at.value, 0, 0, 0, 0);
        assert(!a.status && !a.error);
        hirsel_core_socket_drop(ctx, a.value);
        close(callers[i]);
    }
    hirsel_core_socket_drop(ctx, at.value);
}

static void *bursts(void *unused) {
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    assert(fd >= 0);
    for (Word round = 0; round < BURSTS; ++round) {
        // Vary how many members have parked when the packets land.
        nap(round * 7919 % 100000);
        unsigned sent = 0;
        for (Word index = 0; index < EACH; ++index) {
            for (Word i = 0; i < UNITS; ++i) {
                Word unit = (i + round) % UNITS;
                if (index >= share(round, unit)) continue;
                steer(fd, unit, round, index);
                ++sent;
            }
        }
        for (Word until = nanos() + 20000000000; atomic_load(&arrived) < sent; nap(10000)) {
            if (nanos() < until) continue;
            fprintf(stderr, "burst %lu: %u of %u packets arrived\n", (unsigned long)round, atomic_load(&arrived), sent);
            abort();
        }
        atomic_store(&arrived, 0);
        atomic_store(&burst, round + 1);
    }
    close(fd);
    return unused;
}

static void together(Word ctx, Body body) {
    Unit unit = {.bridge = body, .layout = words, .input = {8}, .output = {8}};
    Word tasks[UNITS], result;
    for (Word i = 0; i < UNITS; ++i) {
        UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 262144, &i, &unit, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    for (Word i = 0; i < UNITS; ++i) {
        Join j = hirsel_core_join(ctx, tasks[i], &result, 0);
        assert(!j.kind && !j.status && !j.causes);
    }
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    file_stream(ctx);
    assert(!hirsel_core_live_sockets(cfg));
    reissued(ctx);
    assert(!hirsel_core_live_sockets(cfg));
    remembered(ctx);
    assert(!hirsel_core_live_sockets(cfg));
    crowd(ctx);
    assert(!hirsel_core_live_sockets(cfg));
    together(ctx, churns);
    assert(!hirsel_core_live_sockets(cfg));
    together(ctx, streams);
    assert(!hirsel_core_live_sockets(cfg));
    for (unsigned round = 0; round < GROUPS; ++round) {
        Word opts[4] = {16UL | (2048UL << 32), 262144UL | (262144UL << 32)};
        Buffer keys = {members, 0, UNITS};
        int fd = next_descriptor();
        Address a = hirsel_core_host_udp_bind_group(ctx, 2, 0, 0, HOST, 0, opts, UNITS, 0, &keys, 0);
        assert(!a.status && !a.error && a.port && keys.len == UNITS);
        struct sockaddr_in addr;
        socklen_t len = sizeof addr;
        assert(!getsockname(fd, (void *)&addr, &len));
        assert(addr.sin_family == AF_INET && addr.sin_addr.s_addr == htonl(HOST) && addr.sin_port == htons(a.port));
        group_port = a.port;
        memset(seen, 0, sizeof seen);
        together(ctx, datagrams);
        assert(!hirsel_core_live_sockets(cfg));
        // Another process may already own the port. Check the shared descriptor itself.
        assert(getsockname(fd, (void *)&addr, &len) == -1 && errno == EBADF);
    }
    Word opts[4] = {16UL | (2048UL << 32), 262144UL | (262144UL << 32)};
    Buffer keys = {members, 0, UNITS};
    Address a = hirsel_core_host_udp_bind_group(ctx, 2, 0, 0, HOST, 0, opts, UNITS, 1, &keys, 0);
    assert(!a.status && !a.error && keys.len == UNITS);
    group_port = a.port;
    together(ctx, deadlines);
    pthread_t sender;
    assert(!pthread_create(&sender, NULL, bursts, NULL));
    together(ctx, parks);
    assert(!pthread_join(sender, NULL) && !hirsel_core_live_sockets(cfg));
    // Teardown closes what a program leaves open.
    uint16_t port;
    int accepting = listener(&port);
    ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
    left_open = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
    close(accepting);
    return 0;
}

// Class-level test: burst-cohort fairness / active-vs-parked starvation ratio.
// In a single-unit poll_direct run, repeatedly re-waking active sockets must not
// starve parked sockets in ParkedSet.
enum { FAIR_ACTIVE = 8, FAIR_ROUNDS = 40, FAIR_PARKED = 64 };
static int fair_active_peers[FAIR_ACTIVE], fair_parked_peers[FAIR_PARKED];
static Word fair_active_keys[FAIR_ACTIVE];
static Channel fair_notes;
static Word fair_parked_set;
static atomic_uint fair_active_done, fair_parked_done, fair_active_at_parked_done;
static atomic_int fair_go;

static void *fairness_peer(void *unused) {
    while (!atomic_load(&fair_go)) sched_yield();
    for (unsigned i = 0; i < FAIR_PARKED; ++i) {
        assert(send(fair_parked_peers[i], "p", 1, MSG_NOSIGNAL) == 1);
    }
    for (unsigned i = 0; i < FAIR_ACTIVE; ++i) {
        assert(send(fair_active_peers[i], "a", 1, MSG_NOSIGNAL) == 1);
    }
    unsigned active_sent[FAIR_ACTIVE];
    for (unsigned i = 0; i < FAIR_ACTIVE; ++i) active_sent[i] = 1;
    unsigned active_got = 0, parked_got = 0;
    struct pollfd pfds[FAIR_ACTIVE + FAIR_PARKED];
    while (active_got < FAIR_ACTIVE * FAIR_ROUNDS || parked_got < FAIR_PARKED) {
        unsigned n = 0;
        int map[FAIR_ACTIVE + FAIR_PARKED];
        for (unsigned i = 0; i < FAIR_ACTIVE; ++i) {
            if (fair_active_peers[i] >= 0) {
                pfds[n] = (struct pollfd){fair_active_peers[i], POLLIN, 0};
                map[n++] = (int)i;
            }
        }
        for (unsigned i = 0; i < FAIR_PARKED; ++i) {
            if (fair_parked_peers[i] >= 0) {
                pfds[n] = (struct pollfd){fair_parked_peers[i], POLLIN, 0};
                map[n++] = -(int)(i + 1);
            }
        }
        int rc = poll(pfds, n, 10000);
        assert(rc > 0);
        for (unsigned j = 0; j < n; ++j) {
            if (!(pfds[j].revents & POLLIN)) continue;
            char b = 0;
            assert(recv(pfds[j].fd, &b, 1, 0) == 1);
            if (map[j] >= 0) {
                unsigned idx = (unsigned)map[j];
                assert(b == 'a');
                ++active_got;
                if (active_sent[idx] < FAIR_ROUNDS) {
                    assert(send(pfds[j].fd, "a", 1, MSG_NOSIGNAL) == 1);
                    ++active_sent[idx];
                } else {
                    close(pfds[j].fd);
                    fair_active_peers[idx] = -1;
                }
            } else {
                unsigned idx = (unsigned)(-map[j] - 1);
                assert(b == 'p');
                ++parked_got;
                close(pfds[j].fd);
                fair_parked_peers[idx] = -1;
            }
        }
    }
    return unused;
}

static uint8_t fair_active_worker(Word ctx, Word *result, Word *input) {
    Word key = fair_active_keys[*input];
    ok(hirsel_core_net_split(ctx, key, 0));
    for (unsigned r = 0; r < FAIR_ROUNDS; ++r) {
        char byte = 0;
        Buffer buf = {&byte, 0, 1};
        assert(ok(hirsel_core_host_recv_bounded(ctx, key | 1, &buf, 1, 1, 3, nanos() + 10000000000, 0)) == 1);
        assert(byte == 'a');
        // Small work unit so poll_turn runs between active requests.
        volatile Word spin = 0;
        for (unsigned k = 0; k < 2000; ++k) spin += k;
        (void)spin;
        Buffer data = {"a", 1, 1}, none = {"", 0, 0};
        assert(ok(hirsel_core_host_send_pair(ctx, key | 2, &data, &none, 0, 0, 0, 0)) == 1);
        atomic_fetch_add(&fair_active_done, 1);
    }
    leave(ctx, key);
    *result = 0;
    return 0;
}

static uint8_t fair_parked_supervisor(Word ctx, Word *result, Word *input) {
    (void)input;
    unsigned drained = 0;
    while (drained < FAIR_PARKED) {
        Word note = 0;
        assert(hirsel_core_receive(ctx, fair_notes.receiver, &note, 0).kind == 1 && note == 77);
        while (drained < FAIR_PARKED) {
            unsigned cohort = 0;
            while (cohort < 4 && drained < FAIR_PARKED) {
                Word out[2] = {0, 0};
                Word args[2] = {nanos(), (Word)out};
                Outcome r = hirsel_core_host_io(ctx, 221, fair_parked_set, args, 27, 0);
                if (r.error == 6) break;
                assert(!r.status && !r.error && r.value);
                Word key = r.value;
                ok(hirsel_core_net_split(ctx, key, 0));
                char byte = 0;
                Buffer buf = {&byte, 0, 1};
                assert(ok(hirsel_core_host_recv_bounded(ctx, key | 1, &buf, 1, 1, 3, nanos() + 10000000000, 0)) == 1);
                assert(byte == 'p');
                Buffer data = {"p", 1, 1}, none = {"", 0, 0};
                assert(ok(hirsel_core_host_send_pair(ctx, key | 2, &data, &none, 0, 0, 0, 0)) == 1);
                leave(ctx, key);
                ++drained;
                ++cohort;
                unsigned done = atomic_fetch_add(&fair_parked_done, 1) + 1;
                if (done == FAIR_PARKED) {
                    atomic_store(&fair_active_at_parked_done, atomic_load(&fair_active_done));
                }
            }
            if (cohort < 4) break;
            hirsel_core_direct_yield(ctx);
        }
    }
    *result = 0;
    return 0;
}

static uint8_t burst_cohort_fairness(Word ctx, Word cfg, Word out) {
    (void)out;
    uint16_t port;
    int accepting = listener(&port);
    int on = 1;
    atomic_store(&fair_active_done, 0);
    atomic_store(&fair_parked_done, 0);
    atomic_store(&fair_active_at_parked_done, FAIR_ACTIVE * FAIR_ROUNDS);
    atomic_store(&fair_go, 0);
    fair_notes = hirsel_core_channel_new(ctx, 4, words.input, 0);
    assert(fair_notes.sender && fair_notes.receiver);
    Word set_args[2] = {77, FAIR_PARKED + 8};
    Outcome set = hirsel_core_host_io(ctx, 221, fair_notes.sender, set_args, 25, 0);
    assert(!set.status && !set.error && set.value);
    fair_parked_set = set.value;

    for (unsigned i = 0; i < FAIR_ACTIVE; ++i) {
        fair_active_keys[i] = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        fair_active_peers[i] = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
        assert(fair_active_peers[i] >= 0 && !setsockopt(fair_active_peers[i], IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
    }
    for (unsigned i = 0; i < FAIR_PARKED; ++i) {
        Word key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        fair_parked_peers[i] = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
        assert(fair_parked_peers[i] >= 0 && !setsockopt(fair_parked_peers[i], IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
        Word add_args[3] = {key, i, UINT64_MAX};
        Outcome added = hirsel_core_host_io(ctx, 221, fair_parked_set, add_args, 26, 0);
        assert(!added.status && !added.error);
    }
    close(accepting);

    Word active_tasks[FAIR_ACTIVE];
    for (Word i = 0; i < FAIR_ACTIVE; ++i) {
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &i, fair_active_worker, words, 0);
        assert(s.task && !s.status);
        active_tasks[i] = s.task;
    }
    Word zero = 0;
    Spawn sup = hirsel_core_spawn(ctx, 10, 65536, &zero, fair_parked_supervisor, words, 0);
    assert(sup.task && !sup.status);
    // Let all active workers and supervisor park before unleashing the burst.
    for (unsigned turn = 0; turn < 32; ++turn) hirsel_core_direct_yield(ctx);

    pthread_t peer;
    assert(!pthread_create(&peer, NULL, fairness_peer, NULL));
    atomic_store(&fair_go, 1);

    Word res = 0;
    Join j = hirsel_core_join(ctx, sup.task, &res, 0);
    assert(!j.kind && !j.status && !j.causes);
    for (unsigned i = 0; i < FAIR_ACTIVE; ++i) {
        j = hirsel_core_join(ctx, active_tasks[i], &res, 0);
        assert(!j.kind && !j.status && !j.causes);
    }
    assert(!pthread_join(peer, NULL));
    assert(atomic_load(&fair_parked_done) == FAIR_PARKED);
    assert(atomic_load(&fair_active_done) == FAIR_ACTIVE * FAIR_ROUNDS);
    // Parked sockets must finish fairly interleaved rather than starved until active sockets finish.
    assert(atomic_load(&fair_active_at_parked_done) < (FAIR_ACTIVE * FAIR_ROUNDS * 9) / 10);

    assert(!hirsel_core_host_io(ctx, 221, fair_parked_set, 0, 24, 0).error);
    hirsel_core_sender_drop(fair_notes.sender);
    assert(!hirsel_core_receiver_drop(ctx, fair_notes.receiver));
    assert(!hirsel_core_live_sockets(cfg));
    return 0;
}

// Even service across many ready sockets in one single-threaded unit (poll_direct).
// With N closed-loop connections in FIFO order and 16-turn poll_turn harvesting,
// every connection is served evenly and none waits behind a 15+1 hot subset.
enum { EVEN_CONNS = 64, EVEN_LAG = 8, EVEN_ROUNDS = 24, EVEN_TOTAL = EVEN_CONNS * EVEN_ROUNDS };
static int even_peers[EVEN_CONNS];
static Word even_keys[EVEN_CONNS];
static unsigned even_served[EVEN_CONNS], even_prev[EVEN_CONNS];
static unsigned even_seq, even_max_gap;
static unsigned even_waiting[EVEN_LAG + 1], even_first, even_queued, even_sent;

// The peers answer from the unit's own thread, each EVEN_LAG services after its own, so
// only the unit's order decides how long a ready socket waits, however busy the machine is.
static void even_answer(unsigned idx) {
    even_waiting[(even_first + even_queued++) % (EVEN_LAG + 1)] = idx;
    while (even_queued > (even_sent < EVEN_TOTAL ? EVEN_LAG : 0)) {
        unsigned at = even_waiting[even_first];
        even_first = (even_first + 1) % (EVEN_LAG + 1);
        --even_queued;
        char b = 0;
        assert(recv(even_peers[at], &b, 1, 0) == 1 && b == 'a');
        if (even_sent < EVEN_TOTAL) {
            assert(send(even_peers[at], "a", 1, MSG_NOSIGNAL) == 1);
            ++even_sent;
        } else {
            close(even_peers[at]);
        }
    }
}

static uint8_t even_worker(Word ctx, Word *result, Word *input) {
    unsigned idx = (unsigned)*input;
    Word key = even_keys[idx];
    ok(hirsel_core_net_split(ctx, key, 0));
    for (;;) {
        char byte = 0;
        Buffer buf = {&byte, 0, 1};
        Word got = ok(hirsel_core_host_recv_bounded(ctx, key | 1, &buf, 1, 1, 3, nanos() + 10000000000, 0));
        if (got == 0) break;
        assert(got == 1 && byte == 'a');
        unsigned seq = ++even_seq;
        if (seq <= EVEN_TOTAL) {
            unsigned gap = seq - even_prev[idx];
            if (gap > even_max_gap) even_max_gap = gap;
            even_prev[idx] = seq;
            ++even_served[idx];
        }
        Buffer data = {"a", 1, 1}, none = {"", 0, 0};
        assert(ok(hirsel_core_host_send_pair(ctx, key | 2, &data, &none, 0, 0, 0, 0)) == 1);
        even_answer(idx);
    }
    leave(ctx, key);
    *result = 0;
    return 0;
}

static uint8_t even_socket_service(Word ctx, Word cfg, Word out) {
    (void)out;
    uint16_t port;
    int accepting = listener(&port);
    int on = 1;
    memset(even_served, 0, sizeof even_served);
    memset(even_prev, 0, sizeof even_prev);
    even_seq = 0;
    even_max_gap = 0;
    even_first = even_queued = 0;
    even_sent = EVEN_CONNS;
    for (unsigned i = 0; i < EVEN_CONNS; ++i) {
        even_keys[i] = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        even_peers[i] = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
        assert(even_peers[i] >= 0 && !setsockopt(even_peers[i], IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
        assert(send(even_peers[i], "a", 1, MSG_NOSIGNAL) == 1);
    }
    close(accepting);
    Word tasks[EVEN_CONNS];
    for (Word i = 0; i < EVEN_CONNS; ++i) {
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &i, even_worker, words, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    Word res = 0;
    for (unsigned i = 0; i < EVEN_CONNS; ++i) {
        Join j = hirsel_core_join(ctx, tasks[i], &res, 0);
        assert(!j.kind && !j.status && !j.causes);
    }
    unsigned min_s = EVEN_TOTAL, max_s = 0;
    for (unsigned i = 0; i < EVEN_CONNS; ++i) {
        if (even_served[i] < min_s) min_s = even_served[i];
        if (even_served[i] > max_s) max_s = even_served[i];
        unsigned tail_gap = even_prev[i] < EVEN_TOTAL ? EVEN_TOTAL - even_prev[i] : 0;
        if (tail_gap > even_max_gap) even_max_gap = tail_gap;
    }
    if (min_s < EVEN_ROUNDS / 2 || even_max_gap > 3 * EVEN_CONNS) {
        fprintf(stderr, "even_socket_service: min=%u max=%u max_gap=%u (want min>=%u max_gap<=%u)\n",
                min_s, max_s, even_max_gap, EVEN_ROUNDS / 2, 3 * EVEN_CONNS);
        abort();
    }
    assert(!hirsel_core_live_sockets(cfg));
    return 0;
}

// A woken socket beside 8 pure-computing siblings must run immediately on harvest,
// never waiting behind all 8 computing tasks in the tail.
enum { CS_WORKERS = 8, CS_ROUNDS = 8 };
static Word cs_sock_key;
static int cs_peer_fd;
static unsigned cs_windows, cs_sent_at, cs_max_wait, cs_done, cs_armed, cs_primed;
static bool cs_stop;

static uint8_t cs_socket_worker(Word ctx, Word *result, Word *input) {
    (void)input;
    ok(hirsel_core_net_split(ctx, cs_sock_key, 0));
    for (unsigned r = 0; r < CS_ROUNDS; ++r) {
        cs_armed = 1;
        char b = 0;
        Buffer buf = {&b, 0, 1};
        assert(ok(hirsel_core_host_recv_bounded(ctx, cs_sock_key | 1, &buf, 1, 1, 3, nanos() + 10000000000, 0)) == 1);
        assert(b == 'x');
        unsigned waited = cs_windows - cs_sent_at;
        if (waited > cs_max_wait) cs_max_wait = waited;
        ++cs_done;
    }
    cs_stop = true;
    leave(ctx, cs_sock_key);
    *result = 0;
    return 0;
}

static uint8_t cs_compute_worker(Word ctx, Word *result, Word *input) {
    unsigned id = (unsigned)*input;
    // Run one full window first so all 8 compute tasks enter Tier 3.
    ((Word *)ctx)[2] = (Word)-1;
    assert(!hirsel_core_step_out(ctx, 0));
    ++cs_primed;
    while (!cs_stop) {
        if (id == 0 && cs_primed >= CS_WORKERS && cs_armed && cs_done < CS_ROUNDS) {
            cs_armed = 0;
            cs_sent_at = cs_windows;
            assert(send(cs_peer_fd, "x", 1, MSG_NOSIGNAL) == 1);
        }
        ++cs_windows;
        ((Word *)ctx)[2] = (Word)-1;
        assert(!hirsel_core_step_out(ctx, 0));
    }
    *result = 0;
    return 0;
}

static uint8_t socket_ahead_of_compute(Word ctx, Word cfg, Word out) {
    (void)out;
    uint16_t port;
    int accepting = listener(&port);
    int on = 1;
    cs_sock_key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
    cs_peer_fd = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
    assert(cs_peer_fd >= 0 && !setsockopt(cs_peer_fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
    close(accepting);

    cs_windows = 0;
    cs_sent_at = 0;
    cs_max_wait = 0;
    cs_done = 0;
    cs_armed = 0;
    cs_primed = 0;
    cs_stop = false;

    Word zero = 0, res = 0;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &zero, cs_socket_worker, words, 0);
    assert(s.task && !s.status);
    while (!cs_armed) hirsel_core_direct_yield(ctx);
    for (unsigned t = 0; t < 4; ++t) hirsel_core_direct_yield(ctx);

    Word ctasks[CS_WORKERS];
    for (Word i = 0; i < CS_WORKERS; ++i) {
        Spawn c = hirsel_core_spawn(ctx, 10, 65536, &i, cs_compute_worker, words, 0);
        assert(c.task && !c.status);
        ctasks[i] = c.task;
    }

    Join j = hirsel_core_join(ctx, s.task, &res, 0);
    assert(!j.kind && !j.status && !j.causes);
    for (unsigned i = 0; i < CS_WORKERS; ++i) {
        j = hirsel_core_join(ctx, ctasks[i], &res, 0);
        assert(!j.kind && !j.status && !j.causes);
    }
    close(cs_peer_fd);
    if (cs_done != CS_ROUNDS || cs_max_wait > 2) {
        fprintf(stderr, "socket_ahead_of_compute: done=%u/%u max_wait=%u windows (want <= 2)\n",
                cs_done, CS_ROUNDS, cs_max_wait);
        abort();
    }
    assert(!hirsel_core_live_sockets(cfg));
    return 0;
}

// Full step windows must count their 65,536 steps in poll_turn (both child and root,
// via step_out and work_steps) and in IdleTask.spent (take_turn's 16,384-step bound).
// A computing sibling still gets its turn beside sockets that never run dry. Each
// service answers the one before it, so all but one of the connections stay ready.
// A lower tier waits at most 16,384 steps, and each wake counts as 32.
enum { BUSY_CONNS = 32, BUSY_TOTAL = 4096, BUSY_GAP = 2 * 16384 / 32 };
static int busy_peers[BUSY_CONNS];
static Word busy_keys[BUSY_CONNS];
static unsigned busy_served, busy_previous, busy_turn, busy_gap;

static uint8_t busy_socket(Word ctx, Word *result, Word *input) {
    unsigned idx = (unsigned)*input;
    Word key = busy_keys[idx];
    ok(hirsel_core_net_split(ctx, key, 0));
    for (;;) {
        char byte = 0;
        Buffer buf = {&byte, 0, 1}, data = {"a", 1, 1}, none = {"", 0, 0};
        if (!ok(hirsel_core_host_recv_bounded(ctx, key | 1, &buf, 1, 1, 3, nanos() + 10000000000, 0))) break;
        if (++busy_served < BUSY_TOTAL) {
            assert(ok(hirsel_core_host_send_pair(ctx, key | 2, &data, &none, 0, 0, 0, 0)) == 1);
            if (busy_previous < BUSY_CONNS) {
                assert(recv(busy_peers[busy_previous], &byte, 1, 0) == 1);
                assert(send(busy_peers[busy_previous], "a", 1, MSG_NOSIGNAL) == 1);
            }
            busy_previous = idx;
        } else if (busy_served == BUSY_TOTAL) {
            for (unsigned i = 0; i < BUSY_CONNS; ++i) assert(!shutdown(busy_peers[i], SHUT_RDWR));
        }
    }
    leave(ctx, key);
    *result = 0;
    return 0;
}

static uint8_t busy_compute(Word ctx, Word *result, Word *input) {
    (void)input;
    while (busy_served < BUSY_TOTAL) {
        ((Word *)ctx)[2] = (Word)-1;
        assert(!hirsel_core_step_out(ctx, 0));
        if (busy_served - busy_turn > busy_gap) busy_gap = busy_served - busy_turn;
        busy_turn = busy_served;
    }
    *result = 0;
    return 0;
}

static uint8_t compute_beside_sockets(Word ctx, Word cfg, Word out) {
    (void)out;
    uint16_t port;
    int accepting = listener(&port), on = 1;
    busy_served = busy_turn = busy_gap = 0;
    busy_previous = BUSY_CONNS;
    Word tasks[BUSY_CONNS + 1], res = 0;
    for (unsigned i = 0; i < BUSY_CONNS; ++i) {
        busy_keys[i] = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        busy_peers[i] = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
        assert(busy_peers[i] >= 0 && !setsockopt(busy_peers[i], IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
        assert(send(busy_peers[i], "a", 1, MSG_NOSIGNAL) == 1);
    }
    close(accepting);
    for (Word i = 0; i <= BUSY_CONNS; ++i) {
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &i, i < BUSY_CONNS ? busy_socket : busy_compute, words, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    for (unsigned i = 0; i <= BUSY_CONNS; ++i) {
        Join j = hirsel_core_join(ctx, tasks[i], &res, 0);
        assert(!j.kind && !j.status && !j.causes);
    }
    for (unsigned i = 0; i < BUSY_CONNS; ++i) close(busy_peers[i]);
    if (busy_gap > BUSY_GAP) {
        fprintf(stderr, "compute_beside_sockets: %u services without a computing turn (want <= %u)\n", busy_gap, BUSY_GAP);
        abort();
    }
    assert(!hirsel_core_live_sockets(cfg));
    return 0;
}

static Word fw_sock_key;
static int fw_peer_fd;
static atomic_uint fw_parked, fw_woke;
static unsigned fw_windows;
static bool fw_use_work;

static uint8_t fw_socket_waiter(Word ctx, Word *result, Word *input) {
    (void)input;
    ok(hirsel_core_net_split(ctx, fw_sock_key, 0));
    atomic_store(&fw_parked, 1);
    char b = 0;
    Buffer buf = {&b, 0, 1};
    assert(ok(hirsel_core_host_recv_bounded(ctx, fw_sock_key | 1, &buf, 1, 1, 3, nanos() + 10000000000, 0)) == 1);
    assert(b == 'x');
    atomic_store(&fw_woke, 1);
    leave(ctx, fw_sock_key);
    *result = 0;
    return 0;
}

static uint8_t fw_compute_child(Word ctx, Word *result, Word *input) {
    (void)input;
    assert(send(fw_peer_fd, "x", 1, MSG_NOSIGNAL) == 1);
    unsigned w = 0;
    while (w < 32 && !atomic_load(&fw_woke)) {
        ++w;
        if (fw_use_work) {
            assert(!hirsel_core_work_steps(ctx, 65536, 0, 0, 0));
        } else {
            ((Word *)ctx)[2] = (Word)-1;
            assert(!hirsel_core_step_out(ctx, 0));
        }
    }
    fw_windows = w;
    *result = 0;
    return 0;
}

static Channel spent_ch0, spent_ch1;
static unsigned spent_p0_full, spent_p1_ran, spent_u_before_p1, spent_u_done;
static atomic_uint spent_ready;

static uint8_t spent_p0(Word ctx, Word *result, Word *input) {
    (void)input;
    atomic_fetch_add(&spent_ready, 1);
    Word v = 0;
    assert(hirsel_core_receive(ctx, spent_ch0.receiver, &v, 0).kind == 1);
    if (spent_p0_full) {
        ((Word *)ctx)[2] = (Word)-1;
        assert(!hirsel_core_step_out(ctx, 0));
    } else {
        hirsel_core_direct_yield(ctx);
    }
    *result = 0;
    return 0;
}

static uint8_t spent_p1(Word ctx, Word *result, Word *input) {
    (void)input;
    atomic_fetch_add(&spent_ready, 1);
    Word v = 0;
    assert(hirsel_core_receive(ctx, spent_ch1.receiver, &v, 0).kind == 1);
    spent_p1_ran = 1;
    *result = 0;
    return 0;
}

static uint8_t spent_unpromoted(Word ctx, Word *result, Word *input) {
    (void)input;
    spent_u_before_p1 = !spent_p1_ran;
    if (spent_p0_full) {
        // An unpromoted sibling spending a full window must yield to P1 on the next turn.
        unsigned w = 0;
        while (w < 8 && !spent_p1_ran) {
            ++w;
            ((Word *)ctx)[2] = (Word)-1;
            assert(!hirsel_core_step_out(ctx, 0));
        }
        assert(spent_p1_ran && w == 1);
    }
    spent_u_done = 1;
    *result = 0;
    return 0;
}

static void check_spent_bound(Word ctx, unsigned full_window) {
    spent_ch0 = hirsel_core_channel_new(ctx, 1, words.input, 0);
    spent_ch1 = hirsel_core_channel_new(ctx, 1, words.input, 0);
    assert(spent_ch0.sender && spent_ch1.sender);
    spent_p0_full = full_window;
    spent_p1_ran = 0;
    spent_u_before_p1 = 0;
    spent_u_done = 0;
    atomic_store(&spent_ready, 0);
    Word zero = 0, res = 0;
    Spawn s0 = hirsel_core_spawn(ctx, 10, 65536, &zero, spent_p0, words, 0);
    Spawn s1 = hirsel_core_spawn(ctx, 10, 65536, &zero, spent_p1, words, 0);
    assert(s0.task && s1.task);
    while (atomic_load(&spent_ready) < 2) hirsel_core_direct_yield(ctx);
    for (unsigned t = 0; t < 4; ++t) hirsel_core_direct_yield(ctx);
    // Spawn unpromoted sibling U at tail, then promote P0 and P1 ahead of U.
    Spawn su = hirsel_core_spawn(ctx, 10, 65536, &zero, spent_unpromoted, words, 0);
    assert(su.task);
    Word tok = 1;
    assert(hirsel_core_send(ctx, spent_ch0.sender, &tok, 0).kind == 1);
    assert(hirsel_core_send(ctx, spent_ch1.sender, &tok, 0).kind == 1);
    Join j = hirsel_core_join(ctx, s0.task, &res, 0);
    assert(!j.kind && !j.status && !j.causes);
    j = hirsel_core_join(ctx, s1.task, &res, 0);
    assert(!j.kind && !j.status && !j.causes);
    j = hirsel_core_join(ctx, su.task, &res, 0);
    assert(!j.kind && !j.status && !j.causes);
    assert(spent_p1_ran && spent_u_done);
    if (spent_u_before_p1 != full_window) {
        fprintf(stderr, "check_spent_bound(full=%u): u_before_p1=%u (expected %u)\n",
                full_window, spent_u_before_p1, full_window);
        abort();
    }
    hirsel_core_sender_drop(spent_ch0.sender);
    hirsel_core_sender_drop(spent_ch1.sender);
    assert(!hirsel_core_receiver_drop(ctx, spent_ch0.receiver));
    assert(!hirsel_core_receiver_drop(ctx, spent_ch1.receiver));
}

static uint8_t full_window_poll_count(Word ctx, Word cfg, Word out) {
    (void)out;
    uint16_t port;
    int accepting = listener(&port);
    int on = 1;
    Word zero = 0, res = 0;

    // A & B: computing child task (step_out and work_steps) beside a parked socket.
    for (int mode = 0; mode < 2; ++mode) {
        fw_use_work = mode == 1;
        fw_sock_key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
        fw_peer_fd = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
        assert(fw_peer_fd >= 0 && !setsockopt(fw_peer_fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
        atomic_store(&fw_parked, 0);
        atomic_store(&fw_woke, 0);
        fw_windows = 0;
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &zero, fw_socket_waiter, words, 0);
        assert(s.task && !s.status);
        while (!atomic_load(&fw_parked)) hirsel_core_direct_yield(ctx);
        for (unsigned t = 0; t < 4; ++t) hirsel_core_direct_yield(ctx);
        Spawn c = hirsel_core_spawn(ctx, 10, 65536, &zero, fw_compute_child, words, 0);
        assert(c.task && !c.status);
        Join j = hirsel_core_join(ctx, c.task, &res, 0);
        assert(!j.kind && !j.status && !j.causes);
        j = hirsel_core_join(ctx, s.task, &res, 0);
        assert(!j.kind && !j.status && !j.causes);
        close(fw_peer_fd);
        if (fw_windows > 2) {
            fprintf(stderr, "full_window_poll_count(child mode=%d): windows=%u (want <= 2)\n", mode, fw_windows);
            abort();
        }
    }

    // C: computing root task (cx.task == 0) beside a parked socket.
    fw_sock_key = ok(hirsel_core_host_connect(ctx, 2, 0, 0, HOST, port, 0, 0, 0, 0));
    fw_peer_fd = accept4(accepting, NULL, NULL, SOCK_CLOEXEC);
    assert(fw_peer_fd >= 0 && !setsockopt(fw_peer_fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
    atomic_store(&fw_parked, 0);
    atomic_store(&fw_woke, 0);
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &zero, fw_socket_waiter, words, 0);
    assert(s.task && !s.status);
    while (!atomic_load(&fw_parked)) hirsel_core_direct_yield(ctx);
    for (unsigned t = 0; t < 4; ++t) hirsel_core_direct_yield(ctx);
    assert(send(fw_peer_fd, "x", 1, MSG_NOSIGNAL) == 1);
    unsigned root_w = 0;
    while (root_w < 32 && !atomic_load(&fw_woke)) {
        ++root_w;
        ((Word *)ctx)[2] = (Word)-1;
        assert(!hirsel_core_step_out(ctx, 0));
    }
    Join j = hirsel_core_join(ctx, s.task, &res, 0);
    assert(!j.kind && !j.status && !j.causes);
    close(fw_peer_fd);
    close(accepting);
    if (root_w != 1) {
        fprintf(stderr, "full_window_poll_count(root): windows=%u (want 1)\n", root_w);
        abort();
    }

    // D: IdleTask.spent boundary for promoted channel wakes (< 16384 vs full 65536 window).
    check_spent_bound(ctx, 0);
    check_spent_bound(ctx, 1);

    assert(!hirsel_core_live_sockets(cfg));
    return 0;
}

int main(void) {
    Word grants[] = {9, 0, 1, 0, 2, 0};
    Word rules[][11] = {{0, 0, HOST, 32 | (1UL << 16) | (65535UL << 32)},
                        {1, 0, HOST, 32 | (1UL << 16) | (65535UL << 32)},
                        {6, 0, HOST, 32 | (1UL << 16) | (65535UL << 32)},
                        {7, 0, HOST, 32 | (1UL << 16) | (65535UL << 32)}};
    Word input[40] = {67108864, [5]=518, [7]=(Word)grants, [8]=3, [9]=(Word)rules, [10]=4, [35]=UNITS};
    Word single[40] = {67108864, [5]=518, [7]=(Word)grants, [8]=3, [9]=(Word)rules, [10]=4};
    assert(!hirsel_core_os_run(input, 0, one_edge));
    assert(!hirsel_core_os_run(input, 0, burst_cohort_fairness));
    assert(!hirsel_core_os_run(single, 0, even_socket_service));
    assert(!hirsel_core_os_run(single, 0, socket_ahead_of_compute));
    assert(!hirsel_core_os_run(single, 0, compute_beside_sockets));
    assert(!hirsel_core_os_run(single, 0, full_window_poll_count));
    assert(!hirsel_core_os_run(input, 0, exercise));
    ended(left_open);
    closed(left_open);
    puts("Sockets split, passed, dropped and reused across units; retired designations stay refused. Parked group members receive every packet and burst cohorts stay fair");
}
