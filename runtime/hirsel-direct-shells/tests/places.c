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
    Word generation;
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

static Word template(unsigned char *dst, bool some) {
    dst[0] = some;
    return some ? 1 + field(dst + 1, "0123456789abcdef0123456789abcdef", 32) : 1;
}

static Places *restricted(Word ctx, Places *parent, Word mask) {
    Outcome r = hirsel_core_host_io(ctx, 231, (Word)parent, mask, 1, 7);
    assert(!r.status && !r.error && r.value);
    return (Places *)r.value;
}

static Word generation(Word ctx, Word handle) {
    Outcome r = hirsel_core_host_io(ctx, 231, handle, 0, 2, 7);
    assert(!r.status && !r.written && r.error == !r.value);
    return r.value;
}

static Outcome opened(Word ctx, Places *handle, Word named) {
    Bytes birth = {"caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 41, 0}, entry = {"edit", 4, 0};
    Word args[] = {named, (Word)&birth, (Word)&entry};
    return hirsel_core_host_io(ctx, 250, (Word)handle, (Word)args, 1, 0);
}

static void generations(Word ctx, Places *root, Places *narrow) {
    Word other = hirsel_core_host_io(ctx, 230, 0, 0, 0, 7).value;
    assert(generation(ctx, (Word)root) == 7 && generation(ctx, (Word)narrow) == 7);
    assert(!generation(ctx, 0) && !generation(ctx, UINTPTR_MAX) && !generation(ctx, other));
    Outcome ref = opened(ctx, root, 7);
    assert(!ref.error && ref.value && !generation(ctx, ref.value));
    unsigned char list[18] = {3}, response[8], frame[64];
    Bytes output = {response, 0, sizeof response};
    static const Word wrong[] = {0, 6, 8, (Word)7 << 32 | 7, UINT64_MAX};
    for (unsigned i = 0; i < sizeof wrong / sizeof *wrong; ++i) {
        word(list + 1, wrong[i]);
        assert(manage(ctx, root, list, sizeof list, &output) == 4);
        assert(opened(ctx, root, wrong[i]).error == 1);
    }
    silent();
    word(list + 1, 7);
    answer("\002", 1);
    assert(manage(ctx, root, list, sizeof list, &output) == 2);
    request(frame, 43);
    assert(!memcmp(frame, list, 18));
}

static uint8_t unbound(Word ctx, Word cfg, Word out) {
    (void)out;
    Places *root = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    unsigned char list[18] = {3}, response[8];
    Bytes output = {response, 0, sizeof response};
    assert(root && !generation(ctx, (Word)root));
    for (Word named = 0; named < 2; ++named) {
        word(list + 1, named);
        assert(manage(ctx, root, list, sizeof list, &output) == 4 && opened(ctx, root, named).error == 1);
    }
    silent();
    return 0;
}

// Each operation of docs/spec/launch.md with the status README.md gives it once its answer
// is lost: 24 or 25 for a change that may have happened, 5 for a read.
static const struct { unsigned char op, lost; } losses[] = {
    {1,24}, {2,24}, {3,5}, {5,25}, {6,25}, {7,25}, {8,25}, {14,24}, {15,5},
    {16,24}, {17,24}, {18,24}, {19,24}, {20,24}, {21,24}
};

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
    for (unsigned op = 0; op < 256; ++op) {
        bool known = false;
        for (unsigned i = 0; i < sizeof losses / sizeof *losses; ++i) known |= losses[i].op == op;
        if (known) continue;
        unsigned char req[20] = {op, 7};
        field(req + 9, "abc", 3);
        assert(manage(ctx, root, req, sizeof req, &output) == 4);
    }
    silent();
    static const struct { int op; Word right; } rows[] = {{1,1},{1,1},{3,2},{15,2},{2,4},{6,16},{17,128}};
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
            if (rows[i].op == 1) n += template(req + n, i);
        }
        assert(manage(ctx, restricted(ctx, root, 16383 & ~rows[i].right), req, n, &output) == 4);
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

    unsigned char hosted[] = {21, 1, 0, 0, 0, 0, 0, 0, 0, 42};
    Places *only = restricted(ctx, root, 8192);
    Bytes question = {hosted, sizeof hosted, 0};
    Word inputs[] = {(Word)&question, (Word)&output};
    output.len = 0;
    assert(hirsel_core_host_io(ctx, 250, (Word)only, (Word)inputs, 7, 0).value == 4);
    for (Word n = 0; n < sizeof hosted; ++n)
        assert(manage(ctx, only, hosted, n, &output) == 4);
    for (Word n = 0; n < 3; ++n) {
        word(hosted + 1, n == 2 ? UINT64_MAX : n * 2);
        assert(manage(ctx, only, hosted, sizeof hosted, &output) == 4);
    }
    word(hosted + 1, 1);
    assert(manage(ctx, a, hosted, sizeof hosted, &output) == 4);
    assert(manage(ctx, restricted(ctx, root, 8191), hosted, sizeof hosted, &output) == 4);
    assert(manage(ctx, only, stage, sizeof stage, &output) == 4);
    silent();
    answer("\000ok", 3);
    assert(!manage(ctx, only, hosted, sizeof hosted, &output));
    assert(output.len == 2 && !memcmp(response, "ok", 2));
    request(frame, sizeof hosted);
    assert(!memcmp(frame, hosted, sizeof hosted));

    // Offsets are from the template: its flag, its length and its hash.
    unsigned char bad[88] = {1, 7};
    field(bad + 9, "a\0b", 3);
    for (unsigned i = 0; i < 5; ++i) {
        Word n = 45 + template(bad + 45, i != 4);
        if (i == 0) bad[45] = 2;
        if (i == 1) word(bad + 46, 31), --n;
        if (i == 2) word(bad + 46, 33), ++n;
        if (i == 3) word(bad + 46, UINT64_MAX);
        if (i == 4) ++n;
        assert(manage(ctx, root, bad, n, &output) == 4);
    }
    assert(manage(ctx, root, bad, 45, &output) == 4);
    silent();

    unsigned char ensure[46] = {1, 7};
    field(ensure + 9, "a\0x", 3);
    assert(manage(ctx, a, ensure, sizeof ensure, &output) == 4);
    silent();
    ensure[19] = 'b';
    answer("\004", 1);
    assert(manage(ctx, empty, ensure, sizeof ensure, &output) == 4 && !output.len);
    request(frame, 99);
    unsigned char *tail = frame + 46;
    assert(!memcmp(frame, ensure, 46) && !get(tail) && get(tail + 8) == 3);
    assert(get(tail + 16) == 3 && !memcmp(tail + 24, "a\0b", 3));
    assert(get(tail + 27) == 1 && tail[35] == 'a' && !get(tail + 36) && !get(tail + 44) && !tail[52]);
    stage[0] = 5;
    answer("\000bad", 4);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 25);
    request(frame, 45);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 5);
}

static struct { unsigned row; enum { UNSENT, SENT, PARTIAL, ANSWERED, REFUSED } point; } loss;

static Word question(unsigned char *q, unsigned char op) {
    static const char place[] = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    Word n = 9;
    q[0] = op;
    if (op == 21) return 1 + field(q + 1, "x", 1);
    q[1] = 7;
    if (op == 3) return n + 9;
    n += field(q + n, "k", 1);
    if (op == 1) return ++n, n += field(q + n, "", 0) + 16, n + template(q + n, false);
    if (op == 2 || op == 6) {
        memcpy(q + n, place, 41);
        n += 57;
        return op == 2 ? n : n + field(q + n, "", 0);
    }
    if (op != 7 && op != 8) return n;
    if (op == 8) n += field(q + n, "", 0) + field(q + n + 8, "k", 1);
    n += field(q + n, place, 41) + 1 + (op == 7);
    return n + field(q + n, "0123456789abcdef", 16);
}

static Word success(unsigned char *a, unsigned char op) {
    Word n = 1;
    if (op == 3) return n + 8;
    if (op == 5) return n += field(a + n, "0123456789abcdef0123456789abcdef", 32), n + 16;
    if (op == 7) return n + 101;
    if (op == 8) return ++n, n += field(a + n, "p", 1), n + 8 + 101;
    if (op == 15) return n += field(a + n, "p", 1), n + 8 + template(a + n + 8, false);
    return n;
}

static uint8_t lost(Word ctx, Word cfg, Word out) {
    (void)out;
    unsigned char ask[128] = {0}, body[128] = {0}, response[128], frame[160], op = losses[loss.row].op;
    Bytes output = {response, 0, sizeof response};
    Word n = question(ask, op), replied = success(body, op), size = 9;
    Places *root = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    if (loss.point == UNSENT) assert(!shutdown(channel[1], SHUT_RDWR));
    if (loss.point == PARTIAL) {
        assert(write(channel[1], &size, 8) == 8);
        assert(write(channel[1], "\0\0\0", 3) == 3);
    }
    if (loss.point == SENT || loss.point == PARTIAL) assert(!shutdown(channel[1], SHUT_WR));
    if (loss.point == ANSWERED) answer(body, replied);
    if (loss.point == REFUSED) answer("\004", 1);
    Word tag = manage(ctx, root, ask, n, &output);
    Word want = loss.point == UNSENT ? 5 : loss.point == ANSWERED ? 0 : loss.point == REFUSED ? 4 : losses[loss.row].lost;
    if (tag != want) {
        fprintf(stderr, "operation %u, point %u: %lu, not %lu\n", op, loss.point, (unsigned long)tag, (unsigned long)want);
        abort();
    }
    assert(output.len == (loss.point == ANSWERED ? replied - 1 : 0));
    if (loss.point != UNSENT) {
        request(frame, op == 21 ? n : n + 25);
        assert(!memcmp(frame, ask, n));
    }
    if (loss.point < ANSWERED) assert(manage(ctx, root, ask, n, &output) == 5);
    assert(recv(channel[1], frame, 1, MSG_DONTWAIT) <= 0);
    return 0;
}

// A reply ends in its template. A malformed one breaks the link.
static struct { unsigned char op, some, damage; } reply;

static uint8_t replies(Word ctx, Word cfg, Word out) {
    (void)out;
    unsigned char ask[20] = {reply.op, 7}, body[256] = {0}, response[256], frame[64];
    Bytes output = {response, 0, sizeof response};
    Word n = 1, sent = reply.op == 3 ? 18 : 20, last;
    if (reply.op == 15) {
        field(ask + 9, "a\0b", 3);
        n += field(body + n, "place", 5);
        word(body + n, 9);
        n += 8;
        last = n;
        n += template(body + n, reply.some);
    } else {
        word(body + n, 2);
        n += 8;
        for (int row = 0; row < 2; ++row) {
            n += field(body + n, "a\0b", 3);
            n += field(body + n, "place", 5);
            n += field(body + n, "", 0);
            last = n;
            n += template(body + n, row ? reply.some : !reply.some);
        }
    }
    switch (reply.damage) {
    case 1: n = last; break;
    case 2: body[last] = 2; break;
    case 3: ++n; break;
    case 4: --n; break;
    case 5: word(body + last + 1, 31); --n; break;
    case 6: word(body + last + 1, UINT64_MAX); break;
    }
    Places *root = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    answer(body, n);
    Word tag = manage(ctx, root, ask, sent, &output);
    request(frame, sent + 25);
    if (reply.damage) assert(tag == 5 && !output.len && manage(ctx, root, ask, sent, &output) == 5);
    else assert(!tag && output.len == n - 1 && !memcmp(response, body + 1, n - 1));
    return 0;
}

static uint8_t largest(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(generation(ctx, hirsel_core_entry_grant(cfg, 17, 0)) == UINT64_MAX);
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
    assert(root && root->param == 0 && root->provider == (Word)channel[0] && root->operations == 16383);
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
    assert(within(ctx, root, "z", 1)->operations == 16383 && a->operations == 16383);

    Places *reader = restricted(ctx, a, 2);
    assert(reader->operations == 2 && reader->strongest == a && !restricted(ctx, reader, 16381)->operations);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, 16384, 1, 7).error == 1);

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
    assert(!full.status && full.error == 2 && full.value == 41 && full.written == 32);
    hirsel_core_limit_exit(ctx);
    assert(within(ctx, a, NULL, 0)->operations == 16383);
    generations(ctx, root, empty);
    management(ctx, root, a, empty);
    return 0;
}

int main(void) {
    Word params[] = {17, 0, 17, 1};
    Word input[40] = {[0]=65536, [5]=1 << 17, [7]=(Word)params, [8]=2};
    assert(!unsetenv("HIRSEL_PLACES"));
    assert(hirsel_core_os_run(input, 0, exercise) == 103 && !runs);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    char fd[48];
    snprintf(fd, sizeof fd, "%d:7", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    assert(fcntl(channel[0], F_GETFD) == -1 && errno == EBADF);
    assert(read(channel[1], fd, 1) == 0);
    assert(!close(channel[1]));
    // A parameter marked retired refuses the run.
    for (unsigned i = 0; i <= 5 * (sizeof losses / sizeof *losses); ++i) {
        bool retired = i == 5 * (sizeof losses / sizeof *losses);
        params[1] = (Word)retired << 63;
        input[8] = 1;
        loss.row = retired ? 0 : i / 5;
        loss.point = i % 5;
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
        snprintf(fd, sizeof fd, "%d:7", channel[0]);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(hirsel_core_os_run(input, 0, lost) == (retired ? 103 : 0));
        assert(!close(channel[1]));
    }
    params[1] = 0;
    for (unsigned i = 0; i < 28; ++i) {
        reply.op = i & 1 ? 15 : 3;
        reply.some = i >> 1 & 1;
        reply.damage = i >> 2;
        if (!reply.some && reply.damage > 4) continue;
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
        snprintf(fd, sizeof fd, "%d:7", channel[0]);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(!hirsel_core_os_run(input, 0, replies));
        assert(!close(channel[1]));
    }
    // The largest generation is accepted. Anything malformed takes the descriptor and refuses.
    static const struct { const char *suffix; Entry entry; int status; } slots[] = {
        {"", unbound, 0}, {":18446744073709551615", largest, 0}, {":18446744073709551616", largest, 103},
        {":", largest, 103}, {":0", largest, 103}, {":7x", largest, 103}, {":-7", largest, 103}, {"7:7", largest, 103}
    };
    params[1] = 0;
    for (unsigned i = 0; i < sizeof slots / sizeof *slots; ++i) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
        snprintf(fd, sizeof fd, "%d%s", channel[0], slots[i].suffix);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(hirsel_core_os_run(input, 0, slots[i].entry) == slots[i].status && !getenv("HIRSEL_PLACES"));
        if (slots[i].suffix[0] != '7') assert(read(channel[1], fd, 1) == 0);
        else assert(!close(channel[0]));
        assert(!close(channel[1]));
    }
    puts("Places generations, prefixes, separate rights, provider retention, refusals and capacity passed");
}
