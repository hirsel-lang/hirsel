#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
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
extern Outcome hirsel_core_hub_call(Word, Word, const Bytes *, uint32_t, Bytes *, Word);
extern Outcome hirsel_core_child_call(Word, Word, const Bytes *, uint32_t, const Bytes *, uint32_t, Bytes *, Word);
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
static const unsigned char token[16] = "0123456789abcdef";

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

static void request(Word id, int policy) {
    unsigned char data[256];
    Word n;
    assert(recv(channel[1], &n, 8, MSG_WAITALL) == 8);
    assert(n == 63 + sizeof base - 1 + 25 + 11 + 8);
    assert(recv(channel[1], data, n, MSG_WAITALL) == (ssize_t)n);
    assert(data[0] == 12 && word(data + 1) == id);
    uint32_t ms;
    memcpy(&ms, data + 9, 4);
    assert(ms && ms <= 10000 && !memcmp(data + 13, birth, 41));
    assert(word(data + 54) == sizeof base - 1 && !memcmp(data + 62, base, sizeof base - 1));
    unsigned char *tail = data + 62 + sizeof base - 1;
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

static uint8_t exercise(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word root = hirsel_core_entry_grant(cfg, 17, 0);
    Word called = hirsel_core_entry_grant(cfg, 17, 1);
    Bytes prefix = {(unsigned char *)"a\0b",3,3};
    Word p = hirsel_core_host_io(ctx, 231, root, (Word)&prefix, 0, 0).value;
    Word scoped = hirsel_core_host_io(ctx, 231, p, (Word)&(Bytes){0}, 0, 0).value;
    prefix.data = (unsigned char *)"bad";
    Word disjoint = hirsel_core_host_io(ctx, 231, p, (Word)&prefix, 0, 0).value;
    Bytes target = {birth,42,42}, url = {base,sizeof base - 1,0}, out = {0};
    Word open_args[] = {2,(Word)&target,(Word)&url,8192,(Word)&out};
    Word accept_args[] = {4,(Word)&out};
    assert(root && scoped && disjoint && called);
    Word entry = hirsel_core_place_serving_bind(ctx, false, true);
    assert(entry && !hirsel_core_place_serving_bind(ctx, false, true));
    for (int i = 0; i < 5; i++) assert(io(ctx, root, 0, i) == 4);
    assert(io(ctx, 1, 4, 2) == 4 && io(ctx, 1, 1, 5) == 4);
    assert(io(ctx, 999, (Word)&out, 0) == 3 && io(ctx, 999, (Word)&out, 1) == 3);
    assert(!io(ctx, 999, 3, 2));
    assert(io(ctx, root, (Word)accept_args, 3) == 4);
    assert(io(ctx, called, (Word)open_args, 4) == 4);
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

static bool child;
static Bytes target = {birth, 41, 0}, argument = {(unsigned char *)"a\0b", 3, 0};

static void call_request(Word id, Word slot, uint32_t max, int wake) {
    unsigned char data[80];
    Word n, header = child ? 71 : 29;
    assert(recv(channel[1], &n, 8, MSG_WAITALL) == 8 && n == header + argument.len);
    assert(recv(channel[1], data, n, MSG_WAITALL) == (ssize_t)n);
    assert(data[0] == (child ? 10 : 9) && word(data + 1) == id && word(data + 9) == slot);
    uint32_t ms;
    memcpy(&ms, data + 17, 4);
    assert(ms && ms <= max);
    if (child) assert(data[21] == wake && !memcmp(data + 22, birth, 41));
    assert(word(data + header - 8) == argument.len && !memcmp(data + header, argument.data, 3));
}

static void call_reply(Word id, int status, const void *payload, Word n) {
    unsigned char frame[18] = {[8]=128, [17]=status};
    put(frame, n + 10);
    put(frame + 9, id);
    assert(write(channel[1], frame, 5) == 5);
    assert(write(channel[1], frame + 5, 13) == 13);
    if (n) assert(write(channel[1], payload, n) == (ssize_t)n);
}

static Outcome call(Word ctx, Word handle, uint32_t timeout, Bytes *out) {
    if (child) return hirsel_core_child_call(ctx, handle, &target, 1, &argument, timeout, out, 11);
    return hirsel_core_hub_call(ctx, handle, &argument, timeout, out, 11);
}

static Word tag(Outcome r) {
    assert(!r.status && !r.error && !r.kind && !r.written);
    return r.value;
}

static uint8_t waiting_call(Word ctx, Word *result, Word *input) {
    Bytes out = {0};
    Outcome r = call(ctx, *input, 10000, &out);
    if (r.status) {
        assert(r.status == 1 && !r.error && !out.len && !out.data);
        return r.status;
    }
    assert(!tag(r) && out.len == 1);
    *result = out.data[0];
    clear(&out);
    return 0;
}

static uint8_t calls(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word a = hirsel_core_entry_grant(cfg, child ? 22 : 21, 0);
    Word b = hirsel_core_entry_grant(cfg, child ? 22 : 21, 1);
    Bytes out = {0};
    assert(a && b && a != b);
    assert(tag(call(ctx, 10, 500, &out)) == 4 && tag(call(ctx, UINTPTR_MAX, 500, &out)) == 4);
    assert(tag(call(ctx, a, 0, &out)) == 20);
    if (child) {
        assert(tag(hirsel_core_hub_call(ctx, a, &argument, 500, &out, 0)) == 4);
        assert(tag(hirsel_core_child_call(ctx, a, &target, 2, &argument, 500, &out, 0)) == 22);
        birth[40] = '0';
        assert(tag(call(ctx, a, 500, &out)) == 22);
        birth[40] = 'a';
    } else {
        assert(tag(hirsel_core_child_call(ctx, a, &target, 0, &argument, 500, &out, 0)) == 4);
    }
    argument.len = 65537;
    assert(tag(call(ctx, a, 500, &out)) == 21);
    argument.len = 3;
    assert(recv(channel[1], birth, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);

    static unsigned char payload[65536];
    for (size_t i = 0; i < sizeof payload; i++) payload[i] = i % 251;
    Word id = 0;
    call_reply(++id, 0, payload, sizeof payload);
    Word args[] = {(Word)&target, 0, (Word)&argument, 10001, (Word)&out};
    assert(!tag(hirsel_core_host_io(ctx, 250, b, (Word)(args + (child ? 0 : 2)), child, 11)));
    assert(out.len == sizeof payload && !memcmp(out.data, payload, sizeof payload));
    clear(&out);
    call_request(id, 2, 10000, 0);
    for (int *p = (int[]){3,4,5,10,20,21,22,23,24,0}; *p; ++p) {
        call_reply(++id, *p, NULL, 0);
        assert(tag(call(ctx, a, 1000, &out)) == (Word)*p && !out.len);
        call_request(id, 1, 1000, 1);
    }
    assert(hirsel_core_limit_enter(ctx, 16).ptr);
    call_reply(++id, 0, payload, 96);
    Outcome full = call(ctx, b, 1000, &out);
    assert(!full.status && full.error == 2 && full.value == 96 && full.written == 16 && !out.data);
    hirsel_core_limit_exit(ctx);
    call_request(id, 2, 1000, 1);

    // Both calls must receive their own answers, even in reverse order.
    Value w = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &a, waiting_call, (Layout){w,w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    call_request(++id, 1, 10000, 1);
    call_reply(id + 1, 0, "b", 1);
    call_reply(id, 0, "a", 1);
    assert(!tag(call(ctx, b, 1000, &out)) && out.len == 1 && out.data[0] == 'b');
    clear(&out);
    call_request(++id, 2, 1000, 1);
    Word value;
    Join j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.kind && !j.status && value == 'a');

    s = hirsel_core_spawn(ctx, 10, 65536, &a, waiting_call, (Layout){w,w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    call_request(++id, 1, 10000, 1);
    hirsel_core_cancel(ctx, s.task);
    j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    unsigned char cancel[17];
    assert(recv(channel[1], cancel, sizeof cancel, MSG_WAITALL) == 17);
    assert(word(cancel) == 9 && cancel[8] == 11 && word(cancel + 9) == id);
    // Cancelled and expired requests retain credit until their answers arrive.
    Word late = id;
    for (int i = 0; i < 7; ++i) {
        assert(tag(call(ctx, b, 10, &out)) == 24);
        call_request(++id, 2, 10, 1);
    }
    assert(tag(call(ctx, a, 1000, &out)) == 10);
    call_reply(late, 0, payload, 96);
    call_reply(++id, 0, "ok", 2);
    assert(!tag(call(ctx, a, 1000, &out)) && out.len == 2 && !memcmp(out.data, "ok", 2));
    clear(&out);
    call_request(id, 1, 1000, 1);
    call_reply(late + 1, 20, NULL, 0);
    assert(!shutdown(channel[1], SHUT_WR));
    assert(tag(call(ctx, a, 1000, &out)) == 24 && !out.len);
    call_request(++id, 1, 1000, 1);
    assert(tag(call(ctx, a, 1000, &out)) == 5);
    return 0;
}

static uint8_t unbound(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Bytes out = {0};
    assert(tag(call(ctx, hirsel_core_entry_grant(cfg, 21, 0), 500, &out)) == 4);
    return 0;
}

static uint8_t invalid_reply(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    Word a = hirsel_core_entry_grant(cfg, child ? 22 : 21, 0);
    Bytes out = {0};
    call_reply(1, 0, NULL, 0);
    assert(!tag(call(ctx, a, 1000, &out)) && !out.len && !out.data);
    call_request(1, 1, 1000, 1);
    // A refusal carrying bytes cannot establish what happened to the call.
    call_reply(2, 4, "unexpected", 10);
    assert(tag(call(ctx, a, 1000, &out)) == 24 && !out.len && !out.data);
    call_request(2, 1, 1000, 1);
    assert(tag(call(ctx, a, 1000, &out)) == 5);
    return 0;
}

static void call_run(bool to_child, const char *role, Entry entry, int status) {
    child = to_child;
    Word kind = child ? 22 : 21;
    Word params[] = {9,0,kind,0,kind,1};
    Word args[] = {(Word)role,strlen(role)};
    Word input[40] = {1048576,(Word)args,1,[5]=(1 << kind) | 512,[7]=(Word)params,[8]=3};
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    char fd[32];
    snprintf(fd, sizeof fd, "%d", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(hirsel_core_os_run(input, 0, entry) == status);
    assert(!getenv("HIRSEL_PLACES") && fcntl(channel[0], F_GETFD) == -1 && errno == EBADF);
    assert(!close(channel[1]));
}

int main(void) {
    Word params[] = {1,0,17,0,17,(Word)1 << 63,9,0};
    Word rule[11] = {[2]=0x7f000001, [3]=32 | (Word)8000 << 16 | (Word)8000 << 32};
    Word input[40] = {1048576, [5]=(1 << 17) | 514, [7]=(Word)params, [8]=4, [9]=(Word)rule, [10]=1};
    assert(!unsetenv("HIRSEL_RESOLVER_INSTANCE"));
    for (int i = 0; i < 3; ++i) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
        char fd[32];
        snprintf(fd, sizeof fd, "%d", channel[0]);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(!hirsel_core_os_run(input, 0, i ? refuse : exercise));
        assert(!close(channel[1]));
    }
    call_run(false, "", unbound, 0);
    call_run(false, "--hirsel-caller=caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa0", calls, 103);
    call_run(true, "--hirsel-generation=0", calls, 103);
    call_run(false, "--hirsel-caller=caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", invalid_reply, 0);
    call_run(true, "--hirsel-generation=42", invalid_reply, 0);
    call_run(false, "--hirsel-caller=caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", calls, 0);
    call_run(true, "--hirsel-generation=42", calls, 0);
    puts("Place links, typed Hub and ChildCall grants, replies, cancellation and close passed");
}
