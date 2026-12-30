#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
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
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { unsigned char *data; Word len, cap; } Bytes;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Word hirsel_core_place_serving_bind(Word, bool, bool);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_free(void *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);

static int channel[2];
static unsigned char birth[42] = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
static unsigned char base[] = "ws://127.0.0.1:8000/p";
static Word base_len = sizeof base - 1;
static const unsigned char token[16] = {
    '0', '1', '2', '3', '4', '5', '6', '7',
    '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
};

static Word word(const void *src) {
    Word n;
    memcpy(&n, src, 8);
    return n;
}
static void put(void *dst, Word n) { memcpy(dst, &n, 8); }
static void clear(Bytes *b) {
    hirsel_core_free(b->data, (b->cap + 7) & ~(Word)7);
    *b = (Bytes){0};
}

static Word io(Word ctx, Word id, Word arg, uint8_t mode) {
    Outcome r = hirsel_core_host_io(ctx, 240, id, arg, mode, 11);
    assert(!r.status && !r.error && !r.written && !r.kind);
    return r.value;
}

static void send_right(int fd, const void *bytes, size_t n, int right) {
    struct iovec vec = {(void *)bytes, n};
    char control[CMSG_SPACE(sizeof(int))] = {0};
    struct msghdr m = {.msg_iov=&vec, .msg_iovlen=1};
    if (right >= 0) {
        m.msg_control = control;
        m.msg_controllen = sizeof control;
        struct cmsghdr *c = CMSG_FIRSTHDR(&m);
        c->cmsg_level = SOL_SOCKET;
        c->cmsg_type = SCM_RIGHTS;
        c->cmsg_len = CMSG_LEN(sizeof(int));
        memcpy(CMSG_DATA(c), &right, sizeof right);
    }
    assert(sendmsg(fd, &m, 0) == (ssize_t)n);
    if (right >= 0) assert(!close(right));
}

static void reply(Word id, int status, int tier, int fd) {
    unsigned char frame[43] = {[8]=128, [17]=status, [18]=tier};
    Word n = status ? 10 : tier == 0 ? 11 : tier == 1 ? 35 : 19;
    put(frame, n);
    put(frame + 9, id);
    put(frame + 19, 456);
    memcpy(frame + 27, token, 16);
    send_right(channel[1], frame, n + 8, fd);
}

static void offer(Word id, int fd) {
    unsigned char frame[85] = {[8]=129, [17]=1, [18]=fd < 0 ? 1 : 2, [27]=fd < 0 ? 1 : 2};
    Word n = fd < 0 ? 77 : 20;
    put(frame, n);
    put(frame + 9, id);
    put(frame + 19, 123);
    memcpy(frame + 28, birth, 41);
    memcpy(frame + 69, token, 16);
    assert(write(channel[1], frame, 3) == 3);
    send_right(channel[1], frame + 3, n + 5, fd);
}

// The launcher answers the caller once it hears that the socket reached the holder.
static void taken(Word id) {
    unsigned char frame[17];
    assert(recv(channel[1], frame, 17, MSG_WAITALL) == 17);
    assert(word(frame) == 9 && frame[8] == 13 && word(frame + 9) == id);
}

static void request(Word id, int policy) {
    unsigned char data[256];
    Word n;
    assert(recv(channel[1], &n, 8, MSG_WAITALL) == 8);
    assert(n == 63 + base_len + 25 + 11 + 8);
    assert(recv(channel[1], data, n, MSG_WAITALL) == (ssize_t)n);
    assert(data[0] == 12 && word(data + 1) == id);
    uint32_t ms;
    memcpy(&ms, data + 9, 4);
    assert(ms && ms <= 10000 && !memcmp(data + 13, birth, 41));
    assert(word(data + 54) == base_len && !memcmp(data + 62, base, base_len));
    unsigned char *tail = data + 62 + base_len;
    assert(word(tail) == 1 && word(tail + 8) == 2 && word(tail + 16) == 3);
    assert(!memcmp(tail + 24, "a\0b", 3) && !word(tail + 27) && !word(tail + 35));
    assert(tail[43] == 0 && tail[44] == policy);
}

static uint8_t pending(Word ctx, Word *result, Word *input) {
    (void)result;
    Bytes b = {0};
    Outcome r = hirsel_core_host_io(ctx, 240, *input, (Word)&b, 1, 0);
    assert(r.status == 1 && !r.error && !b.len);
    return r.status;
}

static void cancel_recv(Word ctx, Word id) {
    Value w = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &id, pending, (Layout){w,w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    assert(io(ctx, id, (Word)&(Bytes){0}, 1) == 10);
    hirsel_core_cancel(ctx, s.task);
    Word value;
    Join j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
}

static void exchange(Word ctx, Word a, Word b) {
    Bytes out = {0}, tiny = {(unsigned char *)"abc",3,3};
    cancel_recv(ctx, b);
    assert(!io(ctx, a, (Word)&tiny, 0));
    assert(!io(ctx, a, (Word)&(Bytes){0}, 0));
    assert(!io(ctx, a, 2, 2) && !io(ctx, a, 2, 2));
    assert(io(ctx, a, (Word)&tiny, 0) == 3);
    assert(!io(ctx, b, (Word)&out, 1) && out.len == 3 && !memcmp(out.data, "abc", 3));
    assert(io(ctx, b, (Word)&out, 1) == 4);
    clear(&out);
    assert(!io(ctx, b, (Word)&out, 1) && !out.len);
    assert(io(ctx, b, (Word)&out, 1) == 3);
    assert(!io(ctx, b, (Word)&tiny, 0));
    assert(!io(ctx, a, (Word)&out, 1) && out.len == 3 && !memcmp(out.data, "abc", 3));
    clear(&out);
    assert(!io(ctx, a, 1, 2) && !io(ctx, a, 1, 2));
    assert(!io(ctx, b, 3, 2) && !io(ctx, b, 3, 2));
    assert(io(ctx, a, (Word)&out, 1) == 3);
}

static int left[2];

static Word arrive_with(Word ctx, Word entry, Word room, int *peer) {
    static Word offers = 100;
    int fds[2];
    Bytes out = {0};
    Word args[] = {room, (Word)&out};
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, fds));
    offer(++offers, fds[0]);
    assert(!io(ctx, entry, (Word)args, 3));
    taken(offers);
    Word id = word(out.data);
    clear(&out);
    *peer = fds[1];
    return id;
}

static Word arrive(Word ctx, Word entry, int *peer) { return arrive_with(ctx, entry, 16, peer); }

// Opens and closes links until one has the ordinal `id`.
static void arrive_as(Word ctx, Word entry, Word id, int *peer) {
    for (Word n; (n = arrive(ctx, entry, peer)) != id;) {
        assert(n < id && !io(ctx, n, 3, 2) && !close(*peer));
    }
}

static void round_trip(Word ctx, Word id, int peer) {
    unsigned char sent[12] = {4,0,0,0,0,0,0,0, 'd','a','t','a'}, got[12];
    Bytes b = {0};
    assert(write(peer, sent, 12) == 12);
    assert(!io(ctx, id, (Word)&b, 1) && b.len == 4);
    assert(!io(ctx, id, (Word)&b, 0));
    clear(&b);
    assert(recv(peer, got, 12, MSG_WAITALL) == 12 && !memcmp(got, sent, 12));
}

static uint8_t closed(Word ctx, Word *result, Word *input) {
    (void)result;
    Bytes b = {0};
    assert(io(ctx, *input, (Word)&b, 1) == 3 && !b.len);
    return 0;
}

// What the current limit still allows, read from a refused request.
static Word spare(Word ctx, Word entry) {
    Bytes out = {0};
    Word args[] = {1 << 20, (Word)&out};
    Outcome r = hirsel_core_host_io(ctx, 240, entry, (Word)args, 3, 0);
    assert(r.error == 2);
    return r.written;
}

// Links 256 ordinals apart are neighbours in the service. One closes while a receive
// on the next waits, then that one closes too and a new link takes its memory.
static void neighbours(Word ctx, Word entry) {
    assert(hirsel_core_limit_enter(ctx, 262144).ptr);
    for (int cancelled = 0; cancelled < 2; ++cancelled) {
        Word before = spare(ctx, entry), value;
        int peers[4];
        Word old = arrive(ctx, entry, &peers[0]), id = old + 256;
        arrive_as(ctx, entry, id, &peers[1]);
        arrive_as(ctx, entry, id + 256, &peers[2]);
        Value w = {8,8,8,0};
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &id, cancelled ? pending : closed, (Layout){w,w}, 0);
        assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
        assert(io(ctx, id, (Word)&(Bytes){0}, 1) == 10);
        assert(!io(ctx, id + 256, 3, 2));
        if (cancelled) hirsel_core_cancel(ctx, s.task);
        assert(!io(ctx, id, 3, 2));
        Join j = hirsel_core_join(ctx, s.task, &value, 0);
        assert(!j.status && j.kind == (cancelled ? 2 : 0));
        if (j.causes) hirsel_core_causes_drop(j.causes);
        Word fresh = arrive(ctx, entry, &peers[3]);
        assert(io(ctx, id, (Word)&(Bytes){0}, 1) == 3 && io(ctx, id, (Word)&(Bytes){0}, 0) == 3);
        assert(!io(ctx, id, 3, 2));
        round_trip(ctx, fresh, peers[3]);
        round_trip(ctx, old, peers[0]);
        assert(!io(ctx, old, 3, 2) && !io(ctx, fresh, 3, 2));
        for (int i = 0; i < 4; ++i) assert(!close(peers[i]));
        assert(spare(ctx, entry) == before);
    }
    hirsel_core_limit_exit(ctx);
    int gone;
    arrive(ctx, entry, &left[0]);
    Word between = arrive(ctx, entry, &gone);
    arrive(ctx, entry, &left[1]);
    assert(!io(ctx, between, 3, 2) && !close(gone));
}

static Word nanoseconds(clockid_t clock) {
    struct timespec t;
    assert(!clock_gettime(clock, &t));
    return (Word)t.tv_sec * 1000000000 + (Word)t.tv_nsec;
}

// Longer than what goes through the socket, so it holds the link's room until it is read.
static Bytes sealed(void) {
    static unsigned char data[65537];
    return (Bytes){data,sizeof data,0};
}

static uint8_t held_send(Word ctx, Word *result, Word *input) {
    Bytes record = sealed();
    Outcome r = hirsel_core_host_io(ctx, 240, *input, (Word)&record, 0, 11);
    if (r.status) {
        assert(r.status == 1);
        return r.status;
    }
    assert(!r.value);
    *result = nanoseconds(CLOCK_MONOTONIC);
    return 0;
}

static Word hold(Word ctx, Word *id) {
    Value w = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, id, held_send, (Layout){w,w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    return s.task;
}

static void *late_read(void *peer) {
    unsigned char got[8];
    assert(!usleep(300000));
    assert(recv(*(int *)peer, got, 8, MSG_WAITALL) == 8);
    return (void *)nanoseconds(CLOCK_MONOTONIC);
}

// A peer that stops reading can hold the link's room while its socket stays writable.
// The sender that waits for room costs no processor time, goes on soon after the
// peer reads and ends when it is cancelled.
static void held_room(Word ctx, Word entry) {
    int peer;
    Word id = arrive_with(ctx, entry, 100000, &peer), sent;
    Bytes record = sealed();
    assert(!io(ctx, id, (Word)&record, 0));
    Word busy = nanoseconds(CLOCK_PROCESS_CPUTIME_ID);
    pthread_t reader;
    assert(!pthread_create(&reader, NULL, late_read, &peer));
    Join j = hirsel_core_join(ctx, hold(ctx, &id), &sent, 0);
    void *read;
    assert(!j.kind && !j.status && !pthread_join(reader, &read));
    assert(nanoseconds(CLOCK_PROCESS_CPUTIME_ID) - busy < 100000000);
    assert(sent < (Word)read + 200000000);
    Word task = hold(ctx, &id);
    hirsel_core_cancel(ctx, task);
    j = hirsel_core_join(ctx, task, &sent, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    assert(!io(ctx, id, 3, 2) && !close(peer));
}

static uint8_t exercise(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word root = hirsel_core_entry_grant(cfg, 17, 0);
    Word second = hirsel_core_entry_grant(cfg, 17, 1);
    Word linkless = hirsel_core_host_io(ctx, 231, second, 4096, 1, 0).value;
    Bytes prefix = {(unsigned char *)"a\0b",3,3};
    Word p = hirsel_core_host_io(ctx, 231, root, (Word)&prefix, 0, 0).value;
    Word scoped = hirsel_core_host_io(ctx, 231, p, (Word)&(Bytes){0}, 0, 0).value;
    prefix.data = (unsigned char *)"bad";
    Word disjoint = hirsel_core_host_io(ctx, 231, p, (Word)&prefix, 0, 0).value;
    Bytes target = {birth,42,42}, url = {base,sizeof base - 1,0}, out = {0};
    Word open_args[] = {2,(Word)&target,(Word)&url,8192,(Word)&out};
    Word accept_args[] = {4,(Word)&out};
    assert(root && scoped && disjoint && linkless);
    Word entry = hirsel_core_place_serving_bind(ctx, false, true);
    assert(entry && !hirsel_core_place_serving_bind(ctx, false, true));
    for (int i = 0; i < 5; i++) assert(io(ctx, root, 0, i) == 4);
    assert(io(ctx, 1, 4, 2) == 4 && io(ctx, 1, 1, 5) == 4);
    assert(io(ctx, 999, (Word)&out, 0) == 3 && io(ctx, 999, (Word)&out, 1) == 3);
    assert(!io(ctx, 999, 3, 2));
    assert(io(ctx, root, (Word)accept_args, 3) == 4);
    assert(io(ctx, linkless, (Word)open_args, 4) == 4);
    assert(io(ctx, disjoint, (Word)open_args, 4) == 4);
    assert(io(ctx, UINTPTR_MAX, (Word)open_args, 4) == 4);
    birth[41] = 3;
    assert(io(ctx, scoped, (Word)open_args, 4) == 4);
    birth[41] = 1;
    open_args[0] = 99;
    assert(io(ctx, scoped, (Word)open_args, 4) == 4);
    open_args[0] = 2;
    for (const char **bad = (const char *[]){"ws://127.0.0.2:8000","https://127.0.0.1:8000",
             "ws://127.0.0.1:8001","ws://127.0.0.1:8000/?x","file:///p","ws://localhost:8000",NULL}; *bad; ++bad) {
        Bytes invalid = {(unsigned char *)*bad, strlen(*bad), 0};
        open_args[2] = (Word)&invalid;
        assert(io(ctx, scoped, (Word)open_args, 4) == 4);
    }
    open_args[2] = (Word)&url;
    assert(hirsel_core_limit_enter(ctx, 16).ptr);
    Outcome full = hirsel_core_host_io(ctx, 240, scoped, (Word)open_args, 4, 0);
    assert(full.error == 2 && full.value == 28672 && full.written == 16);
    hirsel_core_limit_exit(ctx);
    assert(recv(channel[1], base, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);
    Word id = 0;
    for (unsigned i = 0; i < 5; i++) {
        unsigned code = (unsigned[]){3,4,5,10,20}[i];
        reply(++id, code, 0, -1);
        assert(io(ctx, scoped, (Word)open_args, 4) == code && !out.len);
        request(id, 1);
    }
    open_args[2] = (Word)&(Bytes){0};
    base_len = 0;
    reply(++id, 5, 0, -1);
    assert(io(ctx, scoped, (Word)open_args, 4) == 5 && !out.len);
    request(id, 1);
    base_len = sizeof base - 1;
    open_args[2] = (Word)&url;
    birth[41] = 0;
    reply(++id, 0, 0, -1);
    assert(io(ctx, scoped, (Word)open_args, 4) == 1 && !out.len);
    request(id, 0);
    for (int tier = 1; tier <= 2; ++tier) {
        int fds[2] = {-1,-1};
        if (tier == 2) assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, fds));
        birth[41] = tier;
        offer(tier, fds[0]);
        reply(++id, 0, tier, fds[1]);
        assert(!io(ctx, scoped, (Word)open_args, 4));
        request(id, tier);
        Word a = word(out.data);
        assert(a == (Word)tier * 2 - 1 && out.len == 57 && !memcmp(out.data + 8, birth, 41));
        assert(word(out.data + 49) == 456);
        clear(&out);
        if (tier == 2) accept_args[0] = 8192;
        assert(!io(ctx, entry, (Word)accept_args, 3));
        if (tier == 2) taken(tier);
        Word b = word(out.data);
        assert(b == a + 1 && out.len == (tier == 1 ? 59 : 18));
        assert(out.data[8] == 1 && word(out.data + 9) == 123 && out.data[17] == tier);
        if (tier == 1) assert(!memcmp(out.data + 18, birth, 41));
        clear(&out);
        Bytes large = {base,accept_args[0] + 1,0};
        assert(io(ctx, a, (Word)&large, 0) == 21);
        if (tier == 2) {
            unsigned char payload[8192];
            memset(payload, 93, sizeof payload);
            large = (Bytes){payload,sizeof payload,sizeof payload};
            assert(!io(ctx, a, (Word)&large, 0));
            assert(!io(ctx, b, (Word)&out, 1));
            assert(out.len == sizeof payload && !memcmp(out.data, payload, sizeof payload));
            clear(&out);
        }
        exchange(ctx, a, b);
    }
    int sockets[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, sockets));
    offer(3, sockets[0]);
    assert(!io(ctx, entry, (Word)accept_args, 3));
    taken(3);
    Word stream = word(out.data);
    clear(&out);
    unsigned char record[12] = {4,0,0,0,0,0,0,0, 'd','a','t','a'};
    assert(write(sockets[1], record, 3) == 3);
    cancel_recv(ctx, stream);
    assert(write(sockets[1], record + 3, 7) == 7);
    cancel_recv(ctx, stream);
    assert(write(sockets[1], record + 10, 2) == 2);
    assert(!io(ctx, stream, (Word)&out, 1));
    assert(out.len == 4 && !memcmp(out.data, "data", 4));
    clear(&out);
    Word bad = (Word)1 << 63 | 8192;
    assert(write(sockets[1], &bad, 8) == 8);
    assert(io(ctx, stream, (Word)&out, 1) == 3 && !out.len);
    assert(io(ctx, stream, (Word)&out, 0) == 3);
    assert(!close(sockets[1]));
    assert(!io(ctx, stream, 3, 2));
    neighbours(ctx, entry);
    held_room(ctx, entry);
    int pair[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    birth[41] = 1;
    reply(++id, 0, 2, pair[0]);
    assert(io(ctx, scoped, (Word)open_args, 4) == 5 && !out.len);
    request(id, 1);
    assert(read(pair[1], base, 1) == 0);
    close(pair[1]);
    reply(id + 2, 0, 0, -1);
    assert(io(ctx, scoped, (Word)open_args, 4) == 5 && !out.len);
    request(id + 1, 1);
    assert(io(ctx, entry, (Word)accept_args, 3) == 3);
    return 0;
}

static uint8_t refuse(Word ctx, Word cfg, Word ignored) {
    (void)cfg;
    (void)ignored;
    Bytes b = {0};
    Word args[] = {100, (Word)&b};
    static bool reader;
    Word entry = hirsel_core_place_serving_bind(ctx, reader, false);
    assert(entry && io(ctx, entry, (Word)args, 3) == (reader ? 4 : 5));
    reader = true;
    return 0;
}

static Bytes argument = {(unsigned char *)"a\0b", 3, 0};
static unsigned char other[42] = "cbaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
enum { GENERATION = 7, GRANT = 900 };

static void put32(unsigned char *dst, uint32_t n) { memcpy(dst, &n, 4); }
static uint32_t word32(const void *src) { uint32_t n; memcpy(&n, src, 4); return n; }

static void call_reply(Word id, int status, const void *payload, Word n) {
    unsigned char frame[18] = {[8]=128, [17]=status};
    put(frame, n + 10);
    put(frame + 9, id);
    assert(write(channel[1], frame, 5) == 5);
    assert(write(channel[1], frame + 5, 13) == 13);
    if (n) assert(write(channel[1], payload, n) == (ssize_t)n);
}

static void authority(Word id, Word generation, const void *place, Word fence, uint32_t rights, uint32_t ms, uint32_t credits) {
    unsigned char body[77];
    put(body, generation);
    memcpy(body + 8, place, 41);
    put(body + 49, GRANT);
    put(body + 57, fence);
    put32(body + 65, rights);
    put32(body + 69, ms);
    put32(body + 73, credits);
    call_reply(id, 0, body, sizeof body);
}

static Word frame_in(unsigned char *data, Word cap) {
    Word n;
    assert(recv(channel[1], &n, 8, MSG_WAITALL) == 8 && n <= cap);
    assert(recv(channel[1], data, n, MSG_WAITALL) == (ssize_t)n);
    return n;
}

static void silent(void) {
    char byte;
    assert(recv(channel[1], &byte, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);
}

static void confirmed(Word id, Word slot, const void *claim, Word n) {
    unsigned char data[512];
    assert(frame_in(data, sizeof data) == 29 + n);
    assert(data[0] == 22 && word(data + 1) == id && word(data + 9) == slot && word32(data + 17));
    assert(word(data + 21) == n && (!n || !memcmp(data + 29, claim, n)));
}

static Word target_generation = GENERATION;

static void bound_frame(const unsigned char *data, int op, Word id, Word slot, Word fence, uint32_t max) {
    assert(data[0] == op && word(data + 1) == id && word(data + 9) == slot);
    assert(word32(data + 17) && word32(data + 17) <= max);
    assert(word(data + 21) == target_generation && !memcmp(data + 29, birth, 41));
    assert(word(data + 70) == GRANT && word(data + 78) == fence);
}

static void called(Word id, Word slot, Word fence, uint32_t max, int start) {
    unsigned char data[128];
    assert(frame_in(data, sizeof data) == 98);
    bound_frame(data, 23, id, slot, fence, max);
    assert(data[86] == start && word(data + 87) == 3 && !memcmp(data + 95, "a\0b", 3));
}

static Outcome places(Word ctx, Word handle, const Word *args, int mode) {
    return hirsel_core_host_io(ctx, 250, handle, (Word)args, mode, 11);
}
static Outcome call(Word ctx, Word handle, Word start, Word timeout, Bytes *out) {
    return places(ctx, handle, (Word[]){(Word)&argument, start, timeout, (Word)out}, 0);
}
static Word tag(Outcome r) {
    assert(!r.status && !r.error && !r.kind && !r.written);
    return r.value;
}
static Word narrower(Word ctx, Word handle, Word rights, Word ms, Word credits) {
    Word r = tag(places(ctx, handle, (Word[]){rights, ms, credits}, 3));
    assert(r && r != handle);
    return r;
}
static Word withdraw(Word ctx, Word handle, Word timeout) { return tag(places(ctx, handle, (Word *)timeout, 4)); }

static void answered(Word ctx, Word handle, Word id, Word slot, Word fence, int start) {
    Bytes out = {0};
    call_reply(id, 0, "ok", 2);
    assert(!tag(call(ctx, handle, start, 1000, &out)) && out.len == 2 && !memcmp(out.data, "ok", 2));
    clear(&out);
    called(id, slot, fence, 1000, start);
    silent();
}

static uint8_t waiting_call(Word ctx, Word *result, Word *input) {
    Bytes out = {0};
    Outcome r = call(ctx, *input, 0, 10000, &out);
    if (r.status) {
        assert(r.status == 1 && !r.error && !out.len && !out.data);
        return r.status;
    }
    assert(!tag(r) && out.len == 1);
    *result = out.data[0];
    clear(&out);
    return 0;
}

static Word begin(Word ctx, Word *handle) {
    Value w = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, handle, waiting_call, (Layout){w,w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    return s.task;
}

static void *late_answer(void *id) {
    assert(!usleep(300000));
    call_reply(*(Word *)id, 0, "b", 1);
    return NULL;
}

// Calls while another task waits on the stream. The answer comes after both have
// gone idle, so waiting must cost no processor time and must not miss it.
static void idle_call(Word ctx, Word handle, Word id) {
    Bytes out = {0};
    pthread_t peer;
    Word busy = nanoseconds(CLOCK_PROCESS_CPUTIME_ID);
    assert(!pthread_create(&peer, NULL, late_answer, &id));
    Word code = tag(call(ctx, handle, 0, 5000, &out));
    assert(!pthread_join(peer, NULL) && !code && out.len == 1 && out.data[0] == 'b');
    assert(nanoseconds(CLOCK_PROCESS_CPUTIME_ID) - busy < 100000000);
    clear(&out);
}

static uint8_t calls(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word a = hirsel_core_entry_grant(cfg, 21, 0), b = hirsel_core_entry_grant(cfg, 21, 1);
    Word manager = hirsel_core_entry_grant(cfg, 17, 0);
    Bytes out = {0};
    assert(a && b && a != b);
    assert(tag(call(ctx, 10, 0, 500, &out)) == 4 && tag(call(ctx, UINTPTR_MAX, 0, 500, &out)) == 4);
    assert(tag(call(ctx, manager, 0, 500, &out)) == 4 && withdraw(ctx, manager, 0) == 4);
    assert(tag(call(ctx, a, 0, 0, &out)) == 20 && tag(call(ctx, a, 2, 500, &out)) == 22);
    argument.len = 65537;
    assert(tag(call(ctx, a, 0, 500, &out)) == 21);
    argument.len = 3;
    silent();

    static unsigned char payload[65536];
    for (size_t i = 0; i < sizeof payload; i++) payload[i] = i % 251;
    Word id = 0;
    authority(++id, GENERATION, birth, 5, 7, 60000, 8);
    call_reply(++id, 0, payload, sizeof payload);
    assert(!tag(call(ctx, a, 0, 10001, &out)));
    assert(out.len == sizeof payload && !memcmp(out.data, payload, sizeof payload));
    clear(&out);
    confirmed(id - 1, 1, NULL, 0);
    called(id, 1, 5, 10000, 0);
    answered(ctx, a, ++id, 1, 5, 1);

    for (int *p = (int[]){5,10,20,21,22,23,24,25,26,27,3,4,0}; *p; ++p) {
        call_reply(++id, *p, NULL, 0);
        assert(tag(call(ctx, a, 1, 1000, &out)) == (Word)*p && !out.len);
        called(id, 1, 5, 1000, 1);
        silent();
        if (*p == 3 || *p == 4) {
            authority(++id, GENERATION, birth, 5, 7, 60000, 8);
            call_reply(++id, 0, NULL, 0);
            assert(!tag(call(ctx, a, 0, 1000, &out)) && !out.len);
            confirmed(id - 1, 1, NULL, 0);
            called(id, 1, 5, 1000, 0);
        }
    }
    assert(hirsel_core_limit_enter(ctx, 16).ptr);
    call_reply(++id, 0, payload, 96);
    Outcome full = call(ctx, a, 0, 1000, &out);
    assert(!full.status && full.error == 2 && full.value == 96 && full.written == 16 && !out.data);
    hirsel_core_limit_exit(ctx);
    called(id, 1, 5, 1000, 0);

    // A lapsed reference renews before its next frame, and an older fence or
    // a zero validity never renews it.
    authority(++id, GENERATION, birth, 8, 1, 60000, 2);
    call_reply(++id, 4, NULL, 0);
    assert(tag(call(ctx, b, 0, 1000, &out)) == 4);
    confirmed(id - 1, 2, NULL, 0);
    called(id, 2, 8, 1000, 0);
    authority(++id, GENERATION, birth, 7, 1, 60000, 2);
    assert(tag(call(ctx, b, 0, 1000, &out)) == 5);
    confirmed(id, 2, NULL, 0);
    authority(++id, GENERATION, birth, 9, 1, 0, 2);
    assert(tag(call(ctx, b, 0, 1000, &out)) == 5);
    confirmed(id, 2, NULL, 0);
    authority(++id, GENERATION, birth, 9, 1, 60000, 2);
    call_reply(++id, 0, NULL, 0);
    assert(!tag(call(ctx, b, 0, 1000, &out)));
    confirmed(id - 1, 2, NULL, 0);
    called(id, 2, 9, 1000, 0);
    assert(tag(call(ctx, b, 1, 1000, &out)) == 4);
    silent();

    // Both calls must receive their own answers, even in reverse order.
    Word task = begin(ctx, &a), value;
    called(++id, 1, 5, 10000, 0);
    call_reply(id + 1, 0, "b", 1);
    call_reply(id, 0, "a", 1);
    assert(!tag(call(ctx, b, 0, 1000, &out)) && out.len == 1 && out.data[0] == 'b');
    clear(&out);
    called(++id, 2, 9, 1000, 0);
    Join j = hirsel_core_join(ctx, task, &value, 0);
    assert(!j.kind && !j.status && value == 'a');

    // The task that reads the stream delivers another's answer, and one that
    // is cancelled leaves the stream to the task that still waits.
    unsigned char cancel[17];
    task = begin(ctx, &a);
    called(++id, 1, 5, 10000, 0);
    Word first = id;
    idle_call(ctx, b, ++id);
    called(id, 2, 9, 5000, 0);
    Word second = begin(ctx, &b);
    called(++id, 2, 9, 10000, 0);
    hirsel_core_cancel(ctx, task);
    j = hirsel_core_join(ctx, task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    assert(recv(channel[1], cancel, sizeof cancel, MSG_WAITALL) == 17);
    assert(word(cancel) == 9 && cancel[8] == 11 && word(cancel + 9) == first);
    pthread_t peer;
    assert(!pthread_create(&peer, NULL, late_answer, &id));
    j = hirsel_core_join(ctx, second, &value, 0);
    assert(!j.kind && !j.status && value == 'b' && !pthread_join(peer, NULL));
    call_reply(first, 20, NULL, 0);

    // Revoking x withdraws its descendant z, waits for z's call and leaves
    // the sibling y and their parent working.
    Word x = narrower(ctx, a, 1, 0, 1), y = narrower(ctx, a, 3, 0, 0), z = narrower(ctx, x, 7, 0, 9);
    assert(places(ctx, a, (Word[]){8, 0, 0}, 3).error == 1 && places(ctx, 10, (Word[]){1, 0, 0}, 3).error == 1);
    assert(tag(call(ctx, z, 1, 1000, &out)) == 4);
    silent();
    answered(ctx, z, ++id, 1, 5, 0);
    task = begin(ctx, &z);
    called(++id, 1, 5, 10000, 0);
    Word held = id;
    assert(tag(call(ctx, x, 0, 1000, &out)) == 10);
    silent();
    answered(ctx, y, ++id, 1, 5, 1);
    assert(withdraw(ctx, x, 5) == 20);
    assert(tag(call(ctx, z, 0, 1000, &out)) == 4 && tag(call(ctx, x, 0, 1000, &out)) == 4);
    silent();
    answered(ctx, y, ++id, 1, 5, 1);
    call_reply(held, 0, "z", 1);
    assert(!withdraw(ctx, x, 1000) && !withdraw(ctx, x, 0));
    j = hirsel_core_join(ctx, task, &value, 0);
    assert(!j.kind && !j.status && value == 'z');
    answered(ctx, a, ++id, 1, 5, 0);
    Word brief = narrower(ctx, y, 1, 1, 0);
    assert(!usleep(2000));
    assert(tag(call(ctx, brief, 0, 1000, &out)) == 4);
    silent();
    answered(ctx, y, ++id, 1, 5, 1);

    // Delegation needs Delegate and the exact namespace, even on a local child.
    unsigned char room[8];
    Bytes to = {other, 41, 0}, key = {(unsigned char *)token, 16, 0}, made = {room, 0, 8};
    Word pass[] = {GENERATION, (Word)&to, 1, 5000, 2, (Word)&key, 1000, (Word)&made};
    assert(tag(places(ctx, y, pass, 5)) == 4 && tag(places(ctx, b, pass, 5)) == 4);
    assert(tag(places(ctx, y, (Word[]){77, 1000}, 6)) == 4);
    Word wrong_gens[] = {0, GENERATION - 1, GENERATION + 1, ((Word)GENERATION << 32) | GENERATION, UINTPTR_MAX};
    for (size_t i = 0; i < sizeof wrong_gens / sizeof wrong_gens[0]; ++i) {
        pass[0] = wrong_gens[i];
        assert(tag(places(ctx, a, pass, 5)) == 4);
        pass[6] = 0;
        assert(tag(places(ctx, a, pass, 5)) == 4);
        pass[6] = 1000;
    }
    pass[0] = GENERATION;
    pass[4] = 0;
    assert(tag(places(ctx, a, pass, 5)) == 22);
    pass[4] = 2;
    silent();
    put(payload, 77);
    call_reply(++id, 0, payload, 8);
    assert(!tag(places(ctx, a, pass, 5)) && made.len == 8 && word(room) == 77);
    unsigned char data[256];
    assert(frame_in(data, sizeof data) == 163);
    bound_frame(data, 24, id, 1, 5, 1000);
    assert(word(data + 86) == GENERATION && !memcmp(data + 94, other, 41));
    assert(word32(data + 135) == 1 && word32(data + 139) == 5000 && word32(data + 143) == 2);
    assert(!memcmp(data + 147, token, 16));
    call_reply(++id, 0, NULL, 0);
    assert(!tag(places(ctx, a, (Word[]){77, 1000}, 6)));
    assert(frame_in(data, sizeof data) == 94);
    bound_frame(data, 25, id, 1, 5, 1000);
    assert(word(data + 86) == 77);

    // The local budget becomes a durable parent. The delegation, local
    // calls and revocation all name it, while the sibling keeps the root.
    Word limited = narrower(ctx, a, 5, 60000, 2);
    unsigned char scope_reply[77] = {0};
    put(scope_reply, GENERATION);
    memcpy(scope_reply + 8, birth, 41);
    put(scope_reply + 49, 901);
    put(scope_reply + 57, 5);
    put32(scope_reply + 65, 5);
    put32(scope_reply + 69, 59000);
    put32(scope_reply + 73, 2);
    made.len = 0;
    call_reply(++id, 0, scope_reply, sizeof scope_reply);
    put(payload, 902);
    call_reply(++id, 0, payload, 8);
    assert(!tag(places(ctx, limited, pass, 5)) && word(room) == 902);
    assert(frame_in(data, sizeof data) == 118 && data[0] == 22 && word(data + 1) == id - 1);
    assert(word(data + 21) == 89 && !word(data + 29) && word(data + 86) == GRANT);
    assert(word32(data + 102) == 5 && word32(data + 106) == 2 && word(data + 110));
    assert(frame_in(data, sizeof data) == 163 && data[0] == 24 && word(data + 70) == 901);
    call_reply(++id, 0, NULL, 0);
    assert(!tag(call(ctx, limited, 0, 1000, &out)));
    assert(frame_in(data, sizeof data) == 98 && data[0] == 23 && word(data + 70) == 901);
    call_reply(++id, 0, NULL, 0);
    assert(!withdraw(ctx, limited, 1000));
    assert(frame_in(data, sizeof data) == 94 && data[0] == 25);
    assert(word(data + 70) == 901 && word(data + 86) == 901);
    assert(tag(call(ctx, limited, 0, 1000, &out)) == 4);
    answered(ctx, y, ++id, 1, 5, 1);

    // An opened reference carries its exact claim and refuses any other.
    Bytes scope = {(unsigned char *)"docs", 4, 0}, target = {birth, 41, 0}, entry = {(unsigned char *)"edit", 4, 0};
    Word within = hirsel_core_host_io(ctx, 231, manager, (Word)&scope, 0, 0).value;
    Word listing = hirsel_core_host_io(ctx, 231, within, 2, 1, 0).value;
    Word open[] = {GENERATION, (Word)&target, (Word)&entry};
    assert(within && listing && places(ctx, listing, open, 1).error == 1 && places(ctx, a, open, 1).error == 1);
    open[0] = 0;
    assert(places(ctx, within, open, 1).error == 1);
    open[0] = GENERATION;
    birth[40] = '0';
    assert(places(ctx, within, open, 1).error == 1);
    birth[40] = 'a';
    Word opened = tag(places(ctx, within, open, 1));
    assert(opened);
    silent();
    unsigned char claim[98] = {0};
    put(claim, GENERATION);
    memcpy(claim + 8, birth, 41);
    put(claim + 49, 4);
    memcpy(claim + 57, "edit", 4);
    put(claim + 61, 3);
    put(claim + 69, 1);
    put(claim + 77, 4);
    memcpy(claim + 85, "docs", 4);
    authority(++id, GENERATION, other, 1, 1, 60000, 1);
    assert(tag(call(ctx, opened, 0, 1000, &out)) == 5);
    confirmed(id, 3, claim, sizeof claim);
    silent();
    // An App keeps its Places in one member's namespace, so the answer may name another
    // generation than this stream's. Calls carry the one it names.
    target_generation = GENERATION + 1;
    authority(++id, target_generation, birth, 1, 1, 60000, 1);
    call_reply(++id, 0, NULL, 0);
    assert(!tag(call(ctx, opened, 0, 1000, &out)));
    confirmed(id - 1, 3, claim, sizeof claim);
    called(id, 3, 1, 1000, 0);
    target_generation = GENERATION;

    task = begin(ctx, &a);
    called(++id, 1, 5, 10000, 0);
    hirsel_core_cancel(ctx, task);
    j = hirsel_core_join(ctx, task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    assert(recv(channel[1], cancel, sizeof cancel, MSG_WAITALL) == 17);
    assert(word(cancel) == 9 && cancel[8] == 11 && word(cancel + 9) == id);
    // Cancelled and expired requests retain credit until their answers arrive.
    Word late = id;
    for (int i = 0; i < 7; ++i) {
        assert(tag(call(ctx, a, 0, 10, &out)) == 24);
        called(++id, 1, 5, 10, 0);
    }
    assert(tag(call(ctx, a, 0, 1000, &out)) == 10);
    call_reply(late, 0, payload, 96);
    answered(ctx, a, ++id, 1, 5, 0);

    // A root that has named one birth is closed by an answer naming another.
    call_reply(late + 1, 20, NULL, 0);
    call_reply(++id, 3, NULL, 0);
    assert(tag(call(ctx, b, 0, 1000, &out)) == 3);
    called(id, 2, 9, 1000, 0);
    call_reply(late + 2, 20, NULL, 0);
    authority(++id, GENERATION, other, 10, 1, 60000, 2);
    assert(tag(call(ctx, b, 0, 1000, &out)) == 3);
    confirmed(id, 2, NULL, 0);
    assert(tag(call(ctx, b, 0, 1000, &out)) == 4);
    silent();

    assert(!shutdown(channel[1], SHUT_WR));
    assert(tag(call(ctx, a, 0, 1000, &out)) == 24 && !out.len);
    called(++id, 1, 5, 1000, 0);
    assert(tag(call(ctx, a, 0, 1000, &out)) == 5);
    assert(withdraw(ctx, a, 1000) == 24 && !withdraw(ctx, opened, 0));
    return 0;
}

static uint8_t invalid_reply(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word a = hirsel_core_entry_grant(cfg, 21, 0);
    Bytes out = {0};
    authority(1, GENERATION + 1, birth, 5, 1, 60000, 1);
    assert(tag(call(ctx, a, 0, 1000, &out)) == 5 && !out.len && !out.data);
    confirmed(1, 1, NULL, 0);
    authority(2, 0, birth, 5, 1, 60000, 1);
    assert(tag(call(ctx, a, 0, 1000, &out)) == 5 && !out.len && !out.data);
    confirmed(2, 1, NULL, 0);
    authority(3, GENERATION, birth, 5, 1, 60000, 1);
    call_reply(4, 0, NULL, 0);
    assert(!tag(call(ctx, a, 0, 1000, &out)) && !out.len && !out.data);
    confirmed(3, 1, NULL, 0);
    called(4, 1, 5, 1000, 0);
    // A refusal carrying bytes cannot establish what happened to the call.
    call_reply(5, 4, "unexpected", 10);
    assert(tag(call(ctx, a, 0, 1000, &out)) == 24 && !out.len && !out.data);
    called(5, 1, 5, 1000, 0);
    assert(tag(call(ctx, a, 0, 1000, &out)) == 5);
    return 0;
}

static uint8_t unbound_calls(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word a = hirsel_core_entry_grant(cfg, 21, 0);
    Bytes out = {0};
    unsigned char room[8];
    Bytes to = {other, 41, 0}, key = {(unsigned char *)token, 16, 0}, made = {room, 0, 8};
    Word pass[] = {GENERATION, (Word)&to, 1, 5000, 2, (Word)&key, 1000, (Word)&made};
    assert(a);
    assert(tag(call(ctx, a, 0, 1000, &out)) == 4 && !out.len && !out.data);
    assert(tag(places(ctx, a, pass, 5)) == 4);
    pass[0] = 0;
    assert(tag(places(ctx, a, pass, 5)) == 4);
    silent();
    return 0;
}

static void call_run_env(Word kind, Entry entry, int status, bool bound) {
    Word params[] = {9,0,kind,0,kind,1,17,0};
    // The linker sets no authority bit for a Places or Ref row.
    Word input[40] = {1048576,[5]=512,[7]=(Word)params,[8]=4};
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    char fd[48];
    if (bound) {
        snprintf(fd, sizeof fd, "%d:%llu", channel[0], (unsigned long long)GENERATION);
    } else {
        snprintf(fd, sizeof fd, "%d", channel[0]);
    }
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(hirsel_core_os_run(input, 0, entry) == status);
    assert(!getenv("HIRSEL_PLACES") && fcntl(channel[0], F_GETFD) == -1 && errno == EBADF);
    assert(!close(channel[1]));
}

static void call_run(Word kind, Entry entry, int status) {
    call_run_env(kind, entry, status, true);
}

int main(void) {
    Word params[] = {1,0,17,0,17,1,9,0};
    Word rule[11] = {[2]=0x7f000001, [3]=32 | (Word)8000 << 16 | (Word)8000 << 32};
    Word input[40] = {1048576, [5]=(1 << 17) | 514, [7]=(Word)params, [8]=4, [9]=(Word)rule, [10]=1};
    assert(!unsetenv("HIRSEL_RESOLVER_INSTANCE"));
    for (int i = 0; i < 3; ++i) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
        char fd[48];
        snprintf(fd, sizeof fd, "%d:%llu", channel[0], (unsigned long long)GENERATION);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(!hirsel_core_os_run(input, 0, i ? refuse : exercise));
        assert(!close(channel[1]));
        // The run closed the links its program left open.
        for (int k = 0; i == 0 && k < 2; ++k) {
            assert(!recv(left[k], &fd, 1, MSG_DONTWAIT) && !close(left[k]));
        }
    }
    call_run(22, calls, 103);
    call_run(21, invalid_reply, 0);
    call_run_env(21, unbound_calls, 0, false);
    call_run(21, calls, 0);
    puts("Place links, references, attenuation, revocation, delegation, replies and close passed");
}
