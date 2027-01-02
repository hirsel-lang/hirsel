#define _GNU_SOURCE
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, void *, uint8_t, Word);
extern Outcome hirsel_core_host_connect(Word, Word, uint8_t, Word, Word, uint16_t, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_live_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern Outcome hirsel_core_provide_net(Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);
#include <arpa/inet.h>
#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>
#include <linux/net_tstamp.h>
#include <netinet/tcp.h>

typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
typedef struct { Word first, second; } Pair;
typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern void hirsel_core_cancel(Word, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_shared_pending(Word);
extern Word hirsel_core_io_take(Word, Word *, bool, bool);
extern Word __real_hirsel_core_io_watch(Word, Word, Word, Word, Word, Word);
extern void __real_hirsel_core_io_unwatch(Word, Word);
extern Word __real_hirsel_core_host_poll(Word, Word, Word);
extern Word __real_hirsel_core_host_recv(Word, Word, Word, Word);
extern Word __real_hirsel_core_host_close(Word);
extern Word __real_hirsel_core_shared_poll(Word, Word);
extern Word __real_hirsel_core_dest_id(void);
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern uint8_t hirsel_core_try_receive(Word, Word *);
extern uint8_t hirsel_core_try_send(Word, Word *);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Channel hirsel_core_conn_new(Word, Word, Word, Word *, Word, Word);
extern Transfer hirsel_core_conn_send(Word, Word, Word *, Word, bool);
extern Pair hirsel_core_conn_receive(Word, Word, Word *, Word, bool);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern void hirsel_core_free(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Outcome hirsel_core_host_shared_receive(Word, Word, Word, Word);
extern uint8_t hirsel_core_channel_kind(Word);

#define PARKED 221
#define OTHER(code) (8 | (Word)(code) << 32)
#define UNSUPPORTED OTHER(0x40000002)
#define IO(mode, ...) hirsel_core_host_io(ctx, 221, set, (Word[]){__VA_ARGS__}, mode, 0)
#define EMPTY(mode) hirsel_core_host_io(ctx, 221, set, NULL, mode, 0)
#define GOOD(mode, ...) assert(ok(IO(mode, __VA_ARGS__)) == 0)
static const Value word = {8, 8, 8, 0};
static Word ok(Outcome r) {
    if (r.error || r.status) fprintf(stderr, "unexpected error %lx status %u\n", r.error, r.status);
    assert(!r.error && !r.status);
    return r.value;
}

static void pair(Outcome r, Word name, Word n) {
    assert(ok(r) == name && r.written == n);
}

static uint8_t step(Word ctx, Word *result, Word *input) {
    (void)ctx;
    *result = *input;
    return 0;
}

static void turn(Word ctx) {
    Word value = 5, done = 0;
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &value, step, (Layout){word,word}, 0);
    assert(!s.status && s.task);
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.kind && !j.status && !j.causes && done == 5);
}

static void channel_kinds_and_layout(Word ctx, Word set) {
    Word cross[] = {8, 0, 0};
    Channel plain8 = hirsel_core_channel_new(ctx, 3, word, 0);
    Channel plain16 = hirsel_core_channel_new(ctx, 2, (Value){16, 8, 16, 0}, 0);
    Channel conn = hirsel_core_conn_new(ctx, 2, 777, cross, 8, 0);
    assert(plain8.sender && !plain8.status);
    assert(plain16.sender && !plain16.status);
    assert(conn.sender && !conn.status);

    // Kernel channel kind accessor distinguishes null, note, plain, and connection channels.
    assert(hirsel_core_channel_kind(0) == 0);
    assert(hirsel_core_channel_kind(plain8.sender) == 1);
    assert(hirsel_core_channel_kind(plain16.sender) == 2);
    assert(hirsel_core_channel_kind(conn.sender) == 3);

    // SharedReceive note-channel binding rejects null, non-word plain channels, and connections.
    Outcome r = hirsel_core_host_shared_receive(ctx, 0, 1, 0);
    assert(r.error == 1 && !r.value && !r.status);
    r = hirsel_core_host_shared_receive(ctx, plain16.sender, 1, 0);
    assert(r.error == 1 && !r.value && !r.status);
    r = hirsel_core_host_shared_receive(ctx, conn.sender, 1, 0);
    assert(r.error == 1 && !r.value && !r.status);

    // Parked-set binding uses the same note_channel check.
    r = hirsel_core_host_io(ctx, 221, 0, (Word[]){1, 1}, 25, 0);
    assert(r.error == 1 && !r.value && !r.status);
    r = hirsel_core_host_io(ctx, 221, plain16.sender, (Word[]){1, 1}, 25, 0);
    assert(r.error == 1 && !r.value && !r.status);
    r = hirsel_core_host_io(ctx, 221, conn.sender, (Word[]){1, 1}, 25, 0);
    assert(r.error == 1 && !r.value && !r.status);

    // Local inbox-watch (21) and room-wait (22) reject null and plain channels.
    assert(IO(21, 0, 91).error == OTHER(22));
    assert(IO(21, plain8.receiver, 92).error == OTHER(22));
    assert(IO(21, plain16.receiver, 93).error == OTHER(22));
    assert(IO(22, 0, 8, 94).error == OTHER(22));
    assert(IO(22, plain8.sender, 8, 95).error == OTHER(22));
    assert(IO(22, plain16.sender, 8, 96).error == OTHER(22));

    // Compiler-pinned PlainChannel offsets (16, 24, 40, 48, items at +128).
    Word *pw = (Word *)plain8.sender;
    assert(pw[2] == 3 && pw[3] == 8 && pw[5] == 0 && pw[6] == 0);
    Word a = 0x111, b = 0x222, c = 0x333, d = 0x444, got = 0;
    assert(!hirsel_core_try_send(plain8.sender, &a));
    assert(!hirsel_core_try_send(plain8.sender, &b));
    assert(pw[5] == 2 && pw[6] == 2);
    assert(*(Word *)(plain8.sender + 128) == a && *(Word *)(plain8.sender + 136) == b);
    assert(!hirsel_core_try_receive(plain8.receiver, &got) && got == a);
    assert(!hirsel_core_try_send(plain8.sender, &c));
    assert(!hirsel_core_try_send(plain8.sender, &d));
    assert(pw[5] == 3 && pw[6] == 1);
    assert(*(Word *)(plain8.sender + 128) == d);

    // ConnChannel places `limit` at offset 48 (no stale zero `tail`) and wraps via (head + depth).
    Word *cw = (Word *)conn.sender;
    assert(cw[2] == 2 && cw[6] == 777);
    assert(!hirsel_core_conn_send(ctx, conn.sender, &a, 0, false).kind);
    assert(!hirsel_core_conn_send(ctx, conn.sender, &b, 0, false).kind);
    assert(cw[5] == 2 && cw[6] == 777);
    assert(!hirsel_core_conn_receive(ctx, conn.receiver, &got, 0, false).first && got == a);
    assert(!hirsel_core_conn_send(ctx, conn.sender, &c, 0, false).kind);
    assert(cw[5] == 2 && cw[6] == 777);
    assert(!hirsel_core_conn_receive(ctx, conn.receiver, &got, 0, false).first && got == b);
    assert(!hirsel_core_conn_receive(ctx, conn.receiver, &got, 0, false).first && got == c);
    assert(cw[5] == 0 && cw[6] == 777);

    hirsel_core_sender_drop(plain8.sender);
    assert(!hirsel_core_receiver_drop(ctx, plain8.receiver));
    hirsel_core_sender_drop(plain16.sender);
    assert(!hirsel_core_receiver_drop(ctx, plain16.receiver));
    hirsel_core_client_drop(ctx, conn.sender);
    assert(!hirsel_core_inbox_drop(ctx, conn.receiver));
}

static void connections(Word ctx, Word set, Channel ch) {
    Word cross[] = {8, 0, 0}, value = 99;
    Channel c = hirsel_core_conn_new(ctx, 1, 16, cross, 8, 0);
    assert(c.sender && !c.status);
    GOOD(21, c.receiver, 31);
    assert(EMPTY(20).error == 6);
    GOOD(21, c.receiver, 32);
    assert(!hirsel_core_conn_send(ctx, c.sender, &value, 0, false).kind);
    // Full channel defers the note. A scheduler turn must retry it.
    assert(!hirsel_core_try_send(ch.sender, &value));
    turn(ctx);
    Word out = 0;
    assert(!hirsel_core_try_receive(ch.receiver, &out) && out == 99);
    assert(hirsel_core_receive(ctx, ch.receiver, &out, 0).kind == 1 && out == 77);
    turn(ctx);
    assert(hirsel_core_try_receive(ch.receiver, &out) == 1);
    pair(EMPTY(20), 32, 0);
    assert(EMPTY(20).error == 6);
    GOOD(22, c.sender, 999, 33);
    assert(EMPTY(20).error == 6);
    assert(!hirsel_core_conn_receive(ctx, c.receiver, &out, 0, false).first && out == 99);
    assert(hirsel_core_conn_send(ctx, c.sender, &value, 0, false).kind == 2);
    pair(EMPTY(20), 33, 0);
    assert(EMPTY(20).error == 6);
    assert(!hirsel_core_conn_send(ctx, c.sender, &value, 0, false).kind);
    GOOD(22, c.sender, 2, 34);
    GOOD(23, 34);
    GOOD(23, 34);
    assert(!hirsel_core_conn_receive(ctx, c.receiver, &out, 0, false).first);
    assert(EMPTY(20).error == 6);
    GOOD(21, c.receiver, 35);
    hirsel_core_client_drop(ctx, c.sender);
    pair(EMPTY(20), 35, 0);
    GOOD(21, c.receiver, 36);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    assert(EMPTY(20).error == 6);
}

static int peer(Word ctx, Outcome *halves, int *fd) {
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(listener >= 0 && !bind(listener, (void *)&addr, len) && !listen(listener, 1));
    assert(!getsockname(listener, (void *)&addr, &len));
    Word sock = ok(hirsel_core_host_connect(ctx, 2, 0, 0, 0x7f000001, ntohs(addr.sin_port), 0, 0, 0, 0));
    int other = accept(listener, NULL, NULL);
    assert(other >= 0);
    close(listener);
    // Finding the program's end by address lets the probe set Linux options
    // without introducing a shell import for configuring a test fixture.
    struct sockaddr_in near, far, here;
    assert(!getpeername(other, (void *)&addr, &len) && !getsockname(other, (void *)&here, &len));
    for (*fd = 3;; ++*fd) {
        assert(*fd < 1024);
        socklen_t a = sizeof near, b = sizeof far;
        if (!getsockname(*fd, (void *)&near, &a) && near.sin_family == AF_INET
            && near.sin_port == addr.sin_port && !getpeername(*fd, (void *)&far, &b)
            && far.sin_port == here.sin_port) break;
    }
    *halves = hirsel_core_net_split(ctx, sock, 0);
    assert(ok(*halves) && halves->written);
    return other;
}

static void unread_socket(Word ctx) {
    Outcome halves;
    int fd;
    int other = peer(ctx, &halves, &fd);
    Word sock = ok(hirsel_core_net_join(ctx, halves.value, halves.written, 0));
    Word row[] = {0, 4, 0, 0}, cross[] = {8, (Word)row, 1};
    Channel c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    assert(!hirsel_core_conn_send(ctx, c.sender, &sock, 0, false).kind);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    struct pollfd read_end = {other, POLLIN, 0};
    char ch;
    assert(poll(&read_end, 1, 2000) == 1 && recv(other, &ch, 1, MSG_DONTWAIT) == 0);
    hirsel_core_client_drop(ctx, c.sender);
    close(other);
}

static void preexisting_ready(Word ctx, Word set) {
    Outcome halves;
    int fd;
    int other = peer(ctx, &halves, &fd);
    hirsel_core_socket_drop(ctx, halves.written);
    assert(write(other, "ready", 5) == 5);
    GOOD(1, halves.value, 52);
    char data[8] = {0};
    Buffer buf = {data, 0, sizeof data};
    pair(IO(6, (Word)&buf), 52, 5);
    assert(buf.len == 5 && !memcmp(data, "ready", 5));
    GOOD(4, 52);
    close(other);
}

// A take gives one ready connection and sends it to the back while it still has
// bytes. So a connection that becomes ready waits for at most one read of each of
// the others, however long they stay busy and though this loop never waits.
static void busy_and_quiet(Word ctx, Word set) {
    enum { BUSY = 3, FIRST = 60, MEMBERS = BUSY + 1, ROUNDS = 32 };
    static const char many[65536];
    int others[MEMBERS], fd;
    char data[16];
    Buffer buf = {data, 0, sizeof data};
    for (Word i = 0; i < MEMBERS; ++i) {
        Outcome halves;
        others[i] = peer(ctx, &halves, &fd);
        hirsel_core_socket_drop(ctx, halves.written);
        GOOD(1, halves.value, FIRST + i);
        assert(EMPTY(20).error == 6);
    }
    struct pollfd reader = {fd, POLLIN, 0};
    int quiet = others[BUSY];
    for (int deep = 0; deep < 2; ++deep) {
        for (int i = 0; i < BUSY; ++i) {
            Word n = deep ? sizeof many : 1;
            assert(write(others[i], many, n) == (ssize_t)n);
        }
        for (int round = 0; round < ROUNDS; ++round) {
            for (int early = 0; early < round % MEMBERS; ++early) {
                buf.len = 0;
                Word name = ok(IO(6, (Word)&buf)) - FIRST;
                assert(name < BUSY);
                if (!deep) assert(write(others[name], many, 1) == 1);
            }
            assert(write(quiet, "q", 1) == 1 && poll(&reader, 1, 2000) == 1);
            int waited = 0;
            for (Word name = 0; name != BUSY; ++waited) {
                assert(waited < MEMBERS);
                buf.len = 0;
                name = ok(IO(6, (Word)&buf)) - FIRST;
                if (!deep && name < BUSY) assert(write(others[name], many, 1) == 1);
            }
            assert(buf.len == 1 && data[0] == 'q');
        }
    }
    for (Word i = 0; i < MEMBERS; ++i) {
        GOOD(4, FIRST + i);
        close(others[i]);
    }
}

static uint8_t sends(Word ctx, Word *result, Word *input) {
    (void)ctx;
    assert(write((int)*input, "x", 1) == 1);
    *result = 0;
    return 0;
}

// A read stops at an urgent mark, so a short read can leave bytes behind it that no
// further event reports.
static void urgent_mark(Word ctx, Word set) {
    Outcome halves;
    int fd;
    int other = peer(ctx, &halves, &fd);
    char data[8];
    Buffer buf = {data, 0, sizeof data};
    Word input = (Word)other, done;
    alarm(10);
    for (int shared = 0; shared < 2; ++shared) {
        if (shared) {
            hirsel_core_socket_drop(ctx, halves.written);
            GOOD(1, halves.value, 53);
            assert(EMPTY(20).error == 6);
        } else {
            Spawn s = hirsel_core_spawn(ctx, 10, 4096, &input, sends, (Layout){word,word}, 0);
            assert(!s.status && s.task);
            assert(ok(hirsel_core_live_recv_bounded(ctx, halves.value, &buf, 8, 0, 0, 0, 0)) == 1);
            assert(!hirsel_core_join(ctx, s.task, &done, 0).kind);
        }
        assert(write(other, "ab", 2) == 2 && send(other, "!", 1, MSG_OOB) == 1);
        assert(write(other, "cd", 2) == 2);
        int unsent = 1;
        while (unsent) assert(!ioctl(other, TIOCOUTQ, &unsent) && !sched_yield());
        turn(ctx);
        buf.len = 0;
        for (Word before = 0; buf.len < 4; before = buf.len) {
            if (shared) pair(IO(6, (Word)&buf), 53, 2);
            else assert(ok(hirsel_core_live_recv_bounded(ctx, halves.value, &buf, 8, 0, 0, 0, 0)));
            assert(buf.len == before + 2);
        }
        assert(!memcmp(data, "abcd", 4));
    }
    alarm(0);
    GOOD(4, 53);
    close(other);
}

static void blocked_writer(Word ctx, Word set, Channel ch) {
    Outcome halves;
    int fd;
    int other = peer(ctx, &halves, &fd);
    hirsel_core_socket_drop(ctx, halves.value);
    GOOD(10, halves.written, 42);
    char data[65536] = {0};
    Buffer chunk = {data, sizeof data, sizeof data}, empty = {0};
    Word sent = 0, note = 9;
    for (;;) {
        Outcome r = IO(14, 42, (Word)&chunk, (Word)&chunk);
        if (r.error == 6) break;
        assert(ok(r));
        sent += r.value;
    }
    assert(sent && EMPTY(20).error == 6);
    assert(!hirsel_core_try_send(ch.sender, &note));
    while (sent) {
        ssize_t n = read(other, data, sizeof data);
        assert(n > 0 && (Word)n <= sent);
        sent -= n;
    }
    struct pollfd writer = {fd, POLLOUT, 0};
    assert(poll(&writer, 1, 2000) == 1 && (writer.revents & POLLOUT));
    turn(ctx);
    assert(!hirsel_core_try_receive(ch.receiver, &note) && note == 9);
    assert(hirsel_core_receive(ctx, ch.receiver, &note, 0).kind == 1 && note == 77);
    pair(EMPTY(20), 42, 0);
    assert(EMPTY(20).error == 6);
    assert(ok(IO(14, 42, (Word)&chunk, (Word)&empty)));
    GOOD(11, 42);
    close(other);
}

// The owner drains the set but leaves its note in the channel. The next note then has
// no room. The unit must still sleep, or it never hears that a connect has finished,
// and the note must follow once the owner has read the first one.
static void unread_note(Word ctx, Word set, Channel ch) {
    Outcome halves, late;
    int fd, spare;
    int other = peer(ctx, &halves, &fd);
    hirsel_core_socket_drop(ctx, halves.written);
    GOOD(1, halves.value, 51);
    char data[8];
    Buffer buf = {data, 0, sizeof data};
    struct pollfd reader = {fd, POLLIN, 0};
    for (int i = 0; i < 2; ++i) {
        assert(write(other, i ? "b" : "a", 1) == 1 && poll(&reader, 1, 2000) == 1);
        assert(EMPTY(20).error == 6);
        turn(ctx);
        if (i == 0) {
            pair(IO(6, (Word)&buf), 51, 1);
            assert(IO(6, (Word)&buf).error == 6);
        }
    }
    alarm(10);
    int second = peer(ctx, &late, &spare);
    Word note = 0;
    assert(!hirsel_core_try_receive(ch.receiver, &note) && note == 77);
    note = 0;
    assert(hirsel_core_receive(ctx, ch.receiver, &note, 0).kind == 1 && note == 77);
    alarm(0);
    pair(IO(6, (Word)&buf), 51, 1);
    assert(buf.len == 2 && !memcmp(data, "ab", 2) && IO(6, (Word)&buf).error == 6);
    GOOD(4, 51);
    hirsel_core_socket_drop(ctx, late.value);
    hirsel_core_socket_drop(ctx, late.written);
    close(other);
    close(second);
}

static void live(Word ctx, Word set) {
    Outcome a, b;
    int fd, other;
    int left = peer(ctx, &a, &fd), right = peer(ctx, &b, &other);
    GOOD(2, a.value, 1, 0);
    GOOD(2, b.value, 2, 8);
    GOOD(10, a.written, 1);
    GOOD(10, b.written, 2);
    assert(hirsel_core_net_join(ctx, a.value, a.written, 0).error);
    assert(write(left, "abcd", 4) == 4 && write(right, "xy", 2) == 2);
    char data[24] = {0};
    Buffer buf = {data, 0, 1};
    Word names[2], info[13], rx[2] = {99,99}, tx[3];
    Buffer keys = {names, 0, 1};
    pair(IO(7, (Word)&keys), 1, 0);
    assert(names[0] == 2 && IO(7, (Word)&keys).error == 14);
    GOOD(3, 1, 2);
    keys.len = 0;
    pair(IO(7, (Word)&keys), 1, 1);
    assert(names[0] == 2);
    assert(IO(8, 3, (Word)&buf).error == OTHER(2));
    pair(IO(8, 1, (Word)&buf), 1, 1);
    assert(IO(6, (Word)&buf).error == 14);
    buf.cap = sizeof data;
    pair(IO(9, (Word)&buf, (Word)rx), 2, 2);
    assert(!rx[0] && !rx[1]);
    pair(IO(6, (Word)&buf), 1, 1);
    assert(IO(6, (Word)&buf).error == 6);
    GOOD(3, 1, 2);
    pair(IO(6, (Word)&buf), 1, 2);
    assert(buf.len == 6 && !memcmp(data, "axybcd", 6));
    unsigned char raw[232];
    socklen_t len = sizeof raw;
    assert(!getsockopt(fd, IPPROTO_TCP, TCP_INFO, raw, &len));
    Outcome metrics = IO(18, 1, (Word)info);
#if defined(__aarch64__)
    if (len == 4) {
        // QEMU user-mode can expose only a single word of TCP_INFO.
        printf("TCP_INFO returned %u bytes, checking short-reply refusal\n", len);
        assert(metrics.error == UNSUPPORTED);
    } else
#endif
    {
        assert(len >= 104 && !ok(metrics) && !(info[0] & 255) && (info[2] >> 32));
    }
    Buffer x = {"pre",3,3}, y = {"fix",3,3};
    assert(IO(19, 1, (Word)&x, (Word)&y).error == OTHER(22));
    assert(IO(15, 1, (Word)&x, (Word)&y).error == OTHER(22));
    assert(IO(16, (Word)tx).error == 6 && !ok(EMPTY(17)));
    assert(ok(IO(14, 1, (Word)&x, (Word)&y)) == 6);
    assert(recv(left, data, 6, MSG_WAITALL) == 6 && !memcmp(data, "prefix", 6));
    assert(ok(IO(5, 1, (Word)&buf)) == a.value && buf.len == 6);
    assert(ok(IO(13, 1)) == a.written);
    Word joined = ok(hirsel_core_net_join(ctx, a.value, a.written, 0));
    hirsel_core_socket_drop(ctx, joined);
    close(left);
    GOOD(12, 2);
    assert(!read(right, data, 1));
    assert(IO(11, 2).error == OTHER(2));
    GOOD(3, 2, 0);
    close(right);
    assert(IO(6, (Word)&buf).error == 6);
    GOOD(3, 2, 1);
    pair(IO(6, (Word)&buf), 2, 0);
    assert(IO(6, (Word)&buf).error == 6 && IO(5, 2, (Word)&buf).error == 5);
    assert(IO(4, 2).error == OTHER(2));
    left = peer(ctx, &a, &fd);
    right = peer(ctx, &b, &other);
    GOOD(1, a.value, 8);
    assert(IO(1, b.value, 8).error == OTHER(22));
    // A half of a process pipe is no socket.
    assert(IO(1, 0xa000000000000401, 9).error == OTHER(22));
    assert(IO(10, 0xa000000000000402, 9).error == OTHER(22));
    assert(hirsel_core_net_join(ctx, b.value, b.written, 0).error);
    keys.len = 0;
    assert(IO(7, (Word)&keys).error == UNSUPPORTED && IO(3, 8, 1).error == OTHER(22));
    GOOD(4, 8);
    hirsel_core_socket_drop(ctx, a.written);
    hirsel_core_socket_drop(ctx, b.written);
    close(left);
    close(right);
}

// A caller that drops the answer to a failed credit must still learn that no event
// will come. No watch can cover a regular file, so one stands in for the socket here.
static void unwatchable(Word ctx, Word set) {
    Outcome a;
    int fd, other = peer(ctx, &a, &fd), kept = dup(fd);
    FILE *file = tmpfile();
    assert(kept >= 0 && file);
    GOOD(2, a.value, 1, 0);
    assert(dup2(fileno(file), fd) == fd);
    assert(IO(3, 1, 1).error == 1);
    char data[8];
    Buffer buf = {data, 0, sizeof data};
    pair(IO(6, (Word)&buf), 1, 0);
    assert(dup2(kept, fd) == fd && !close(kept) && !fclose(file));
    assert(IO(4, 1).error == 1);
    hirsel_core_socket_drop(ctx, a.written);
    close(other);
}

static void stamped(Word ctx, Word set) {
    Outcome halves;
    int fd;
    int other = peer(ctx, &halves, &fd);
    int flags = SOF_TIMESTAMPING_SOFTWARE | SOF_TIMESTAMPING_RX_SOFTWARE |
                SOF_TIMESTAMPING_TX_SOFTWARE | SOF_TIMESTAMPING_OPT_ID | SOF_TIMESTAMPING_OPT_TSONLY;
    int option_error = setsockopt(fd, SOL_SOCKET, SO_TIMESTAMPING, &flags, sizeof flags);
#if defined(__aarch64__)
    if (option_error) {
        assert(errno == ENOPROTOOPT);
        puts("SO_TIMESTAMPING unavailable, checking unstamped socket results");
    }
#else
    assert(!option_error);
#endif
    GOOD(1, halves.value, 42);
    GOOD(10, halves.written, 42);
    Buffer x = {"stamp",5,5}, y = {0};
    Word rx[2], tx[3];
    char data[5];
    Buffer buf = {data, 0, 5};
    Outcome sent = IO(15, 42, (Word)&x, (Word)&y);
    if (!option_error) pair(sent, 5, 4);
    else {
        assert(sent.error == OTHER(22));
        assert(ok(IO(14, 42, (Word)&x, (Word)&y)) == 5);
    }
    assert(recv(other, data, 5, MSG_WAITALL) == 5 && !memcmp(data, "stamp", 5));
    if (!option_error) {
        GOOD(16, (Word)tx);
        assert(tx[0] == 42 && tx[1] == (1UL << 32 | 4) && tx[2]);
    } else assert(IO(16, (Word)tx).error == 6);
    assert(write(other, "reply", 5) == 5);
    pair(IO(9, (Word)&buf, (Word)rx), 42, 5);
    assert(!memcmp(data, "reply", 5));
    if (!option_error) assert(rx[0] == 1 && rx[1]);
    else assert(!rx[0] && !rx[1]);
    GOOD(4, 42);
    GOOD(11, 42);
    close(other);
}

static _Atomic unsigned passes;
static struct { int fd, other; Word bytes; } later;

static void *late(void *unused) {
    static char sink[65536];
    nanosleep(&(struct timespec){.tv_nsec = 100000000}, NULL);
    if (!later.bytes) assert(write(later.fd, "late", 4) == 4);
    for (ssize_t n; later.bytes; later.bytes -= n)
        assert((n = read(later.other, sink, sizeof sink)) > 0);
    return unused;
}

static void wait_note(Word ctx, Channel ch) {
    Word note;
    assert(hirsel_core_receive(ctx, ch.receiver, &note, 0).kind == 1 && note == 77);
}

// A queued TX stamp makes the socket report an error until somebody takes it. The set must
// sleep through 100 ms without one and see the next, whether or not a send is blocked, and
// a reader must not take a stamp for data.
static void quiet_stamps(Word ctx, Word set, Channel ch) {
    Outcome halves;
    int flags = SOF_TIMESTAMPING_SOFTWARE | SOF_TIMESTAMPING_TX_SOFTWARE |
                SOF_TIMESTAMPING_OPT_ID | SOF_TIMESTAMPING_OPT_TSONLY;
    later.other = peer(ctx, &halves, &later.fd);
    if (setsockopt(later.fd, SOL_SOCKET, SO_TIMESTAMPING, &flags, sizeof flags)) {
        assert(errno == ENOPROTOOPT);
        hirsel_core_socket_drop(ctx, halves.value);
        hirsel_core_socket_drop(ctx, halves.written);
        close(later.other);
        return;
    }
    Word rx[2], tx[3], total = 0;
    static char block[65536];
    Buffer buf = {block, 0, sizeof block}, none = {0}, data = {block, sizeof block, sizeof block};
    GOOD(1, halves.value, 43);
    assert(write(later.fd, "early", 5) == 5);
    assert(IO(9, (Word)&buf, (Word)rx).error == 6);
    GOOD(10, halves.written, 43);
    GOOD(16, (Word)tx);
    assert(tx[0] == 43 && tx[1] == (1UL << 32 | 4));
    pthread_t thread;
    Word note;
    while (!hirsel_core_try_receive(ch.receiver, &note)) assert(note == 77);
    assert(IO(16, (Word)tx).error == 6);
    passes = 0;
    assert(!pthread_create(&thread, NULL, late, NULL));
    wait_note(ctx, ch);
    assert(passes < 100);
    GOOD(16, (Word)tx);
    assert(tx[0] == 43 && tx[1] == (1UL << 32 | 8) && !pthread_join(thread, NULL));
    Outcome sent;
    while (!(sent = IO(15, 43, (Word)&data, (Word)&none)).error) {
        total += ok(sent);
        while (!IO(16, (Word)tx).error);
    }
    assert(sent.error == 6 && total);
    later.bytes = total + 9;
    passes = 0;
    assert(!pthread_create(&thread, NULL, late, NULL));
    Outcome room;
    while ((room = EMPTY(20)).error == 6) {
        while (!IO(16, (Word)tx).error);
        wait_note(ctx, ch);
    }
    pair(room, 43, 0);
    assert(passes < 1000 && !pthread_join(thread, NULL));
    GOOD(4, 43);
    GOOD(11, 43);
    close(later.other);
}

static Word request(Word ctx, Word port, Word op) {
    Outcome r = hirsel_core_port_next(ctx, port, 0);
    Word id = ok(r);
    assert(id && r.written && ok(hirsel_core_call_word(ctx, id, 0, 0)) == op);
    if (op) assert(ok(hirsel_core_call_word(ctx, id, 1, 0)) == 71);
    return id;
}

static Word reply(Word ctx, Word port, Word id, Word tag, Word n) {
    return ok(hirsel_core_port_reply(ctx, port, id, tag, n, 0, 0, 0, 0, 0, 0));
}

static uint8_t connected(Word ctx, Word *result, Word *input) {
    assert(!reply(ctx, *input, request(ctx, *input, 0), 9, 71));
    *result = 1;
    return 0;
}

static uint8_t provider(Word ctx, Word *result, Word *input) {
    Word port = *input;
    connected(ctx, result, input);
    Word call = request(ctx, port, 36);
    Word info[13] = {0, 123};
    assert(ok(hirsel_core_port_fill(ctx, port, call, &(Buffer){info,104,104}, 0)) == 104);
    assert(!reply(ctx, port, call, 23, 0));
    return 0;
}

static void served_closed(Word ctx, Word set) {
    Outcome net = hirsel_core_provide_net(ctx, 1024, 0);
    Word port = net.written, done = 0;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, connected, (Layout){word,word}, 0);
    assert(!s.status && s.task);
    Word sock = ok(hirsel_core_host_connect(ctx, ok(net), 0, 0, 0x7f000001, 443, 0, 0, 0, 0));
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.kind && !j.status && !j.causes && done);
    Outcome halves = hirsel_core_net_split(ctx, sock, 0);
    GOOD(2, ok(halves), 9, 0);
    GOOD(10, halves.written, 9);
    // Close with the read held and the write still pending. Credit gates
    // the terminal read independently of the single write observation.
    request(ctx, port, 18);
    char byte;
    Buffer buf = {&byte,0,1}, x = {"x",1,1}, empty = {0};
    assert(IO(14, 9, (Word)&x, (Word)&empty).error == 6);
    hirsel_core_hostfile_drop(ctx, port);
    assert(IO(6, (Word)&buf).error == 6);
    pair(EMPTY(20), 9, 0);
    assert(EMPTY(20).error == 6);
    GOOD(3, 9, 1);
    pair(IO(6, (Word)&buf), 9, 0);
    assert(IO(6, (Word)&buf).error == 6 && IO(4, 9).error == 5);
    GOOD(11, 9);
}

static void served(Word ctx, Word set) {
    Outcome net = hirsel_core_provide_net(ctx, 1024, 0);
    Word port = net.written;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, provider, (Layout){word,word}, 0);
    assert(!s.status && s.task);
    Word sock = ok(hirsel_core_host_connect(ctx, ok(net), 0, 0, 0x7f000001, 443, 0, 0, 0, 0));
    Outcome halves = hirsel_core_net_split(ctx, sock, 0);
    GOOD(2, ok(halves), 9, 7);
    GOOD(10, halves.written, 9);
    assert(IO(12, 9).error == UNSUPPORTED);
    char bytes[16];
    Buffer buf = {bytes,0,16}, x = {"pre",3,3}, y = {"fix",3,3}, empty = {0};
    assert(IO(7, (Word)&buf).error == UNSUPPORTED);
    assert(!reply(ctx, port, request(ctx, port, 18), 0, 0));
    assert(IO(6, (Word)&buf).error == 6);
    Word call = request(ctx, port, 4);
    assert(ok(hirsel_core_call_word(ctx, call, 2, 0)) == 7);
    assert(ok(hirsel_core_port_fill(ctx, port, call, &x, 0)) == 3);
    GOOD(3, 9, 2);
    assert(reply(ctx, port, call, 3, 3) == 1);
    GOOD(3, 9, 5);
    assert(IO(6, (Word)&buf).error == 6);
    call = request(ctx, port, 4);
    assert(ok(hirsel_core_call_word(ctx, call, 2, 0)) == 5);
    assert(ok(hirsel_core_port_fill(ctx, port, call, &x, 0)) == 3);
    assert(!reply(ctx, port, call, 3, 3));
    GOOD(3, 9, 1);
    pair(IO(6, (Word)&buf), 9, 1);
    assert(bytes[0] == 'p' && IO(6, (Word)&buf).error == 6);
    assert(IO(14, 9, (Word)&x, (Word)&y).error == 6);
    call = request(ctx, port, 5);
    buf.len = 0;
    assert(!ok(hirsel_core_call_payload(ctx, call, 1, &buf, 0)));
    assert(buf.len == 6 && !memcmp(bytes, "prefix", 6));
    assert(!ok(IO(14, 9, (Word)&empty, (Word)&empty)));
    assert(reply(ctx, port, call, 3, 6) == 1);
    assert(IO(14, 9, (Word)&x, (Word)&y).error == 6);
    assert(!reply(ctx, port, request(ctx, port, 5), 3, 4));
    assert(IO(13, 9).error == 6 && IO(14, 9, (Word)&x, (Word)&y).error == 6);
    pair(EMPTY(20), 9, 4);
    assert(EMPTY(20).error == 6);
    Word info[13], done = 0;
    GOOD(18, 9, (Word)info);
    assert(info[1] == 123);
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.kind && !j.status && !j.causes && done);
    Buffer residual = {0};
    assert(ok(IO(5, 9, (Word)&residual)) == halves.value);
    assert(residual.len == 2 && !memcmp(residual.data, "re", 2));
    hirsel_core_free((Word)residual.data, 8);
    GOOD(1, halves.value, 9);
    call = request(ctx, port, 18);
    GOOD(4, 9);
    assert(reply(ctx, port, call, 0, 0) == 1);
    assert(!reply(ctx, port, request(ctx, port, 8), 0, 0));
    assert(IO(14, 9, (Word)&x, (Word)&y).error == 6);
    assert(!reply(ctx, port, request(ctx, port, 5), 1, 5));
    pair(EMPTY(20), 9, 0);
    assert(IO(14, 9, (Word)&x, (Word)&y).error == 5);
    GOOD(11, 9);
    assert(!reply(ctx, port, request(ctx, port, 8), 0, 0));
}

static Outcome parked(Word ctx, Word set, uint8_t mode, Word a, Word b, Word c) {
    return hirsel_core_host_io(ctx, PARKED, set, (Word[]){a, b, c}, mode, 0);
}

// Where a race can step in: around the new watch, the look that names the reason
// and the end of the watch, between a pass's clearing of its report and its poll, and
// between the look and the peek that tells an end from bytes before it.
typedef enum { NOWHERE, WATCHING, WATCHED, LOOKING, LOOKED, LEAVING, LEFT, POLLING, PEEKING } Point;
typedef enum { BYTES, END, RESET } Arrival;
static struct { Point at; void (*run)(void); } race;
static struct { Word ctx; int near, far, bytes; Arrival what; bool reported, local; } wire;
static unsigned closes[1024];
static unsigned looks;
static bool refuse_watch;

static void reach(Point at) {
    if (race.at != at) return;
    race.at = NOWHERE;
    race.run();
}

Word __wrap_hirsel_core_io_watch(Word ctx, Word ticket, Word fd, Word action, Word inbox, Word member) {
    reach(WATCHING);
    if (refuse_watch) return (Word)-ENOMEM;
    Word rc = __real_hirsel_core_io_watch(ctx, ticket, fd, action, inbox, member);
    reach(WATCHED);
    return rc;
}

void __wrap_hirsel_core_io_unwatch(Word ctx, Word ticket) {
    reach(LEAVING);
    __real_hirsel_core_io_unwatch(ctx, ticket);
    reach(LEFT);
}

Word __wrap_hirsel_core_host_poll(Word fds, Word count, Word millis) {
    bool look = count == 1 && !millis && ((struct pollfd *)fds)->fd == wire.near;
    if (look) {
        ++looks;
        reach(LOOKING);
    }
    Word rc = __real_hirsel_core_host_poll(fds, count, millis);
    if (look) reach(LOOKED);
    return rc;
}

Word __wrap_hirsel_core_host_recv(Word fd, Word data, Word n, Word flags) {
    if (flags & MSG_PEEK) reach(PEEKING);
    return __real_hirsel_core_host_recv(fd, data, n, flags);
}

Word __wrap_hirsel_core_host_close(Word fd) {
    if (fd < 1024) ++closes[fd];
    return __real_hirsel_core_host_close(fd);
}

Word __wrap_hirsel_core_shared_poll(Word ctx, Word pass) {
    if (pass == 1) {
        // Not `++`: its barrier would hide a missing one between the clearing and the poll.
        atomic_store_explicit(&passes, atomic_load_explicit(&passes, memory_order_relaxed) + 1,
                              memory_order_relaxed);
        reach(POLLING);
    }
    return __real_hirsel_core_shared_poll(ctx, pass);
}

static int door(uint16_t *port) {
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(listener >= 0 && !bind(listener, (void *)&addr, len) && !listen(listener, 4));
    assert(!getsockname(listener, (void *)&addr, &len));
    *port = ntohs(addr.sin_port);
    return listener;
}

// The program's descriptor for the connection whose other end is `far`.
static int opposite(int far) {
    struct sockaddr_in mine, theirs;
    socklen_t len = sizeof mine;
    assert(!getsockname(far, (void *)&mine, &len));
    for (int fd = 3; fd < 1024; ++fd) {
        len = sizeof theirs;
        if (!getpeername(fd, (void *)&theirs, &len) && theirs.sin_family == AF_INET
            && theirs.sin_port == mine.sin_port) return fd;
    }
    assert(!"no opposite end");
    return -1;
}

static void wired(Word ctx, int far) {
    wire.ctx = ctx;
    wire.far = far;
    wire.near = opposite(far);
    wire.bytes = 0;
    wire.local = false;
    closes[wire.near] = 0;
}

static Word dialled(Word ctx, int listener, uint16_t port) {
    Word sock = ok(hirsel_core_host_connect(ctx, 2, 0, 0, 0x7f000001, port, 0, 0, 0, 0));
    int far = accept(listener, NULL, NULL);
    assert(far >= 0);
    wired(ctx, far);
    return sock;
}

static Word whole(Word ctx, int *other) {
    uint16_t port;
    int listener = door(&port);
    Word sock = dialled(ctx, listener, port);
    close(listener);
    *other = wire.far;
    return sock;
}

// The socket still holds `unread`. Its peer reads what it sends, then the end.
static void usable(Word ctx, Word sock, int other, const char *unread) {
    Outcome halves = hirsel_core_net_split(ctx, sock, 0);
    assert(ok(halves) && halves.written);
    if (*unread) {
        char byte[2] = {0};
        Buffer in = {byte, 0, 1};
        ok(hirsel_core_live_recv_bounded(ctx, halves.value, &in, 1, 0, 0, 0, 0));
        assert(in.len == 1 && !strcmp(byte, unread));
    }
    Word set = 0;
    Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(ch.sender && !ch.status);
    set = ch.sender;
    set = ok(IO(0, 5));
    GOOD(10, halves.written, 1);
    char data[] = "ok", got[3] = {0};
    Buffer text = {data, 2, 2}, none = {0};
    assert(ok(IO(14, 1, (Word)&text, (Word)&none)) == 2);
    struct pollfd ready = {other, POLLIN, 0};
    assert(poll(&ready, 1, 2000) == 1 && recv(other, got, 2, 0) == 2 && !strcmp(got, "ok"));
    hirsel_core_socket_drop(ctx, halves.value);
    hirsel_core_socket_drop(ctx, set);
    hirsel_core_sender_drop(ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
    assert(poll(&ready, 1, 2000) == 1 && recv(other, got, 1, 0) == 0);
    close(other);
}

static void parking(Word ctx) {
    Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(ch.sender && !ch.status);
    Word set = ok(parked(ctx, ch.sender, 25, 9, 1, 0)), ready[2] = {7, 7}, never = UINTPTR_MAX;
    int early, late;
    Word first = whole(ctx, &early), second = whole(ctx, &late);

    // Bytes that arrive before the socket is parked raise no new edge.
    assert(write(early, "x", 1) == 1);
    struct timespec settle = {0, 20000000};
    nanosleep(&settle, NULL);
    assert(ok(parked(ctx, set, 26, first, 41, never)) == first);
    assert(ok(parked(ctx, set, 27, 0, (Word)ready, 0)) == first);
    assert(ready[0] == 41 && ready[1] == 0);

    assert(ok(parked(ctx, set, 26, second, 42, never)) == second);
    Outcome full = parked(ctx, set, 26, first, 43, never);
    assert(full.error == 14 && full.value == first);
    usable(ctx, first, early, "x");
    assert(parked(ctx, set, 27, 0, (Word)ready, 0).error == 6);
    assert(ok(parked(ctx, set, 27, never, (Word)ready, 0)) == second);
    assert(ready[0] == 42 && ready[1] == 2);
    usable(ctx, second, late, "");

    hirsel_core_socket_drop(ctx, set);
    hirsel_core_sender_drop(ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
}

// Returns once the kernel holds the arrival for the program's end.
static void arrive(void) {
    if (wire.what == BYTES) {
        char byte = (char)('a' + wire.bytes++);
        int held = 0;
        assert(write(wire.far, &byte, 1) == 1);
        while (held < wire.bytes) assert(!sched_yield() && !ioctl(wire.near, FIONREAD, &held));
        return;
    }
    if (wire.what == END) assert(!shutdown(wire.far, SHUT_WR));
    else {
        // A local socket is reset by a close that leaves bytes unread.
        if (wire.local) assert(write(wire.near, "z", 1) == 1);
        struct linger now = {1, 0};
        assert(!setsockopt(wire.far, SOL_SOCKET, SO_LINGER, &now, sizeof now) && !close(wire.far));
        wire.far = -1;
    }
    struct pollfd near = {wire.near, wire.what == END ? POLLRDHUP : 0, 0};
    assert(poll(&near, 1, 2000) == 1);
}

static void report(void) {
    arrive();
    // Looking into an empty inbox makes the reactor deliver what it has for the others.
    Word none[2] = {0};
    if (wire.reported) assert(!hirsel_core_io_take(wire.ctx, none, true, false));
}

typedef struct { Word ctx, id; Channel ch; } Parked;

static Parked parked_set(Word ctx, Word limit) {
    Parked p = {.ctx = ctx, .ch = hirsel_core_channel_new(ctx, 1, word, 0)};
    assert(p.ch.sender && !p.ch.status);
    p.id = ok(parked(ctx, p.ch.sender, 25, 9, limit, 0));
    return p;
}

static void end_channel(Word ctx, Channel ch) {
    Word note;
    hirsel_core_sender_drop(ch.sender);
    while (!hirsel_core_try_receive(ch.receiver, &note)) assert(note == 9);
    assert(hirsel_core_try_receive(ch.receiver, &note) == 2);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
}

static void drop_set(Parked p) {
    hirsel_core_socket_drop(p.ctx, p.id);
    end_channel(p.ctx, p.ch);
}

static Word next(Parked p, Word now, Word told[2]) {
    Outcome r;
    while ((r = parked(p.ctx, p.id, 27, now, (Word)told, 0)).error == 6) {
        Word note = 0;
        assert(hirsel_core_receive(p.ctx, p.ch.receiver, &note, 0).kind == 1 && note == 9);
    }
    return ok(r);
}

static void empty(Parked p) {
    Word told[2];
    assert(parked(p.ctx, p.id, 27, UINTPTR_MAX, (Word)told, 0).error == 6);
}

// While the set owns the socket, the old designation neither uses nor closes it.
static void given(Parked p, Word sock, Word tag, Word until) {
    Outcome r = parked(p.ctx, p.id, 26, sock, tag, until);
    assert(ok(r) == sock && race.at == NOWHERE);
    assert(hirsel_core_net_split(p.ctx, sock, 0).error);
    hirsel_core_socket_drop(p.ctx, sock);
    assert(!closes[wire.near]);
}

// The task owns the socket again: it reads every byte in order, then what followed
// them, and its close is the only one.
static void taken(Word ctx, Word sock) {
    Outcome halves = hirsel_core_net_split(ctx, sock, 0);
    assert(ok(halves) && halves.written && !closes[wire.near]);
    char data[4] = {0};
    Buffer in = {data, 0, 0};
    for (int i = 0; i < wire.bytes; ++i) {
        in.cap = i + 1;
        ok(hirsel_core_live_recv_bounded(ctx, halves.value, &in, 1, 0, 0, 0, 0));
        assert(in.len == in.cap && data[i] == 'a' + i);
    }
    if (wire.what != BYTES) {
        ++in.cap;
        Outcome last = hirsel_core_live_recv_bounded(ctx, halves.value, &in, 1, 0, 0, 0, 0);
        assert(!last.status && in.len == (Word)wire.bytes && last.error == (wire.what == RESET ? 5u : 0u));
    }
    hirsel_core_socket_drop(ctx, halves.value);
    assert(!closes[wire.near]);
    hirsel_core_socket_drop(ctx, halves.written);
    assert(closes[wire.near] == 1);
    if (wire.far >= 0) close(wire.far);
}

static void crossings(Word ctx) {
    Parked p = parked_set(ctx, 1);
    Word told[2], never = UINTPTR_MAX;
    int far;
    for (int k = 0; k < 6; ++k) {
        wire.what = k % 3;
        wire.reported = k >= 3;
        for (Point at = WATCHING; at <= WATCHED; ++at) {
            Word sock = whole(ctx, &far);
            race.at = at;
            race.run = report;
            given(p, sock, at, never);
            assert(next(p, 0, told) == sock && told[0] == at && told[1] == (wire.what == END));
            empty(p);
            taken(ctx, sock);
        }
        for (Point at = LOOKING; at <= LEFT; ++at) {
            // The deadline has passed, and the arrival meets its report.
            Word sock = whole(ctx, &far);
            given(p, sock, at, 1);
            race.at = at;
            assert(next(p, 1, told) == sock && race.at == NOWHERE && told[0] == at);
            assert(told[1] == (at != LOOKING ? 2u : wire.what == END));
            empty(p);
            taken(ctx, sock);

            // A first byte woke the set, and the arrival meets the way back.
            sock = whole(ctx, &far);
            given(p, sock, at, never);
            Arrival what = wire.what;
            wire.what = BYTES;
            arrive();
            wire.what = what;
            race.at = at;
            Word now = at == LOOKING || at == LOOKED ? never : 0;
            unsigned before = looks;
            assert(next(p, now, told) == sock && race.at == NOWHERE && told[0] == at && !told[1]);
            assert(looks - before == (now == never));
            empty(p);
            taken(ctx, sock);
        }
        for (Point at = LEAVING; at <= LEFT; ++at) {
            Parked closing = parked_set(ctx, 1);
            Word sock = whole(ctx, &far);
            given(closing, sock, at, never);
            race.at = at;
            drop_set(closing);
            assert(race.at == NOWHERE && closes[wire.near] == 1);
            assert(hirsel_core_net_split(ctx, sock, 0).error);
            hirsel_core_socket_drop(ctx, sock);
            assert(closes[wire.near] == 1);
            if (wire.far >= 0) close(wire.far);
        }
    }
    drop_set(p);
}

typedef struct { Word error, len; char byte[8]; } Read;

static void reads(Word ctx, Word sock, Read got[4]) {
    Outcome halves = hirsel_core_net_split(ctx, sock, 0);
    assert(ok(halves) && halves.written);
    for (int i = 0; i < 4; ++i) {
        got[i] = (Read){0};
        Buffer in = {got[i].byte, 0, 1};
        Outcome r = hirsel_core_live_recv_bounded(ctx, halves.value, &in, 1, 0, 0, 0, 0);
        assert(!r.status);
        got[i].error = r.error;
        got[i].len = in.len;
    }
    hirsel_core_socket_drop(ctx, halves.value);
    hirsel_core_socket_drop(ctx, halves.written);
    if (wire.far >= 0) close(wire.far);
}

static Word connection(Word ctx, bool local) {
    int far;
    Word sock = whole(ctx, &far);
    if (local) {
        int ends[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0, ends));
        assert(dup2(ends[0], wire.near) == wire.near && !close(ends[0]) && !close(far));
        wire.far = ends[1];
        wire.local = true;
    }
    return sock;
}

// A reader gets the same from a socket that was parked as from one that never was,
// wherever the last arrival meets the set. An ordinary socket says what that is.
static void unchanged(Word ctx) {
    static const struct { Arrival what[2]; int n; } sequences[] = {
        {{BYTES, END}, 2}, {{END}, 1}, {{RESET}, 1}, {{BYTES, RESET}, 2}, {{END, RESET}, 2}};
    static const Point points[] = {NOWHERE, WATCHING, WATCHED, LOOKING, LOOKED, PEEKING, LEAVING, LEFT};
    for (int c = 0; c < 20; ++c) {
        bool local = c >= 10;
        int s = c % 10 / 2, last = sequences[s].n - 1;
        const Arrival *what = sequences[s].what;
        Read plain[4], parked_reads[4];
        Word sock = connection(ctx, local);
        for (int i = 0; i <= last; ++i) {
            wire.what = what[i];
            arrive();
        }
        reads(ctx, sock, plain);
        for (int k = 0; k < 16; ++k) {
            Point at = points[k / 2];
            // Only an end that was there before the look leads to a peek, and only on TCP.
            if (at == PEEKING && (local || !last || what[0] != END)) continue;
            Parked p = parked_set(ctx, 1);
            Word told[2], due = k % 2;
            // Without an arrival before it, only a deadline brings the set to look.
            if (at > WATCHED && !last) due = 1;
            sock = connection(ctx, local);
            wire.reported = c % 2;
            race.run = report;
            if (at == WATCHING || at == WATCHED) {
                if (last) {
                    wire.what = what[0];
                    arrive();
                }
                wire.what = what[last];
                race.at = at;
                given(p, sock, 1, due ? 1 : UINTPTR_MAX);
            } else {
                given(p, sock, 1, due ? 1 : UINTPTR_MAX);
                for (int i = 0; i < last; ++i) {
                    wire.what = what[i];
                    report();
                }
                wire.what = what[last];
                if (!due && last && what[0] == BYTES && (at == LOOKING || at == LOOKED)) {
                    // Meet the saved read event before or after it reaches the set.
                    if (at == LOOKED) {
                        Word none[2] = {0};
                        assert(!hirsel_core_io_take(ctx, none, true, false));
                        turn(ctx);
                    }
                    report();
                } else if (at == NOWHERE) report();
                else race.at = at;
            }
            assert(next(p, due, told) == sock && race.at == NOWHERE);
            bool whole_seen = at <= LOOKING;
            if (whole_seen) assert(told[1] == (!local && !last && what[0] == END));
            reads(ctx, sock, parked_reads);
            assert(!memcmp(plain, parked_reads, sizeof plain));
            drop_set(p);
        }
    }
}

// A pass over a set at rest ends at the pending word. A report that comes before the
// pass, or between its clearing of the word and its poll, must still become a note.
static void resting(Word ctx) {
    Parked p = parked_set(ctx, 1);
    Word told[2], note = 0;
    int far;
    for (int k = 0; k < 6; ++k) {
        wire.what = k % 3;
        wire.reported = true;
        Word sock = whole(ctx, &far);
        given(p, sock, 5, UINTPTR_MAX);
        turn(ctx);
        while (!hirsel_core_try_receive(p.ch.receiver, &note)) turn(ctx);
        assert(parked(ctx, p.id, 27, 0, (Word)told, 0).error == 6);
        turn(ctx);
        turn(ctx);
        assert(hirsel_core_try_receive(p.ch.receiver, &note) == 1);
        race.run = report;
        if (k < 3) report();
        else {
            race.at = POLLING;
            hirsel_core_shared_pending(ctx);
        }
        turn(ctx);
        turn(ctx);
        assert(race.at == NOWHERE && !hirsel_core_try_receive(p.ch.receiver, &note) && note == 9);
        assert(next(p, 0, told) == sock && told[1] == (wire.what == END));
        taken(ctx, sock);
    }
    // A receive set that joins a unit at rest, or takes the place of its parked set,
    // still gets every pass.
    for (int replaced = 0; replaced < 2; ++replaced) {
        turn(ctx);
        turn(ctx);
        if (replaced) drop_set(p);
        Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
        Word set = ch.sender;
        set = ok(IO(0, 77));
        connections(ctx, set, ch);
        hirsel_core_socket_drop(ctx, set);
        hirsel_core_sender_drop(ch.sender);
        assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
    }
}

enum { OVERLAPS = 20000, HELD = 8, LINES = 1 << 20 };
static struct { _Alignas(64) _Atomic unsigned at; } asked, armed, ended;
typedef struct { _Alignas(64) _Atomic Word word; } Line;

static void reached(_Atomic unsigned *at, unsigned k) {
    for (unsigned n = 0; atomic_load_explicit(at, memory_order_acquire) != k;)
        if (++n % 4096 == 0) sched_yield();
}

// Writes lines that no cache holds, so the writes after them wait.
static void stall(Line *cold, Word k) {
    for (Word i = 0; i < HELD; ++i)
        atomic_store_explicit(&cold[(k * HELD + i) * 4097 % LINES].word, k, memory_order_relaxed);
}

static _Thread_local unsigned reporting;

// A report asks for this id right before it fills the inbox.
Word __wrap_hirsel_core_dest_id(void) {
    if (reporting) {
        atomic_store_explicit(&armed.at, reporting, memory_order_release);
        for (volatile unsigned n = reporting % 256; n; --n) {}
        reporting = 0;
    }
    return __real_hirsel_core_dest_id();
}

static void *overlap(void *ctx) {
    for (unsigned k = 1; k <= OVERLAPS; ++k) {
        reached(&asked.at, k);
        reporting = k;
        Word none[2] = {0};
        assert(!hirsel_core_io_take((Word)ctx, none, true, false));
        atomic_store_explicit(&ended.at, k, memory_order_release);
    }
    return NULL;
}

// A report from another thread meets a pass that has just cleared the pending word. The
// pass reads the inbox after that write, and the report reads the word after it fills the
// inbox. If both reads miss the other's write, nobody wakes the set.
static void overlapping(Word ctx) {
    Parked p = parked_set(ctx, 1);
    pthread_t other;
    int far;
    Word told[2], note, value = 5, done, sock = whole(ctx, &far);
    Line *cold = aligned_alloc(64, LINES * sizeof(Line));
    assert(cold);
    memset(cold, 1, LINES * sizeof(Line));
    wire.what = BYTES;
    assert(!pthread_create(&other, NULL, overlap, (void *)ctx));
    for (unsigned k = 1; k <= OVERLAPS; ++k) {
        given(p, sock, 5, UINTPTR_MAX);
        while (!hirsel_core_try_receive(p.ch.receiver, &note)) {}
        assert(parked(ctx, p.id, 27, 0, (Word)told, 0).error == 6);
        wire.bytes = 0;
        arrive();
        Spawn s = hirsel_core_spawn(ctx, 10, 4096, &value, step, (Layout){word, word}, 0);
        assert(!s.status && s.task);
        hirsel_core_shared_pending(ctx);
        atomic_store_explicit(&asked.at, k, memory_order_release);
        reached(&armed.at, k);
        stall(cold, k);
        hirsel_core_direct_yield(ctx);
        Join j = hirsel_core_join(ctx, s.task, &done, 0);
        assert(!j.kind && !j.status && !j.causes);
        reached(&ended.at, k);
        turn(ctx);
        turn(ctx);
        assert(!hirsel_core_try_receive(p.ch.receiver, &note) && note == 9);
        assert(next(p, 0, told) == sock);
        char byte;
        assert(recv(wire.near, &byte, 1, 0) == 1 && byte == 'a');
    }
    assert(!pthread_join(other, NULL));
    free(cold);
    wire.bytes = 0;
    taken(ctx, sock);
    drop_set(p);
}

static struct { Parked set; Word sock, task, told[2]; Point at; bool parks; } job;

static void cancel_job(void) { hirsel_core_cancel(job.set.ctx, job.task); }

// NOWHERE cancels the task before its call.
static uint8_t cancelled(Word ctx, Word *result, Word *input) {
    Parked mine = job.set;
    mine.ctx = ctx;
    race.at = job.at;
    race.run = cancel_job;
    if (job.at == NOWHERE) cancel_job();
    if (job.parks) given(mine, job.sock, 6, UINTPTR_MAX);
    else {
        assert(ok(parked(ctx, mine.id, 27, 0, (Word)job.told, 0)) == job.sock);
        assert(race.at == NOWHERE && !closes[wire.near]);
        hirsel_core_socket_drop(ctx, job.sock);
        assert(closes[wire.near] == 1);
    }
    *result = *input;
    return 0;
}

static uint8_t waits(Word ctx, Word *result, Word *input) {
    Word note;
    while (hirsel_core_receive(ctx, job.set.ch.receiver, &note, 0).kind == 1) assert(note == 9);
    *result = *input;
    return 1;
}

static void run_job(Word ctx, Body body, bool cancel) {
    Word value = 5, done = 0;
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &value, body, (Layout){word, word}, 0);
    assert(!s.status && s.task);
    job.task = s.task;
    if (cancel) {
        turn(ctx);
        hirsel_core_cancel(ctx, s.task);
    }
    assert(!hirsel_core_join(ctx, s.task, &done, 0).status);
}

static void cancels(Word ctx) {
    job.set = parked_set(ctx, 1);
    static const Point parks[] = {NOWHERE, WATCHING, WATCHED};
    static const Point takes[] = {NOWHERE, LOOKING, LOOKED, LEAVING, LEFT};
    int far;
    wire.what = BYTES;
    for (int i = 0; i < 3; ++i) {
        job.sock = whole(ctx, &far);
        job.at = parks[i];
        job.parks = true;
        run_job(ctx, cancelled, false);
        arrive();
        assert(next(job.set, 0, job.told) == job.sock && job.told[0] == 6 && !job.told[1]);
        empty(job.set);
        taken(ctx, job.sock);
    }
    job.parks = false;
    for (int i = 0; i < 5; ++i) {
        job.sock = whole(ctx, &far);
        given(job.set, job.sock, 6, UINTPTR_MAX);
        wire.what = takes[i] == LOOKING || takes[i] == LOOKED ? END : BYTES;
        arrive();
        job.at = takes[i];
        run_job(ctx, cancelled, false);
        empty(job.set);
        close(far);
    }
    // The set's owner is cancelled in its wait. What the set holds stays there.
    job.sock = whole(ctx, &far);
    given(job.set, job.sock, 6, UINTPTR_MAX);
    run_job(ctx, waits, true);
    arrive();
    assert(next(job.set, 0, job.told) == job.sock && !job.told[1]);
    taken(ctx, job.sock);
    drop_set(job.set);
}

static Word listener_key;
static void close_listener(void) { hirsel_core_socket_drop(wire.ctx, listener_key); }

static void listener_closes(Word ctx) {
    static const Point points[] = {WATCHING, WATCHED, LEAVING, LEFT};
    wire.what = BYTES;
    for (int i = 0; i < 4; ++i) {
        Parked p = parked_set(ctx, 1);
        Address l = hirsel_core_host_listen(ctx, 2, 0, 0, 0x7f000001, 0, 4, 0);
        assert(!l.status && !l.error && l.value);
        int far = socket(AF_INET, SOCK_STREAM, 0);
        struct sockaddr_in addr = {.sin_family=AF_INET, .sin_addr.s_addr=htonl(INADDR_LOOPBACK), .sin_port=htons(l.port)};
        assert(far >= 0 && !connect(far, (void *)&addr, sizeof addr));
        Address a = hirsel_core_host_accept(ctx, l.value, 0, 0, 0, 0);
        assert(!a.status && !a.error && a.value);
        wired(ctx, far);
        listener_key = l.value;
        race.run = close_listener;
        Word told[2];
        if (i < 2) race.at = points[i];
        given(p, a.value, 8, UINTPTR_MAX);
        arrive();
        if (i >= 2) race.at = points[i];
        assert(next(p, 0, told) == a.value && race.at == NOWHERE && told[0] == 8 && !told[1]);
        empty(p);
        taken(ctx, a.value);
        drop_set(p);
    }
}

// A report for a closed socket must not reach the next one with its descriptor,
// its row and its record, nor may the old designation.
static void reused(Word ctx) {
    uint16_t port;
    int listener = door(&port);
    Word told[2];
    for (int closed_by_set = 0; closed_by_set < 2; ++closed_by_set) {
        Parked p = parked_set(ctx, 1);
        Word old = dialled(ctx, listener, port);
        int near = wire.near, far = wire.far;
        wire.what = BYTES;
        wire.reported = true;
        given(p, old, 1, 1);
        race.at = LEAVING;
        race.run = report;
        if (closed_by_set) {
            drop_set(p);
            p = parked_set(ctx, 1);
        } else {
            assert(next(p, 1, told) == old && told[1] == 2);
            hirsel_core_socket_drop(ctx, old);
        }
        assert(race.at == NOWHERE && closes[near] == 1);
        Word sock = dialled(ctx, listener, port);
        assert(wire.near == near && sock != old);
        Outcome stale = parked(ctx, p.id, 26, old, 3, UINTPTR_MAX);
        assert(stale.error == 1 && stale.value == old);
        given(p, sock, 2, UINTPTR_MAX);
        hirsel_core_socket_drop(ctx, old);
        assert(!closes[near] && parked(ctx, p.id, 27, 0, (Word)told, 0).error == 6);
        arrive();
        assert(next(p, 0, told) == sock && told[0] == 2 && !told[1]);
        empty(p);
        taken(ctx, sock);
        close(far);
        drop_set(p);
    }
    close(listener);
}

static void refusals(Word ctx) {
    Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(ch.sender && !ch.status);
    // The budget of 1 MiB holds 5000 records, but not the calls that 5000 served sockets make.
    Outcome none = parked(ctx, ch.sender, 25, 9, 5000, 0);
    assert(none.error == 13 && !none.value);
    // Two of these do not fit at once.
    for (int i = 0; i < 2; ++i) drop_set(parked_set(ctx, 2000));
    // Exact charge contract shared with std.http_parked.storage(limit): 128 + limit * 408.
    for (Word limit = 1; limit <= 8; limit *= 8) {
        Word exact = 128 + limit * 408;
        assert(hirsel_core_limit_enter(ctx, exact - 1).ptr);
        Outcome short_set = parked(ctx, ch.sender, 25, 9, limit, 0);
        assert(short_set.error == 13 && !short_set.value);
        hirsel_core_limit_exit(ctx);
        assert(hirsel_core_limit_enter(ctx, exact).ptr);
        Word fit = ok(parked(ctx, ch.sender, 25, 9, limit, 0));
        assert(!ok(parked(ctx, fit, 24, 0, 0, 0)));
        hirsel_core_limit_exit(ctx);
    }
    // A tape has no entry for the order in which parked sockets wake.
    Word *slot = (Word *)(*(Word *)(ctx + 112) + 40), own = *slot, tape[6] = {0};
    *slot = (Word)tape;
    Outcome taped = parked(ctx, ch.sender, 25, 9, 1, 0);
    *slot = own;
    assert(taped.error == 0x4000000300000008 && !taped.value && !taped.status);
    // The refused sets kept no sender, so dropping this one closes the channel.
    end_channel(ctx, ch);

    Parked p = parked_set(ctx, 1);
    int far;
    Word told[2], sock = whole(ctx, &far), value = 5;
    wire.what = BYTES;
    refuse_watch = true;
    Outcome kept = parked(ctx, p.id, 26, sock, 1, UINTPTR_MAX);
    refuse_watch = false;
    assert(kept.error && kept.value == sock);
    empty(p);
    given(p, sock, 1, UINTPTR_MAX);
    arrive();
    assert(next(p, 0, told) == sock);
    // The budget has no room for the connection's task. Its socket goes back to rest
    // and wakes again for the byte that nobody read.
    Spawn s = hirsel_core_spawn(ctx, 10, 8388608, &value, step, (Layout){word, word}, 0);
    assert(!s.task && !s.status && !closes[wire.near]);
    told[0] = 0;
    given(p, sock, 2, UINTPTR_MAX);
    assert(next(p, 0, told) == sock && told[0] == 2 && !told[1]);
    empty(p);
    taken(ctx, sock);
    drop_set(p);
}

static Word served_socket(Word ctx, Word *port) {
    Outcome net = hirsel_core_provide_net(ctx, 1024, 0);
    Word done = 0;
    *port = net.written;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, port, connected, (Layout){word, word}, 0);
    assert(!s.status && s.task);
    Word sock = ok(hirsel_core_host_connect(ctx, ok(net), 0, 0, 0x7f000001, 443, 0, 0, 0, 0));
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.kind && !j.status && !j.causes && done);
    return sock;
}

// A served socket rests on its provider's `Ready`. The provider sees one Released for it,
// and an answer that comes after the socket left the set finds nobody.
static void provided(Word ctx) {
    Parked p = parked_set(ctx, 1);
    Word port, told[2] = {0}, sock = served_socket(ctx, &port);
    wire.near = 0;
    given(p, sock, 1, 50);
    Word late = request(ctx, port, 18);
    assert(parked(ctx, p.id, 27, 49, (Word)told, 0).error == 6);
    assert(next(p, 50, told) == sock && told[0] == 1 && told[1] == 2);
    given(p, sock, 2, UINTPTR_MAX);
    assert(reply(ctx, port, late, 0, 0) == 1);
    Word call = request(ctx, port, 18);
    assert(next(p, UINTPTR_MAX, told) == sock && told[0] == 2 && told[1] == 2);
    empty(p);
    given(p, sock, 3, UINTPTR_MAX);
    call = request(ctx, port, 18);
    assert(!reply(ctx, port, call, 0, 0));
    assert(next(p, 0, told) == sock && told[0] == 3 && !told[1]);
    given(p, sock, 4, 50);
    assert(!reply(ctx, port, request(ctx, port, 18), 1, 5));
    assert(next(p, 50, told) == sock && told[0] == 4 && !told[1]);
    given(p, sock, 5, UINTPTR_MAX);
    call = request(ctx, port, 18);
    drop_set(p);
    assert(reply(ctx, port, call, 0, 0) == 1);
    assert(!reply(ctx, port, request(ctx, port, 8), 0, 0));
    hirsel_core_hostfile_drop(ctx, port);

    p = parked_set(ctx, 1);
    sock = served_socket(ctx, &port);
    given(p, sock, 6, UINTPTR_MAX);
    request(ctx, port, 18);
    hirsel_core_hostfile_drop(ctx, port);
    assert(next(p, 0, told) == sock && told[0] == 6 && !told[1]);
    given(p, sock, 7, UINTPTR_MAX);
    drop_set(p);
}

static int left_open[3][2];

// The run ends with one socket at rest, one with bytes and one with a report.
static uint8_t abandons(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Parked p = parked_set(ctx, 3);
    wire.what = BYTES;
    for (int i = 0; i < 3; ++i) {
        given(p, whole(ctx, &left_open[i][1]), i, UINTPTR_MAX);
        left_open[i][0] = wire.near;
        wire.reported = i == 2;
        if (i) report();
    }
    hirsel_core_sender_drop(p.ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, p.ch.receiver));
    return 0;
}

static uint8_t races(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    crossings(ctx);
    unchanged(ctx);
    resting(ctx);
    overlapping(ctx);
    cancels(ctx);
    listener_closes(ctx);
    reused(ctx);
    refusals(ctx);
    provided(ctx);
    return 0;
}

static void unified_index(Word ctx) {
    Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(!ch.status && ch.sender);
    Word set = ch.sender;
    set = ok(IO(0, 77));
    char data[8] = {0}, got[8] = {0};
    Buffer buf = {data, 0, sizeof data};
    Buffer tx = {"ok", 2, 2}, none = {0};
    Word cross[] = {8, 0, 0}, val = 123, out = 0;

    // Empty-set lookups hit the missing_member sentinel without allocating buckets.
    assert(IO(8, 777, (Word)&buf).error == OTHER(2));
    assert(IO(4, 777).error == OTHER(2));
    assert(IO(11, 777).error == OTHER(2));
    GOOD(23, 777);

    // 1. Same numeric key registered simultaneously as kind = 1, 2, and 3.
    Outcome h, dup;
    int fd = -1, dup_fd = -1;
    int other = peer(ctx, &h, &fd);
    Channel local = hirsel_core_conn_new(ctx, 1, 16, cross, 8, 0);
    assert(local.sender && !local.status);
    GOOD(2, h.value, 777, 8);
    GOOD(10, h.written, 777);
    GOOD(21, local.receiver, 777);

    // Duplicate registration per kind still lends and drops on rejection.
    int dup_other = peer(ctx, &dup, &dup_fd);
    assert(IO(2, dup.value, 777, 8).error == OTHER(22));
    assert(IO(10, dup.written, 777).error == OTHER(22));
    assert(hirsel_core_net_join(ctx, dup.value, dup.written, 0).error);
    close(dup_other);

    struct pollfd rd = {fd, POLLIN, 0};
    assert(write(other, "hi", 2) == 2 && poll(&rd, 1, 2000) == 1);
    buf.len = 0;
    pair(IO(8, 777, (Word)&buf), 777, 2);
    assert(buf.len == 2 && !memcmp(data, "hi", 2));
    assert(ok(IO(14, 777, (Word)&tx, (Word)&none)) == 2);
    assert(recv(other, got, 2, MSG_WAITALL) == 2 && !memcmp(got, "ok", 2));
    assert(!hirsel_core_conn_send(ctx, local.sender, &val, 0, false).kind);
    pair(EMPTY(20), 777, 0);
    assert(EMPTY(20).error == 6);
    assert(!hirsel_core_conn_receive(ctx, local.receiver, &out, 0, false).first && out == 123);

    // Explicit kind = 3 removal leaves kind = 1 and kind = 2 intact; removing kind = 1 leaves kind = 2.
    GOOD(21, local.receiver, 777);
    GOOD(23, 777);
    assert(write(other, "ab", 2) == 2 && poll(&rd, 1, 2000) == 1);
    buf.len = 0;
    pair(IO(8, 777, (Word)&buf), 777, 2);
    assert(buf.len == 2 && !memcmp(data, "ab", 2));
    GOOD(4, 777);
    assert(IO(8, 777, (Word)&buf).error == OTHER(2));
    assert(ok(IO(14, 777, (Word)&tx, (Word)&none)) == 2);
    assert(recv(other, got, 2, MSG_WAITALL) == 2 && !memcmp(got, "ok", 2));
    GOOD(11, 777);
    assert(IO(14, 777, (Word)&tx, (Word)&none).error == OTHER(2));
    close(other);

    // 2. shared_local replacing the sole member (1 -> 0 -> 1 inside shared_local).
    Channel local2 = hirsel_core_conn_new(ctx, 1, 16, cross, 8, 0);
    assert(local2.sender && !local2.status);
    GOOD(21, local.receiver, 500);
    GOOD(21, local2.receiver, 500);
    assert(!hirsel_core_conn_send(ctx, local.sender, &val, 0, false).kind);
    assert(EMPTY(20).error == 6);
    assert(!hirsel_core_conn_send(ctx, local2.sender, &val, 0, false).kind);
    pair(EMPTY(20), 500, 0);
    assert(EMPTY(20).error == 6);
    assert(!hirsel_core_conn_receive(ctx, local.receiver, &out, 0, false).first);
    assert(!hirsel_core_conn_receive(ctx, local2.receiver, &out, 0, false).first);

    // 3. member_count -> 0 -> 1 -> 0 transitions with native readers.
    for (Word k = 501; k <= 502; ++k) {
        other = peer(ctx, &h, &fd);
        hirsel_core_socket_drop(ctx, h.written);
        GOOD(2, h.value, k, 4);
        rd.fd = fd;
        char c = (char)('x' + (k - 501));
        assert(write(other, &c, 1) == 1 && poll(&rd, 1, 2000) == 1);
        buf.len = 0;
        pair(IO(8, k, (Word)&buf), k, 1);
        assert(buf.len == 1 && data[0] == c);
        GOOD(4, k);
        assert(IO(8, k, (Word)&buf).error == OTHER(2));
        close(other);
    }

    // 4. shared_arm failure rollback: on empty set (0 -> 1 -> 0), unbounded unselectable
    // rollback, and across the initial 8 -> 16 bucket rehash boundary (8 -> 9 -> 8).
    other = peer(ctx, &h, &fd);
    refuse_watch = true;
    Outcome failed = IO(2, h.value, 600, 4);
    refuse_watch = false;
    assert(failed.error == 13);
    assert(IO(8, 600, (Word)&buf).error == OTHER(2) && IO(4, 600).error == OTHER(2));
    assert(hirsel_core_net_join(ctx, h.value, h.written, 0).error);
    hirsel_core_socket_drop(ctx, h.written);
    close(other);

    other = peer(ctx, &h, &fd);
    refuse_watch = true;
    failed = IO(1, h.value, 601);
    refuse_watch = false;
    assert(failed.error == 13);
    Word hint_keys[1];
    Buffer hints = {hint_keys, 0, 1};
    pair(IO(7, (Word)&hints), 0, 0);
    hirsel_core_socket_drop(ctx, h.written);
    close(other);

    for (Word i = 0; i < 8; ++i) GOOD(21, local.receiver, 1000 + i);
    other = peer(ctx, &h, &fd);
    refuse_watch = true;
    failed = IO(2, h.value, 1008, 4);
    refuse_watch = false;
    assert(failed.error == 13);
    assert(IO(8, 1008, (Word)&buf).error == OTHER(2) && IO(4, 1008).error == OTHER(2));
    hirsel_core_socket_drop(ctx, h.written);
    close(other);
    for (Word i = 0; i < 8; ++i) GOOD(23, 1000 + i);

    // 5. Rehash growth (>8, >64 members: 12 readers + 12 writers + 56 locals = 80 members),
    // verifying lookups, selective removals, and shared_close freeing s.buckets on the last member.
    enum { NATIVE = 12, LOCALS = 56 };
    int peers[NATIVE], fds[NATIVE];
    for (int i = 0; i < NATIVE; ++i) {
        Outcome pair_h;
        peers[i] = peer(ctx, &pair_h, &fds[i]);
        GOOD(2, pair_h.value, (Word)(i + 1), 8);
        GOOD(10, pair_h.written, (Word)(i + 1));
    }
    for (int i = 0; i < LOCALS; ++i) GOOD(21, local.receiver, (Word)(i + 1));

    for (int i = 0; i < NATIVE; ++i) {
        char ch_in = (char)('A' + i), ch_out = (char)('a' + i), got_out = 0;
        rd.fd = fds[i];
        assert(write(peers[i], &ch_in, 1) == 1 && poll(&rd, 1, 2000) == 1);
        buf.len = 0;
        pair(IO(8, (Word)(i + 1), (Word)&buf), (Word)(i + 1), 1);
        assert(buf.len == 1 && data[0] == ch_in);
        Buffer one = {&ch_out, 1, 1};
        assert(ok(IO(14, (Word)(i + 1), (Word)&one, (Word)&none)) == 1);
        assert(recv(peers[i], &got_out, 1, MSG_WAITALL) == 1 && got_out == ch_out);
    }

    for (int i = 0; i < NATIVE / 2; ++i) {
        GOOD(4, (Word)(i + 1));
        GOOD(11, (Word)(i + 1));
    }
    for (int i = 0; i < 40; ++i) GOOD(23, (Word)(i + 1));
    for (int i = 0; i < NATIVE / 2; ++i) {
        assert(IO(8, (Word)(i + 1), (Word)&buf).error == OTHER(2));
        assert(IO(14, (Word)(i + 1), (Word)&tx, (Word)&none).error == OTHER(2));
    }
    for (int i = NATIVE / 2; i < NATIVE; ++i) {
        char ch_in = (char)('M' + i), ch_out = (char)('m' + i), got_out = 0;
        rd.fd = fds[i];
        assert(write(peers[i], &ch_in, 1) == 1 && poll(&rd, 1, 2000) == 1);
        buf.len = 0;
        pair(IO(8, (Word)(i + 1), (Word)&buf), (Word)(i + 1), 1);
        assert(buf.len == 1 && data[0] == ch_in);
        Buffer one = {&ch_out, 1, 1};
        assert(ok(IO(14, (Word)(i + 1), (Word)&one, (Word)&none)) == 1);
        assert(recv(peers[i], &got_out, 1, MSG_WAITALL) == 1 && got_out == ch_out);
    }

    // Close with 28 members still populated across the 128-bucket table.
    GOOD(24);
    for (int i = 0; i < NATIVE; ++i) {
        struct pollfd eof = {peers[i], POLLIN, 0};
        char byte;
        assert(poll(&eof, 1, 2000) == 1 && recv(peers[i], &byte, 1, MSG_DONTWAIT) == 0);
        close(peers[i]);
    }

    // Closing an already-empty ReceiveSet (s.buckets == 0) also succeeds cleanly.
    set = ch.sender;
    set = ok(IO(0, 78));
    GOOD(24);

    hirsel_core_client_drop(ctx, local.sender);
    assert(!hirsel_core_inbox_drop(ctx, local.receiver));
    hirsel_core_client_drop(ctx, local2.sender);
    assert(!hirsel_core_inbox_drop(ctx, local2.receiver));
    hirsel_core_sender_drop(ch.sender);
    Word note;
    while (!hirsel_core_try_receive(ch.receiver, &note)) assert(note == 77);
    assert(hirsel_core_try_receive(ch.receiver, &note) == 2);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(!ch.status && ch.sender);
    Word set = ch.sender;
    set = ok(IO(0, 77));
    assert(set && EMPTY(25).error == OTHER(22));
    unread_socket(ctx);
    preexisting_ready(ctx, set);
    busy_and_quiet(ctx, set);
    urgent_mark(ctx, set);
    parking(ctx);
    blocked_writer(ctx, set, ch);
    channel_kinds_and_layout(ctx, set);
    connections(ctx, set, ch);
    unread_note(ctx, set, ch);
    live(ctx, set);
    unwatchable(ctx, set);
    stamped(ctx, set);
    quiet_stamps(ctx, set, ch);
    served(ctx, set);
    served_closed(ctx, set);
    unified_index(ctx);
    assert(!ok(EMPTY(24)));
    assert(EMPTY(20).error == 1);
    Word next = ok(hirsel_core_host_shared_receive(ctx, ch.sender, 88, 0));
    assert(next != set);
    hirsel_core_sender_drop(ch.sender);
    hirsel_core_socket_drop(ctx, next);
    Word note;
    while (!hirsel_core_try_receive(ch.receiver, &note)) assert(note == 77);
    assert(hirsel_core_try_receive(ch.receiver, &note) == 2);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
    return 0;
}

int main(void) {
    Word grants[] = {9,0,1,0}, rule[22] = {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)};
    memcpy(rule + 11, rule, 88);
    rule[11] = 0;
    Word input[40] = {1048576, [5]=514, [7]=(Word)grants, [8]=2, [9]=(Word)rule, [10]=2};
    assert(!hirsel_core_os_run(input, 0, races));
    assert(!hirsel_core_os_run(input, 0, abandons));
    for (int i = 0; i < 3; ++i) {
        char byte;
        assert(closes[left_open[i][0]] == 1 && recv(left_open[i][1], &byte, 1, 0) <= 0);
        close(left_open[i][1]);
    }
    puts("Parked sockets kept one owner, one close and every byte in each race");
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct SharedReceive live TCP, credits, stamps, watches, reservations and served calls passed");
}
