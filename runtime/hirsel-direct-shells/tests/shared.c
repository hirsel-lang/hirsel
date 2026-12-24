#define _GNU_SOURCE
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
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
#include <stdbool.h>
#include <time.h>
#include <unistd.h>
#include <linux/net_tstamp.h>
#include <netinet/tcp.h>

typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
typedef struct { Word first, second; } Pair;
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
extern Outcome hirsel_core_host_shared_receive(Word, Word, Word, Word);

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
    struct sockaddr_in near;
    assert(!getpeername(other, (void *)&addr, &len));
    for (*fd = 3;; ++*fd) {
        assert(*fd < 1024);
        len = sizeof near;
        if (!getsockname(*fd, (void *)&near, &len) && near.sin_family == AF_INET
            && near.sin_port == addr.sin_port) break;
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

static Word whole(Word ctx, int *other) {
    Outcome halves;
    int fd;
    *other = peer(ctx, &halves, &fd);
    return ok(hirsel_core_net_join(ctx, halves.value, halves.written, 0));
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

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Channel ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(!ch.status && ch.sender);
    Word set = ch.sender;
    set = ok(IO(0, 77));
    assert(set && EMPTY(25).error == OTHER(22));
    unread_socket(ctx);
    parking(ctx);
    blocked_writer(ctx, set, ch);
    connections(ctx, set, ch);
    unread_note(ctx, set, ch);
    live(ctx, set);
    unwatchable(ctx, set);
    stamped(ctx, set);
    served(ctx, set);
    served_closed(ctx, set);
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
    Word grants[] = {9,0,1,0}, rule[11] = {0,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)};
    Word input[40] = {1048576, [5]=514, [7]=(Word)grants, [8]=2, [9]=(Word)rule, [10]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct SharedReceive live TCP, credits, stamps, watches, reservations and served calls passed");
}
