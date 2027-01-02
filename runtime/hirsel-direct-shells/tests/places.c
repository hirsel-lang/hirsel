#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stddef.h>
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
typedef struct { const void *data; Word len, cap; } Bytes;
// Inspect the private registry without adding a guest operation for tests.
typedef struct Places {
    Word next, family, lock, provider, param;
    struct Places *parent;
    Word operations, closed, length;
    struct Places *strongest;
    Word generation, keyed;
    unsigned char prefix[];
} Places;
typedef struct PlaceRef {
    Word next, family, lock, provider, slot;
    struct PlaceRef *parent;
    Word rights, closed, credits, inflight, expiry;
    unsigned char binding[65], exported, promoting;
    Word claim_len, lease;
    unsigned char claim[];
} PlaceRef;
typedef struct ManagePlan {
    uint8_t admitted, lost_tag, has_trailer, pad0;
    uint32_t pad1;
    uint64_t trailer_len;
} ManagePlan;
_Static_assert(sizeof(PlaceRef) == 176, "PlaceRef layout must be 176 bytes");
_Static_assert(offsetof(PlaceRef, slot) == 32, "PlaceRef.slot offset");
_Static_assert(offsetof(PlaceRef, parent) == 40, "PlaceRef.parent offset");
_Static_assert(offsetof(PlaceRef, rights) == 48, "PlaceRef.rights offset");
_Static_assert(offsetof(PlaceRef, closed) == 56, "PlaceRef.closed offset");
_Static_assert(offsetof(PlaceRef, credits) == 64, "PlaceRef.credits offset");
_Static_assert(offsetof(PlaceRef, inflight) == 72, "PlaceRef.inflight offset");
_Static_assert(offsetof(PlaceRef, expiry) == 80, "PlaceRef.expiry offset");
_Static_assert(offsetof(PlaceRef, binding) == 88, "PlaceRef.binding offset");
_Static_assert(offsetof(PlaceRef, claim_len) == 160, "PlaceRef.claim_len offset");
_Static_assert(offsetof(PlaceRef, lease) == 168, "PlaceRef.lease offset");
_Static_assert(sizeof(ManagePlan) == 16, "ManagePlan layout must be 16 bytes");
_Static_assert(offsetof(ManagePlan, admitted) == 0, "ManagePlan.admitted offset");
_Static_assert(offsetof(ManagePlan, lost_tag) == 1, "ManagePlan.lost_tag offset");
_Static_assert(offsetof(ManagePlan, has_trailer) == 2, "ManagePlan.has_trailer offset");
_Static_assert(offsetof(ManagePlan, trailer_len) == 8, "ManagePlan.trailer_len offset");
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_free(void *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern Outcome hirsel_core_places_call(Word, Word, const Bytes *, uint32_t, uint32_t, Bytes *, Word);
extern Word hirsel_core_place_request(Word, Word, Word, const void *, Word, void *);
extern bool hirsel_core_place_reply(Word, const void *, Word);

static int channel[2];
static unsigned runs;

extern Outcome hirsel_core_places_manage(Word, Word, const Bytes *, Bytes *, Word);
static void word(void *p, Word n) { memcpy(p, &n, 8); }
static Word get(const void *p) { Word n; memcpy(&n, p, 8); return n; }

// The number of the last management request read from this link.
static Word asked;

static void connected(void) {
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    asked = 0;
}

static void answer_to(Word id, const void *p, Word n) {
    unsigned char head[17] = {[8] = 130};
    word(head, 9 + n);
    word(head + 9, id);
    assert(write(channel[1], head, sizeof head) == sizeof head);
    assert(write(channel[1], p, n) == (ssize_t)n);
}

// Answers the next management request, before or after it is sent.
static void answer(const void *p, Word n) { answer_to(asked + 1, p, n); }

static void request(unsigned char *dst, Word n) {
    Word size;
    assert(recv(channel[1], &size, 8, MSG_WAITALL) == 8 && size == n);
    assert(recv(channel[1], dst, n, MSG_WAITALL) == (ssize_t)n);
}

static void managed(unsigned char *dst, Word n) {
    unsigned char head[17];
    assert(recv(channel[1], head, sizeof head, MSG_WAITALL) == sizeof head);
    assert(get(head) == 9 + n && head[8] == 27 && get(head + 9) == ++asked);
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
    managed(frame, 43);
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
    {16,24}, {17,24}, {18,24}, {19,24}, {20,24}, {21,24}, {26,24}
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
    managed(frame, 45);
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
    static const struct { int op; Word right; } rows[] = {{1,1},{1,1},{3,2},{15,2},{2,4},{5,8},{14,8},{6,16},{17,128}};
    for (unsigned i = 0; i < sizeof rows / sizeof *rows; ++i) {
        unsigned char req[160] = {rows[i].op, 7};
        Word n = 9;
        if (rows[i].op == 3) n += 9;
        else if (rows[i].op == 5 || rows[i].op == 14 || rows[i].op == 17) n += field(req + n, "x", 1);
        else {
            n += field(req + n, "a\0b", 3);
            if (rows[i].op == 1) n += field(req + n, "seed", 4);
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
        // Dropping operations leaves no key prefix for the launcher to refuse.
        managed(frame, n + 25);
        assert(!memcmp(frame, req, n) && !memcmp(frame + n, (char[25]){0}, 25));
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
    managed(frame, sizeof hosted);
    assert(!memcmp(frame, hosted, sizeof hosted));

    // Offsets are from the template: its flag, its length and its hash.
    unsigned char bad[88] = {1, 7};
    field(bad + 9, "a\0b", 3);
    for (unsigned i = 0; i < 5; ++i) {
        Word n = 44 + template(bad + 44, i != 4);
        if (i == 0) bad[44] = 2;
        if (i == 1) word(bad + 45, 31), --n;
        if (i == 2) word(bad + 45, 33), ++n;
        if (i == 3) word(bad + 45, UINT64_MAX);
        if (i == 4) ++n;
        assert(manage(ctx, root, bad, n, &output) == 4);
    }
    assert(manage(ctx, root, bad, 44, &output) == 4);
    silent();

    unsigned char ensure[45] = {1, 7};
    field(ensure + 9, "a\0x", 3);
    assert(manage(ctx, a, ensure, sizeof ensure, &output) == 4);
    silent();
    ensure[19] = 'b';
    answer("\004", 1);
    assert(manage(ctx, empty, ensure, sizeof ensure, &output) == 4 && !output.len);
    managed(frame, 98);
    unsigned char *tail = frame + 45;
    assert(!memcmp(frame, ensure, 45) && !get(tail) && get(tail + 8) == 3);
    assert(get(tail + 16) == 3 && !memcmp(tail + 24, "a\0b", 3));
    assert(get(tail + 27) == 1 && tail[35] == 'a' && !get(tail + 36) && !get(tail + 44) && !tail[52]);

    // A prefix reaches the launcher in either order with the dropped operations.
    unsigned char look[69] = {15, 7}, drop[77] = {2, 7};
    Word seen = 9 + field(look + 9, "a\0b", 3), gone = 9 + field(drop + 9, "a\0b", 3);
    memcpy(look + seen, place, 41), memcpy(drop + gone, place, 41);
    seen += 41, gone += 41 + 16;
    Places *orders[] = {restricted(ctx, a, 2), within(ctx, restricted(ctx, root, 2), "a\0b", 3)};
    for (unsigned i = 0; i < 2; ++i) {
        assert(manage(ctx, orders[i], drop, gone, &output) == 4);
        look[17] = 'z';
        assert(manage(ctx, orders[i], look, seen, &output) == 4);
        look[17] = 'a';
        silent();
        answer("\004", 1);
        assert(manage(ctx, orders[i], look, seen, &output) == 4);
        managed(frame, seen + 36);
        assert(!memcmp(frame, look, seen) && !get(frame + seen) && get(frame + seen + 8) == 1);
        assert(get(frame + seen + 16) == 3 && !memcmp(frame + seen + 24, "a\0b", 3));
    }
    stage[0] = 5;
    answer("\000bad", 4);
    assert(manage(ctx, root, stage, sizeof stage, &output) == 25);
    managed(frame, 45);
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
    if (op == 1) return n += field(q + n, "", 0) + 16, n + template(q + n, false);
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

static Word pending(Word ctx) {
    Outcome r = hirsel_core_host_io(ctx, 231, 0, 0, 3, 0);
    assert(!r.status && !r.error);
    return r.value;
}

static uint8_t publish(Word ctx, Word *result, Word *input) {
    unsigned char ask[128] = {0}, response[128];
    Bytes request = {ask, question(ask, 5), 0}, output = {response, 0, sizeof response};
    Outcome r = hirsel_core_places_manage(ctx, *input, &request, &output, 0);
    assert(!r.error);
    *result = r.value;
    return r.status;
}

static Spawn publishing(Word ctx, Word *root) {
    Value w = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, root, publish, (Layout){w, w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    return s;
}

static Word published(Word ctx, Spawn s) {
    Word value = 0;
    Join done = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!done.status && !done.kind);
    return value;
}

static void sent(Word ctx, unsigned char *frame) {
    char byte;
    for (int i = 0; i < 1000 && recv(channel[1], &byte, 1, MSG_DONTWAIT | MSG_PEEK) < 0; ++i)
        assert(hirsel_core_direct_yield(ctx));
    managed(frame, 43);
    assert(frame[0] == 5);
}

// Eight requests wait for their answers side by side, and the answers come in any order. The
// next request waits 10 seconds for a free place and is then refused unsent. A cancelled
// request keeps its place until its answer arrives.
static uint8_t waiting_publications(Word ctx, Word cfg, Word out) {
    (void)out;
    Word root = hirsel_core_entry_grant(cfg, 17, 0), value = 0;
    unsigned char frame[128], reply[128] = {0};
    Word replied = success(reply, 5);
    Spawn tasks[11];
    assert(!pending(ctx));
    for (Word i = 0; i < 8; ++i) {
        tasks[i] = publishing(ctx, &root);
        sent(ctx, frame);
        assert(pending(ctx) == i + 1);
    }
    tasks[8] = publishing(ctx, &root);
    hirsel_core_cancel(ctx, tasks[0].task);
    Join cancelled = hirsel_core_join(ctx, tasks[0].task, &value, 0);
    assert(!cancelled.status && cancelled.kind == 2 && cancelled.causes);
    hirsel_core_causes_drop(cancelled.causes);
    assert(hirsel_core_direct_yield(ctx));
    silent();
    assert(pending(ctx) == 8);
    answer_to(1, reply, replied);
    sent(ctx, frame);
    answer_to(9, reply, replied);
    assert(!published(ctx, tasks[8]));
    tasks[9] = publishing(ctx, &root);
    sent(ctx, frame);
    tasks[10] = publishing(ctx, &root);
    assert(published(ctx, tasks[10]) == 27);
    silent();
    assert(pending(ctx) == 8);
    assert(!shutdown(channel[1], SHUT_WR));
    for (Word i = 1; i < 10; ++i)
        if (i != 8) assert(published(ctx, tasks[i]) == 25);
    assert(!pending(ctx));
    return 0;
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
    assert(!pending(ctx));
    assert(output.len == (loss.point == ANSWERED ? replied - 1 : 0));
    if (loss.point != UNSENT) {
        managed(frame, op == 21 ? n : n + 25);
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
    managed(frame, sent + 25);
    if (reply.damage) assert(tag == 5 && !output.len && manage(ctx, root, ask, sent, &output) == 5);
    else assert(!tag && output.len == n - 1 && !memcmp(response, body + 1, n - 1));
    return 0;
}

static uint8_t largest(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(generation(ctx, hirsel_core_entry_grant(cfg, 17, 0)) == UINT64_MAX);
    return 0;
}

static void put32(void *p, uint32_t n) { memcpy(p, &n, 4); }
static uint32_t get32(const void *p) { uint32_t n; memcpy(&n, p, 4); return n; }

static void call_reply(Word id, uint8_t status, const void *body, Word n) {
    unsigned char frame[128] = {[8] = 128};
    assert(n + 10 <= sizeof frame - 8);
    word(frame, 10 + n);
    word(frame + 9, id);
    frame[17] = status;
    if (n) memcpy(frame + 18, body, n);
    assert(write(channel[1], frame, 18 + n) == (ssize_t)(18 + n));
}

static void confirm_reply(Word id, Word gen, const char *birth, Word grant, Word fence,
                          uint32_t rights, uint32_t ms, uint32_t credits) {
    unsigned char body[77] = {0};
    word(body, gen);
    memcpy(body + 8, birth, 41);
    word(body + 49, grant);
    word(body + 57, fence);
    put32(body + 65, rights);
    put32(body + 69, ms);
    put32(body + 73, credits);
    call_reply(id, 0, body, sizeof body);
}

static uint8_t held_call(Word ctx, Word *result, Word *input) {
    Bytes arg = {"hi", 2, 2}, out = {0};
    Outcome r = hirsel_core_places_call(ctx, *input, &arg, 0, 10000, &out, 0);
    assert(!r.status && !r.error && !r.value && out.len == 2 && !memcmp(out.data, "ok", 2));
    hirsel_core_free((void *)out.data, (out.cap + 7) & ~(Word)7);
    *result = 42;
    return 0;
}

// Regression test for C19-F2:
// 1. PlaceRef 176B layout and HIRSEL_PLACES wire-frame compatibility.
// 2. Busy(10) and Denied(4) precedence over expired root NeedsConfirm (no spurious op 22).
static uint8_t busy_vs_expired_root(Word ctx, Word cfg, Word out_unused) {
    (void)out_unused;
    static const char birth[] = "caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    Places *root_places = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    assert(root_places && generation(ctx, (Word)root_places) == 7);

    // Open a PlaceRef root and verify its complete 176B layout + trailing claim bytes.
    Outcome opened_ref = opened(ctx, root_places, 7);
    assert(!opened_ref.status && !opened_ref.error && opened_ref.value);
    PlaceRef *ref = (PlaceRef *)opened_ref.value;
    assert(ref->family == 0x706c6163657265ULL);
    assert(ref->provider == (Word)channel[0]);
    assert(ref->slot == 0 && ref->parent == NULL);
    assert(ref->rights == 7 && ref->closed == 0 && ref->inflight == 0 && ref->expiry == 0);
    assert(ref->claim_len == 57 + 4 + 25);
    assert(get(ref->claim) == 7 && !memcmp(ref->claim + 8, birth, 41));
    assert(get(ref->claim + 49) == 4 && !memcmp(ref->claim + 57, "edit", 4));

    // Attenuate child with rights=1 (call only, no start) and credits=1.
    Word att_args[] = {1, 0, 1};
    Outcome att = hirsel_core_host_io(ctx, 250, (Word)ref, (Word)att_args, 3, 0);
    assert(!att.status && !att.error && att.value);
    PlaceRef *child = (PlaceRef *)att.value;
    assert(child->parent == ref && child->rights == 1 && child->credits == 1 && child->inflight == 0);

    // Warm confirm with a short 8ms validity and verify exact confirm + call wire frames.
    Word id = 0;
    confirm_reply(++id, 7, birth, 55, 1, 7, 8, 4);
    call_reply(++id, 0, "ok", 2);
    Bytes arg = {"hi", 2, 2}, out = {0};
    Outcome first = hirsel_core_places_call(ctx, (Word)child, &arg, 0, 1000, &out, 0);
    assert(!first.status && !first.error && !first.value && out.len == 2 && !memcmp(out.data, "ok", 2));
    hirsel_core_free((void *)out.data, (out.cap + 7) & ~(Word)7);
    out = (Bytes){0};

    unsigned char frame[256];
    request(frame, 29 + ref->claim_len);
    assert(frame[0] == 22 && get(frame + 1) == 1 && get(frame + 9) == 0 && get32(frame + 17));
    assert(get(frame + 21) == ref->claim_len && !memcmp(frame + 29, ref->claim, ref->claim_len));
    request(frame, 95 + 2);
    assert(frame[0] == 23 && get(frame + 1) == 2 && get(frame + 9) == 0 && get32(frame + 17));
    assert(get(frame + 21) == 7 && !memcmp(frame + 29, birth, 41));
    assert(get(frame + 70) == 55 && get(frame + 78) == 1);
    assert(frame[86] == 0 && get(frame + 87) == 2 && !memcmp(frame + 95, "hi", 2));
    assert(ref->expiry != 0 && get(ref->binding) == 7 && !memcmp(ref->binding + 8, birth, 41));
    silent();

    // Hold child's only credit in-flight via a spawned task.
    Word child_word = (Word)child;
    Value w = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &child_word, held_call, (Layout){w, w}, 0);
    assert(s.task && !s.status && hirsel_core_direct_yield(ctx));
    Word held_id = ++id;
    request(frame, 95 + 2);
    assert(frame[0] == 23 && get(frame + 1) == held_id);
    assert(child->inflight == 1 && ref->inflight == 1);

    // Wait past the 8ms root validity so the root is expired while child is Busy.
    struct timespec pause = {0, 20000000L};
    assert(!nanosleep(&pause, NULL));

    // Busy(10) MUST NOT be overwritten by NeedsConfirm(255) and MUST NOT fire op 22!
    Outcome busy = hirsel_core_places_call(ctx, (Word)child, &arg, 0, 1000, &out, 0);
    assert(!busy.status && !busy.error && busy.value == 10 && !out.len);
    silent();

    // Denied(4) (requesting start=1 when child only has right 1) beats BOTH Busy(10) and NeedsConfirm!
    Outcome denied_r = hirsel_core_places_call(ctx, (Word)child, &arg, 1, 1000, &out, 0);
    assert(!denied_r.status && !denied_r.error && denied_r.value == 4 && !out.len);
    silent();

    // Complete the held call so child is no longer Busy while root is STILL expired.
    call_reply(held_id, 0, "ok", 2);
    Word val = 0;
    Join j = hirsel_core_join(ctx, s.task, &val, 0);
    assert(!j.status && !j.kind && val == 42);
    assert(child->inflight == 0 && ref->inflight == 0);

    // Now that child has credit again, the expired root legitimately triggers op 22 reconfirm.
    confirm_reply(++id, 7, birth, 55, 2, 7, 60000, 4);
    call_reply(++id, 0, "ok", 2);
    Outcome renewed = hirsel_core_places_call(ctx, (Word)child, &arg, 0, 1000, &out, 0);
    assert(!renewed.status && !renewed.error && !renewed.value && out.len == 2);
    hirsel_core_free((void *)out.data, (out.cap + 7) & ~(Word)7);
    request(frame, 29 + ref->claim_len);
    assert(frame[0] == 22 && get(frame + 1) == id - 1);
    request(frame, 95 + 2);
    assert(frame[0] == 23 && get(frame + 1) == id && get(frame + 78) == 2);
    silent();
    return 0;
}

// Regression test for C19-F2:
// Op 21 ManagePlan (no 25-byte phantom trailer) and strict reply tag allowlists
// (no permissive else { tag <= 12 } fallthrough).
static unsigned char bad_op21_tag;

static uint8_t op21_policy_check(Word ctx, Word cfg, Word out_unused) {
    (void)out_unused;
    Places *root = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    Places *only = restricted(ctx, root, 8192);
    unsigned char hosted[] = {21, 1, 0, 0, 0, 0, 0, 0, 0, 42};
    unsigned char stage[20] = {14, 7};
    field(stage + 9, "abc", 3);

    // Verify ManagePlan directly: op 21 plans trailer_len == 0, has_trailer == 0,
    // and validates with dst == NULL (zero phantom trailer allocation/write).
    ManagePlan plan = {0};
    assert(hirsel_core_place_request(ctx, (Word)only, (Word)channel[0], hosted,
                                     sizeof hosted | ((Word)1 << 63), &plan) == 1);
    assert(plan.admitted == 1 && plan.lost_tag == 24 && plan.has_trailer == 0 && plan.trailer_len == 0);
    assert(hirsel_core_place_request(ctx, (Word)only, (Word)channel[0], hosted,
                                     sizeof hosted, NULL) == 1);

    // Contrast with trailered op 14: trailer_len == 25, has_trailer == 1, dst == NULL refused.
    assert(hirsel_core_place_request(ctx, (Word)root, (Word)channel[0], stage,
                                     sizeof stage | ((Word)1 << 63), &plan) == 1);
    assert(plan.admitted == 1 && plan.lost_tag == 24 && plan.has_trailer == 1 && plan.trailer_len == 25);
    assert(hirsel_core_place_request(ctx, (Word)root, (Word)channel[0], stage,
                                     sizeof stage, NULL) == 0);

    // A declared exposure needs both Expose and Grant on the restricted handle.
    stage[0] = 26;
    Places *expose = restricted(ctx, root, 64);
    Places *give = restricted(ctx, root, 128);
    Places *both = restricted(ctx, root, 64 | 128);
    Word planned = sizeof stage | ((Word)1 << 63);
    assert(!hirsel_core_place_request(ctx, (Word)expose, (Word)channel[0], stage, planned, &plan));
    assert(!hirsel_core_place_request(ctx, (Word)give, (Word)channel[0], stage, planned, &plan));
    assert(hirsel_core_place_request(ctx, (Word)both, (Word)channel[0], stage, planned, &plan));
    stage[0] = 14;

    // Unknown opcode returns 0 with lost_tag == 0 in ManagePlan.
    unsigned char bogus[20] = {99, 7};
    assert(hirsel_core_place_request(ctx, (Word)root, (Word)channel[0], bogus,
                                     sizeof bogus | ((Word)1 << 63), &plan) == 0);
    assert(plan.admitted == 0 && plan.lost_tag == 0);

    // Verify unified reply validator rejects unknown ops and disallowed tags
    // (previously accepted by the permissive `else { tag <= 12 }` branch).
    static const unsigned char unknown_ops[] = {0, 9, 10, 11, 12, 13, 22, 27, 99, 255};
    for (unsigned i = 0; i < sizeof unknown_ops; ++i) {
        unsigned char ok_b[1] = {0}, err_b[1] = {4};
        assert(!hirsel_core_place_reply(unknown_ops[i], ok_b, 1));
        assert(!hirsel_core_place_reply(unknown_ops[i], err_b, 1));
    }
    // Op 21 accepts tag 0 (any payload) and 1-byte tags 2, 4, 5 only.
    assert(hirsel_core_place_reply(21, "\x00", 1));
    assert(hirsel_core_place_reply(21, "\x00ok", 3));
    assert(hirsel_core_place_reply(21, "\x02", 1));
    assert(hirsel_core_place_reply(21, "\x04", 1));
    assert(hirsel_core_place_reply(21, "\x05", 1));
    assert(!hirsel_core_place_reply(21, "\x02x", 2));
    assert(!hirsel_core_place_reply(21, "\x04x", 2));
    assert(!hirsel_core_place_reply(21, "\x05x", 2));
    unsigned char full_reply[10] = {1, 0};
    assert(!hirsel_core_place_reply(21, full_reply, sizeof full_reply));
    static const unsigned char rejected_21[] = {1, 3, 6, 7, 8, 9, 10, 11, 12, 13, 24, 25, 255};
    for (unsigned i = 0; i < sizeof rejected_21; ++i) {
        unsigned char b[1] = {rejected_21[i]};
        assert(!hirsel_core_place_reply(21, b, 1));
    }
    // Op 1 and 16..20 reject tags 7, 8, 9, 11, 12; op 6 accepts 11 (field), 12 (text), 25.
    assert(!hirsel_core_place_reply(1, "\x07", 1) && !hirsel_core_place_reply(1, "\x0c", 1));
    assert(!hirsel_core_place_reply(16, "\x07", 1) && !hirsel_core_place_reply(20, "\x0b", 1));
    assert(hirsel_core_place_reply(6, "\x00\x01", 2) && hirsel_core_place_reply(6, "\x19", 1));
    assert(!hirsel_core_place_reply(6, "\x07", 1) && !hirsel_core_place_reply(6, "\x08", 1));
    // A refusal with a text: 27 for any request of a handle, 28 only for an exposed birth.
    unsigned char why[12] = {27};
    field(why + 1, "why", 3);
    assert(hirsel_core_place_reply(1, why, sizeof why) && hirsel_core_place_reply(16, why, sizeof why));
    assert(!hirsel_core_place_reply(21, why, sizeof why) && !hirsel_core_place_reply(1, why, 11));
    // So are 30, for a protocol the birth does not serve, and 26, for a host with no room to publish.
    why[0] = 28;
    assert(hirsel_core_place_reply(16, why, sizeof why) && !hirsel_core_place_reply(1, why, sizeof why));
    why[0] = 30;
    assert(hirsel_core_place_reply(16, why, sizeof why) && !hirsel_core_place_reply(1, why, sizeof why));
    assert(hirsel_core_place_reply(16, "\x1a", 1) && !hirsel_core_place_reply(1, "\x1a", 1));
    // resolve_cut (op 7) takes every fork refusal: 13 to 26, but no tag above them.
    assert(hirsel_core_place_reply(7, "\x0d", 1) && hirsel_core_place_reply(7, "\x1a", 1));
    assert(!hirsel_core_place_reply(7, "\x1b", 1));
    unsigned char msg12[12] = {12};
    field(msg12 + 1, "bad", 3);
    assert(hirsel_core_place_reply(6, msg12, sizeof msg12));

    // Live socket test: op 21 receiving a disallowed tag breaks the link and returns 24.
    unsigned char bad[1] = {bad_op21_tag}, response[32] = {0}, frame[64] = {0};
    Bytes output = {response, 0, sizeof response};
    answer(bad, 1);
    assert(manage(ctx, only, hosted, sizeof hosted, &output) == 24 && !output.len);
    managed(frame, sizeof hosted);
    assert(!memcmp(frame, hosted, sizeof hosted));
    assert(manage(ctx, only, hosted, sizeof hosted, &output) == 5);
    return 0;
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
    // Regression law (P1-11): prefix lengths that wrap `bytes[Places] - 80 + n` or `data + n`
    // must be rejected before allocation/copy.
    Bytes wrap_bypass = {(const void *)(Word)0x10, UINT64_MAX - 0x10, 0};
    Bytes wrap_header = {(const void *)(Word)0x10, UINT64_MAX - 80 - (sizeof(Places) - 80) + 1, 0};
    Bytes wrap_ptr = {(const void *)(Word)(UINT64_MAX - 4), 8, 0};
    assert(hirsel_core_host_io(ctx, 231, (Word)a, (Word)&wrap_bypass, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, (Word)&wrap_header, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, (Word)&wrap_ptr, 0, 7).error == 1);
    assert(hirsel_core_limit_enter(ctx, 32).ptr);
    Outcome full = hirsel_core_host_io(ctx, 231, (Word)a, (Word)&b, 0, 7);
    assert(!full.status && full.error == 2 && full.value == 49 && full.written == 32);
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
    connected();
    char fd[48];
    snprintf(fd, sizeof fd, "%d:7", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    assert(fcntl(channel[0], F_GETFD) == -1 && errno == EBADF);
    assert(read(channel[1], fd, 1) == 0);
    assert(!close(channel[1]));
    input[8] = 1;
    for (unsigned i = 0; i < 5 * (sizeof losses / sizeof *losses); ++i) {
        loss.row = i / 5;
        loss.point = i % 5;
        connected();
        snprintf(fd, sizeof fd, "%d:7", channel[0]);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(!hirsel_core_os_run(input, 0, lost));
        assert(!close(channel[1]));
    }
    for (unsigned i = 0; i < 28; ++i) {
        reply.op = i & 1 ? 15 : 3;
        reply.some = i >> 1 & 1;
        reply.damage = i >> 2;
        if (!reply.some && reply.damage > 4) continue;
        connected();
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
    for (unsigned i = 0; i < sizeof slots / sizeof *slots; ++i) {
        connected();
        snprintf(fd, sizeof fd, "%d%s", channel[0], slots[i].suffix);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(hirsel_core_os_run(input, 0, slots[i].entry) == slots[i].status && !getenv("HIRSEL_PLACES"));
        if (slots[i].suffix[0] != '7') assert(read(channel[1], fd, 1) == 0);
        else assert(!close(channel[0]));
        assert(!close(channel[1]));
    }
    // Regression tests for C19-F2: Busy(10) vs expired root precedence,
    // PlaceRef 176B layout / wire bytes, and op 21 ManagePlan + strict reply tags.
    input[8] = 1;
    Word call_input[40] = {[0] = 1048576, [5] = 1 << 17, [7] = (Word)params, [8] = 1};
    connected();
    snprintf(fd, sizeof fd, "%d:7", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(call_input, 0, waiting_publications));
    assert(!close(channel[1]));
    connected();
    snprintf(fd, sizeof fd, "%d:7", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(call_input, 0, busy_vs_expired_root));
    assert(!close(channel[1]));

    static const unsigned char bad_tags[] = {3, 7, 12, 25};
    for (unsigned i = 0; i < sizeof bad_tags; ++i) {
        bad_op21_tag = bad_tags[i];
        connected();
        snprintf(fd, sizeof fd, "%d:7", channel[0]);
        assert(!setenv("HIRSEL_PLACES", fd, 1));
        assert(!hirsel_core_os_run(input, 0, op21_policy_check));
        assert(!close(channel[1]));
    }
    puts("Places generations, prefixes, separate rights, provider retention, refusals and capacity passed");
}
