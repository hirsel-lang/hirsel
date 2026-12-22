#define _POSIX_C_SOURCE 200809L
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
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { const void *data; Word len, cap; } Bytes;
// Inspect the private registry without adding a guest operation for tests.
typedef struct Places {
    Word next, family, lock, provider, param;
    struct Places *parent;
    Word operations, closed, length;
    struct Places *strongest;
    unsigned char prefix[];
} Places;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);

static int channel[2];
static unsigned runs;

extern Outcome hirsel_core_places_manage(Word, Word, const Bytes *, Bytes *, Word);
static void word(void *p, Word n) { memcpy(p, &n, 8); }
static Word get(const void *p) { Word n; memcpy(&n, p, 8); return n; }

static void answer(const void *p, Word n) {
    assert(write(channel[1], &n, 8) == 8);
    assert(write(channel[1], p, n) == (ssize_t)n);
}

static void request(unsigned char *dst, Word n) {
    Word size;
    assert(recv(channel[1], &size, 8, MSG_WAITALL) == 8 && size == n);
    assert(recv(channel[1], dst, n, MSG_WAITALL) == (ssize_t)n);
}

static Word manage(Word ctx, const void *handle, const void *p, Word n, Bytes *out) {
    Bytes input = {p, n, 0};
    out->len = 0;
    Outcome r = hirsel_core_places_manage(ctx, (Word)handle, &input, out, 0);
    assert(!r.status && !r.error);
    return r.value;
}

static void silent(void) {
    char byte;
    assert(recv(channel[1], &byte, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);
}

static Word field(unsigned char *dst, const void *p, Word n) {
    word(dst, n);
    memcpy(dst + 8, p, n);
    return n + 8;
}

static Places *restricted(Word ctx, Places *parent, Word mask) {
    Outcome r = hirsel_core_host_io(ctx, 231, (Word)parent, mask, 1, 7);
    assert(!r.status && !r.error && r.value);
    return (Places *)r.value;
}

static void management(Word ctx, Places *root, Places *a, Places *empty) {
    unsigned char stage[20] = {14, 7}, response[96] = {0}, frame[256] = {0};
    field(stage + 9, "abc", 3);
    Bytes input = {stage, sizeof stage, 0}, output = {response, 0, sizeof response};
    Word args[] = {(Word)&input, (Word)&output};
    assert(manage(ctx, (void *)UINTPTR_MAX, stage, sizeof stage, &output) == 4);
    assert(manage(ctx, empty, stage, sizeof stage, &output) == 4);
    word(stage + 9, UINT64_MAX);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 4);
    word(stage + 9, 3);
    word(stage + 1, 0);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 4);
    word(stage + 1, 7);
    silent();
    unsigned char payload[92] = {0, 7};
    payload[91] = 123;
    answer(payload, sizeof payload);
    output.len = 0;
    Outcome r = hirsel_core_host_io(ctx, 250, (Word)root, (Word)args, 2, 0);
    assert(!r.value && !r.status && !r.error && output.len == 91 && !memcmp(response, payload + 1, 91));
    request(frame, 45);
    assert(!memcmp(frame, stage, 20) && !memcmp(frame + 20, (char[25]){0}, 25));

    // Each operation needs its own right. The holder of only that right is
    // served and the holder of every other right is refused unsent.
    static const char place[] = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    static const struct { int op; Word right; } rows[] = {{1,1},{3,2},{15,2},{2,4},{6,16},{17,128}};
    for (unsigned i = 0; i < sizeof rows / sizeof *rows; ++i) {
        unsigned char req[160] = {rows[i].op, 7};
        Word n = 9;
        if (rows[i].op == 3) n += 9;
        else if (rows[i].op == 17) n += field(req + n, "x", 1);
        else {
            n += field(req + n, "a\0b", 3);
            if (rows[i].op == 1) { ++n; n += field(req + n, "seed", 4); }
            else { memcpy(req + n, place, 41); n += 41; }
            if (rows[i].op != 15) n += 16;
            if (rows[i].op == 6) n += field(req + n, "", 0);
        }
        assert(manage(ctx, restricted(ctx, root, 8191 & ~rows[i].right), req, n, &output) == 4);
        assert(manage(ctx, restricted(ctx, root, rows[i].right), req, n - 1, &output) == 4);
        silent();
        answer("\004", 1);
        assert(manage(ctx, restricted(ctx, root, rows[i].right), req, n, &output) == 4 && !output.len);
        request(frame, n + 33);
        assert(!memcmp(frame, req, n) && !get(frame + n) && get(frame + n + 8) == 1);
        if (rows[i].op == 2) {
            req[9 + 11 + 40] = '0';
            assert(manage(ctx, root, req, n, &output) == 4);
            silent();
        }
    }

    unsigned char ensure[45] = {1, 7};
    field(ensure + 9, "a\0x", 3);
    assert(manage(ctx, a, ensure, sizeof ensure, &output) == 4);
    silent();
    ensure[19] = 'b';
    answer("\004", 1);
    assert(manage(ctx, empty, ensure, sizeof ensure, &output) == 4 && !output.len);
    request(frame, 98);
    unsigned char *tail = frame + 45;
    assert(!memcmp(frame, ensure, 45) && !get(tail) && get(tail + 8) == 3);
    assert(get(tail + 16) == 3 && !memcmp(tail + 24, "a\0b", 3));
    assert(get(tail + 27) == 1 && tail[35] == 'a' && !get(tail + 36) && !get(tail + 44) && !tail[52]);
    stage[0] = 5;
    answer("\000bad", 4);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 25);
    request(frame, 45);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 5);
}

static uint8_t lost(Word ctx, Word cfg, Word out) {
    (void)out;
    unsigned char ensure[45] = {1, 7}, response[8], frame[80];
    field(ensure + 9, "a\0b", 3);
    Bytes output = {response, 0, sizeof response};
    assert(!shutdown(channel[1], SHUT_WR));
    assert(manage(ctx, (void *)hirsel_core_entry_grant(cfg, 17, 0), ensure, sizeof ensure, &output) == 24);
    request(frame, 70);
    return 0;
}

static Places *within(Word ctx, Places *parent, const void *data, size_t n) {
    Bytes b = {data, n, n};
    Outcome r = hirsel_core_host_io(ctx, 231, (Word)parent, (Word)&b, 0, 7);
    assert(!r.status && !r.error && r.value && !r.written);
    Places *p = (Places *)r.value;
    assert(p != parent && p->parent == parent && p->param == parent->param);
    assert(p->provider == parent->provider && p->length == n);
    assert(!n || !memcmp(p->prefix, data, n));
    return p;
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    ++runs;
    assert(!getenv("HIRSEL_PLACES"));
    Places *root = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    Places *second = (Places *)hirsel_core_entry_grant(cfg, 17, 1);
    assert(root && root->param == 0 && root->provider == (Word)channel[0] && root->operations == 8191);
    assert(second && second != root && second->param == 1);

    unsigned char raw[] = {'a', 0, 'b'};
    Places *a = within(ctx, root, raw, sizeof raw);
    memset(raw, 'z', sizeof raw);
    assert(!memcmp(a->prefix, "a\0b", 3));
    Places *wider = within(ctx, a, "a", 1);
    Places *empty = within(ctx, wider, NULL, 0);
    assert(empty->strongest == a && empty->operations == root->operations);
    Places *deep = within(ctx, empty, "a\0bc", 4);
    assert(deep->strongest == deep && deep->operations == root->operations);
    Places *disjoint = within(ctx, empty, "a\0d", 3);
    assert(!disjoint->operations && !within(ctx, disjoint, "a\0b", 3)->operations);
    assert(within(ctx, root, "z", 1)->operations == 8191 && a->operations == 8191);

    Places *reader = restricted(ctx, a, 2);
    assert(reader->operations == 2 && reader->strongest == a && !restricted(ctx, reader, 8189)->operations);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, 8192, 1, 7).error == 1);

    Bytes b = {"a", 1, 1};
    Word other = hirsel_core_host_io(ctx, 230, 0, 0, 0, 7).value;
    assert(other);
    assert(hirsel_core_host_io(ctx, 231, other, (Word)&b, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, 0, (Word)&b, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, UINTPTR_MAX, (Word)&b, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, 0, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, (Word)&b, 2, 7).error == 1);
    assert(hirsel_core_limit_enter(ctx, 32).ptr);
    Outcome full = hirsel_core_host_io(ctx, 231, (Word)a, (Word)&b, 0, 7);
    assert(!full.status && full.error == 2 && full.value == 33 && full.written == 32);
    hirsel_core_limit_exit(ctx);
    assert(within(ctx, a, NULL, 0)->operations == 8191);
    management(ctx, root, a, empty);
    return 0;
}

int main(void) {
    Word params[] = {17, 0, 17, 1};
    Word input[40] = {[0]=65536, [5]=1 << 17, [7]=(Word)params, [8]=2};
    assert(!unsetenv("HIRSEL_PLACES"));
    assert(hirsel_core_os_run(input, 0, exercise) == 103 && !runs);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    char fd[32];
    snprintf(fd, sizeof fd, "%d", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    assert(fcntl(channel[0], F_GETFD) == -1 && errno == EBADF);
    assert(read(channel[1], fd, 1) == 0);
    assert(!close(channel[1]));
    for (int retired = 0; retired < 2; ++retired) {
        params[1] = (Word)retired << 63;
        input[8] = 1;
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
        snprintf(fd, sizeof fd, "%d", channel[0]);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(hirsel_core_os_run(input, 0, lost) == (retired ? 103 : 0));
        assert(!close(channel[1]));
    }
    puts("Places prefixes, separate rights, provider retention, refusals and capacity passed");
}
