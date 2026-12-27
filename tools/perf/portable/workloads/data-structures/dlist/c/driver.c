// Doubly linked list benchmark driver (C). This is a port of
// lang/cpp/driver.cpp, the canonical driver; it must produce identical
// "checksum" and "verify" values for a correct list. Keep it in step with
// that file case by case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"traverse","n":1000,"rep":0,"warmup":true,"ops":2000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the list
//   timed   (timed)    a tight loop of list operations; results are summed
//                      into "checksum" (wrapping u64 arithmetic). A few cases
//                      run it in several rounds and add the times up; the
//                      work between rounds is untimed
//   verify  (untimed)  walk the list; results are hashed into "verify"
//
// Handles are opaque to the driver: it stores them, passes them back, and
// compares them with each other and with 0. They never enter a checksum.

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "dlist.h"

#include <inttypes.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef uint64_t u64;
typedef int64_t i64;
typedef uint8_t u8;

#define I64_MIN INT64_MIN
#define I64_MAX INT64_MAX

// ---------------------------------------------------------------- helpers

// splitmix64 finalizer: a bijection on 64-bit integers.
static inline u64 mix64(u64 x) {
    x += 0x9E3779B97F4A7C15ULL;
    x = (x ^ (x >> 30)) * 0xBF58476D1CE4E5B9ULL;
    x = (x ^ (x >> 27)) * 0x94D049BB133111EBULL;
    return x ^ (x >> 31);
}

// The j-th pseudo-random number of stream `salt`.
static inline u64 rnd(u64 salt, u64 j) { return mix64(mix64(salt) + j); }

// Order-sensitive hash step (FNV-1a over 64-bit words).
static const u64 FOLD_INIT = 0xCBF29CE484222325ULL;
static inline void fold(u64 *h, u64 x) { *h = (*h ^ x) * 0x100000001B3ULL; }

static inline u64 min_u64(u64 a, u64 b) { return a < b ? a : b; }
static inline u64 max_u64(u64 a, u64 b) { return a > b ? a : b; }

static inline u64 now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (u64)ts.tv_sec * 1000000000ULL + (u64)ts.tv_nsec;
}

static _Noreturn void fail(const char *case_name, u64 n, const char *fmt, ...) {
    fprintf(stderr, "FAIL %s n=%llu: ", case_name, (unsigned long long)n);
    va_list ap;
    va_start(ap, fmt);
    vfprintf(stderr, fmt, ap);
    va_end(ap);
    fputc('\n', stderr);
    exit(1);
}

// malloc that aborts on failure; always allocates at least one element so
// that zero-length arrays are still valid pointers.
static void *xmalloc(size_t count, size_t size) {
    void *p = malloc((count ? count : 1) * size);
    if (!p) abort();
    return p;
}

// The value of the i-th element a case creates.
static inline i64 val_at(u64 i) { return (i64)mix64(i ^ 0x5A5A5A5A5A5A5A5AULL); }

// Hash the observable state of the list: its length, every value from front
// to back and from back to front, then the results of a few operations at
// both ends. Every link is checked against its neighbour's. The list is left
// as it was found.
//
// Where the C++ driver dereferences an optional it knows to be present, this
// port folds the output of the call, preset to 0.
static u64 verify_full(const char *case_name, u64 n, dlist *l) {
    u64 h = FOLD_INIT;
    u64 len = (u64)dlist_len(l);
    fold(&h, len);

    u64 count = 0, before = 0;
    for (u64 x = dlist_front(l); x != 0; x = dlist_next(l, x)) {
        if (count == len) fail(case_name, n, "walking next() from front() visits more than len() nodes");
        if (dlist_prev(l, x) != before) {
            fail(case_name, n, "prev() of the node at position %llu is not the node before it",
                 (unsigned long long)count);
        }
        fold(&h, (u64)dlist_get(l, x));
        before = x;
        count++;
    }
    if (count != len) {
        fail(case_name, n, "walking next() from front() visits %llu nodes, but len() = %llu",
             (unsigned long long)count, (unsigned long long)len);
    }
    if (dlist_back(l) != before) fail(case_name, n, "back() is not the last node reached by next()");

    u64 after = 0;
    count = 0;
    for (u64 x = dlist_back(l); x != 0; x = dlist_prev(l, x)) {
        if (count == len) fail(case_name, n, "walking prev() from back() visits more than len() nodes");
        if (dlist_next(l, x) != after) {
            fail(case_name, n, "next() of the node %llu places from the back is not the node after it",
                 (unsigned long long)count);
        }
        fold(&h, (u64)dlist_get(l, x));
        after = x;
        count++;
    }
    if (count != len) {
        fail(case_name, n, "walking prev() from back() visits %llu nodes, but len() = %llu",
             (unsigned long long)count, (unsigned long long)len);
    }
    if (dlist_front(l) != after) fail(case_name, n, "front() is not the last node reached by prev()");

    // Operations at both ends, undone again.
    u64 a = dlist_push_front(l, I64_MIN);
    u64 b = dlist_push_back(l, I64_MAX);
    fold(&h, (u64)dlist_get(l, dlist_front(l)));
    fold(&h, (u64)dlist_get(l, dlist_back(l)));
    u64 c = dlist_insert_after(l, a, 7);
    u64 d = dlist_insert_before(l, b, -7);
    fold(&h, (u64)dlist_len(l));
    fold(&h, (u64)dlist_get(l, dlist_next(l, a)));
    fold(&h, (u64)dlist_get(l, dlist_prev(l, b)));
    fold(&h, dlist_next(l, a) == c ? 1 : 0);
    fold(&h, dlist_prev(l, b) == d ? 1 : 0);
    dlist_move_to_front(l, d);
    fold(&h, dlist_front(l) == d ? 1 : 0);
    fold(&h, dlist_next(l, d) == a ? 1 : 0);
    fold(&h, dlist_prev(l, a) == d ? 1 : 0);
    dlist_move_to_front(l, d);  // already the first: nothing changes
    fold(&h, (u64)dlist_get(l, dlist_front(l)));
    fold(&h, dlist_prev(l, dlist_front(l)) == 0 ? 1 : 0);
    fold(&h, dlist_next(l, dlist_back(l)) == 0 ? 1 : 0);
    fold(&h, (u64)dlist_len(l));
    fold(&h, (u64)dlist_remove(l, c));
    fold(&h, (u64)dlist_remove(l, a));
    i64 v = 0;
    bool got = dlist_pop_front(l, &v);  // d
    fold(&h, got ? 1 : 0);
    fold(&h, (u64)v);
    v = 0;
    got = dlist_pop_back(l, &v);  // b
    fold(&h, got ? 1 : 0);
    fold(&h, (u64)v);
    fold(&h, (u64)dlist_len(l));
    if (len == 0) {
        got = dlist_pop_front(l, &v);
        fold(&h, got ? 1 : 0);
        got = dlist_pop_back(l, &v);
        fold(&h, got ? 1 : 0);
        fold(&h, dlist_front(l) == 0 ? 1 : 0);
        fold(&h, dlist_back(l) == 0 ? 1 : 0);
    }
    return h;
}

// Append val_at(0..n) in order, keeping the handles (untimed setup). With a
// pool or a bump allocator the nodes end up in memory in list order.
static void build_sequential(dlist *l, u64 *hs, u64 n) {
    for (u64 i = 0; i < n; i++) hs[i] = dlist_push_back(l, val_at(i));
}

// Where the j-th element of a scattered list goes: next to a random earlier
// element (`at` is that element's number, `side` says before or after).
static void scatter_plan(u64 *at, u8 *side, u64 n) {
    at[0] = 0;
    side[0] = 0;
    for (u64 j = 1; j < n; j++) {
        u64 r = rnd(1, j);
        at[j] = (r >> 1) % j;
        side[j] = (u8)(r & 1);
    }
}

// Build a list of n elements in which every element is inserted next to a
// random earlier one (untimed setup). The order of the list is then
// unrelated to the order in which the nodes were created.
static void build_scattered(dlist *l, u64 *hs, u64 n) {
    u64 *at = xmalloc(n, sizeof *at);
    u8 *side = xmalloc(n, sizeof *side);
    scatter_plan(at, side, n);
    hs[0] = dlist_push_back(l, val_at(0));
    for (u64 j = 1; j < n; j++) {
        hs[j] = side[j] ? dlist_insert_after(l, hs[at[j]], val_at(j))
                        : dlist_insert_before(l, hs[at[j]], val_at(j));
    }
    free(at);
    free(side);
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// push_back: 20 rounds of n appends to an empty list. Each round builds
// a new list; the previous one is destroyed outside the timed region.
static Result case_push_back(const char *name, u64 n) {
    const u64 rounds = 20;
    i64 *vs = xmalloc(n, sizeof *vs);
    u64 *hs = xmalloc(n, sizeof *hs);
    for (u64 i = 0; i < n; i++) vs[i] = val_at(i);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        dlist *l = dlist_new();
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            hs[i] = dlist_push_back(l, vs[i]);
        }
        ns += now_ns() - t0;
        acc += (u64)dlist_len(l);
        fold(&h, (u64)dlist_get(l, hs[n / 2]));
        if (round + 1 == rounds) fold(&h, verify_full(name, n, l));
        dlist_free(l);
    }
    free(vs);
    free(hs);
    return (Result){rounds * n, ns, acc, h};
}

// insert_random: 4 rounds that each build a list of n elements by inserting
// every element immediately before or after a random element that is
// already in the list. Each round builds a new list.
static Result case_insert_random(const char *name, u64 n) {
    const u64 rounds = 4;
    u64 *at = xmalloc(n, sizeof *at);
    u64 *hs = xmalloc(n, sizeof *hs);
    u8 *side = xmalloc(n, sizeof *side);
    i64 *vs = xmalloc(n, sizeof *vs);
    scatter_plan(at, side, n);
    for (u64 i = 0; i < n; i++) vs[i] = val_at(i);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        dlist *l = dlist_new();
        hs[0] = dlist_push_back(l, vs[0]);
        u64 t0 = now_ns();
        for (u64 j = 1; j < n; j++) {
            hs[j] = side[j] ? dlist_insert_after(l, hs[at[j]], vs[j])
                            : dlist_insert_before(l, hs[at[j]], vs[j]);
        }
        ns += now_ns() - t0;
        acc += (u64)dlist_len(l);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, l));
        dlist_free(l);
    }
    free(at);
    free(hs);
    free(side);
    free(vs);
    return (Result){rounds * n, ns, acc, h};
}

// traverse:            walk a scattered list front to back and back to
//                      front, reading every value.
// traverse_sequential: the same on a list built by appending, 24 times over.
static Result case_traverse(const char *name, u64 n, bool scattered) {
    const u64 passes = scattered ? 1 : 24;
    dlist *l = dlist_new();
    u64 *hs = xmalloc(n, sizeof *hs);
    if (scattered) {
        build_scattered(l, hs, n);
    } else {
        build_sequential(l, hs, n);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 x = dlist_front(l); x != 0; x = dlist_next(l, x)) {
            acc += (u64)dlist_get(l, x);
        }
        for (u64 x = dlist_back(l); x != 0; x = dlist_prev(l, x)) {
            acc += (u64)dlist_get(l, x) ^ 1;
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * 2 * n, ns, acc, verify_full(name, n, l)};
    dlist_free(l);
    free(hs);
    return r;
}

// remove_random: 6 rounds that each remove all n elements of a list in
// random order, leaving an empty list that must still be usable. Each round
// starts from a newly built list (untimed).
static Result case_remove_random(const char *name, u64 n) {
    const u64 rounds = 6;
    u64 *hs = xmalloc(n, sizeof *hs);
    u64 *d = xmalloc(n, sizeof *d);
    u64 *order = xmalloc(n, sizeof *order);
    for (u64 j = 0; j < n; j++) order[j] = j;
    for (u64 j = n - 1; j > 0; j--) {  // a random permutation (Fisher-Yates)
        u64 o = rnd(2, j) % (j + 1);
        u64 tmp = order[j];
        order[j] = order[o];
        order[o] = tmp;
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        dlist *l = dlist_new();
        build_sequential(l, hs, n);
        for (u64 j = 0; j < n; j++) d[j] = hs[order[j]];
        u64 t0 = now_ns();
        for (u64 j = 0; j < n; j++) {
            acc += (u64)dlist_remove(l, d[j]) ^ j;
        }
        ns += now_ns() - t0;
        if (round + 1 == rounds) {
            fold(&h, verify_full(name, n, l));
            u64 again = min_u64(n, 100);  // an emptied list must be usable again
            for (u64 i = 0; i < again; i++) {
                if (i & 1) dlist_push_front(l, val_at(i)); else dlist_push_back(l, val_at(i));
            }
            fold(&h, verify_full(name, n, l));
        }
        dlist_free(l);
    }
    free(hs);
    free(d);
    free(order);
    return (Result){rounds * n, ns, acc, h};
}

// move_to_front: 6n times (6 passes over n random picks), move a random
// element to the front of a scattered list of n elements. This is what a
// least-recently-used cache does on every access.
static Result case_move_to_front(const char *name, u64 n) {
    const u64 passes = 6;
    dlist *l = dlist_new();
    u64 *hs = xmalloc(n, sizeof *hs);
    u64 *q = xmalloc(n, sizeof *q);
    build_scattered(l, hs, n);
    for (u64 j = 0; j < n; j++) q[j] = hs[rnd(3, j) % n];
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            dlist_move_to_front(l, q[j]);
        }
    }
    u64 ns = now_ns() - t0;
    u64 acc = 0, i = 0;  // the checksum looks at the first elements afterwards
    for (u64 x = dlist_front(l); x != 0 && i < 1000; x = dlist_next(l, x), i++) {
        acc += (u64)dlist_get(l, x) ^ i;
    }
    Result r = {passes * n, ns, acc, verify_full(name, n, l)};
    dlist_free(l);
    free(hs);
    free(q);
    return r;
}

// queue: a first-in, first-out queue holding n / 8 elements: 16n times,
// append one element and remove the first.
static Result case_queue(const char *name, u64 n) {
    const u64 passes = 16;
    u64 held = max_u64(1, n / 8);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) vs[i] = val_at(n + i);
    dlist *l = dlist_new();
    for (u64 i = 0; i < held; i++) dlist_push_back(l, val_at(i));
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 i = 0; i < n; i++) {
            dlist_push_back(l, vs[i]);
            i64 v;
            dlist_pop_front(l, &v);
            acc += (u64)v ^ i;
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * 2 * n, ns, acc, verify_full(name, n, l)};
    dlist_free(l);
    free(vs);
    return r;
}

// josephus: 6 rounds of the Josephus problem: walk round and round a
// list of n elements, removing every third one, until none is left. Each
// round starts from a newly built list (untimed).
static Result case_josephus(const char *name, u64 n) {
    const u64 rounds = 6;
    u64 *hs = xmalloc(n, sizeof *hs);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        dlist *l = dlist_new();
        build_sequential(l, hs, n);
        u64 t0 = now_ns();
        u64 x = dlist_front(l);
        for (u64 i = 0; i < n; i++) {
            for (u64 s = 0; s < 2; s++) {  // skip two, wrapping around
                x = dlist_next(l, x);
                if (x == 0) x = dlist_front(l);
            }
            u64 nx = dlist_next(l, x);
            acc += (u64)dlist_remove(l, x) ^ i;
            x = nx != 0 ? nx : dlist_front(l);
        }
        ns += now_ns() - t0;
        if (round + 1 == rounds) fold(&h, verify_full(name, n, l));
        dlist_free(l);
    }
    free(hs);
    return (Result){rounds * n, ns, acc, h};
}

// deque: 8 rounds that each add n elements, alternately at the back
// and at the front of an empty list, then remove them all, alternately from
// the front and from the back.
static Result case_deque(const char *name, u64 n) {
    const u64 rounds = 8;
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) vs[i] = val_at(i);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        dlist *l = dlist_new();
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            if (i & 1) dlist_push_front(l, vs[i]); else dlist_push_back(l, vs[i]);
        }
        for (u64 i = 0; i < n; i++) {
            i64 v;
            if (i & 1) dlist_pop_back(l, &v); else dlist_pop_front(l, &v);
            acc += (u64)v ^ i;
        }
        ns += now_ns() - t0;
        if (round + 1 == rounds) fold(&h, verify_full(name, n, l));
        dlist_free(l);
    }
    free(vs);
    return (Result){rounds * 2 * n, ns, acc, h};
}

enum { OP_AFTER = 0, OP_BEFORE = 1, OP_REMOVE = 2, OP_GET = 3, OP_MOVE = 4 };

// mixed: a stream of 3n operations on random elements of a list of n
// elements: 30% insert_after, 10% insert_before, 30% remove, 20% get, 10%
// move_to_front. The driver keeps the handles of all live elements in an
// array; `at` says which of them an operation works on.
static Result case_mixed(const char *name, u64 n) {
    u64 count = 3 * n;
    u64 *hs = xmalloc(n + count, sizeof *hs);
    u8 *op = xmalloc(count, sizeof *op);
    u64 *at = xmalloc(count, sizeof *at);
    i64 *vs = xmalloc(count, sizeof *vs);
    u64 live = n;
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(9, j);
        u64 p = r % 100;
        at[j] = (r >> 8) % live;
        vs[j] = (i64)mix64(r);
        if (p < 30) {
            op[j] = OP_AFTER;
            live++;
        } else if (p < 40) {
            op[j] = OP_BEFORE;
            live++;
        } else if (p < 70 && live > 1) {
            op[j] = OP_REMOVE;
            live--;
        } else if (p < 90) {
            op[j] = OP_GET;
        } else {
            op[j] = OP_MOVE;
        }
    }
    dlist *l = dlist_new();
    build_sequential(l, hs, n);
    live = n;
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        u64 x = hs[at[j]];
        switch (op[j]) {
            case OP_AFTER:
                hs[live++] = dlist_insert_after(l, x, vs[j]);
                break;
            case OP_BEFORE:
                hs[live++] = dlist_insert_before(l, x, vs[j]);
                break;
            case OP_REMOVE:
                acc += (u64)dlist_remove(l, x) ^ j;
                hs[at[j]] = hs[--live];
                break;
            case OP_GET:
                acc += (u64)dlist_get(l, x) ^ j;
                break;
            default:
                dlist_move_to_front(l, x);
        }
    }
    u64 ns = now_ns() - t0;
    acc += (u64)dlist_len(l);
    Result r = {count, ns, acc, verify_full(name, n, l)};
    dlist_free(l);
    free(hs);
    free(op);
    free(at);
    free(vs);
    return r;
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "push_back",     "insert_random", "traverse", "traverse_sequential", "remove_random",
    "move_to_front", "queue",         "josephus", "deque",               "mixed",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "push_back")) return case_push_back(name, n);
    if (!strcmp(name, "insert_random")) return case_insert_random(name, n);
    if (!strcmp(name, "traverse")) return case_traverse(name, n, true);
    if (!strcmp(name, "traverse_sequential")) return case_traverse(name, n, false);
    if (!strcmp(name, "remove_random")) return case_remove_random(name, n);
    if (!strcmp(name, "move_to_front")) return case_move_to_front(name, n);
    if (!strcmp(name, "queue")) return case_queue(name, n);
    if (!strcmp(name, "josephus")) return case_josephus(name, n);
    if (!strcmp(name, "deque")) return case_deque(name, n);
    if (!strcmp(name, "mixed")) return case_mixed(name, n);
    fprintf(stderr, "unknown case: %s\n", name);
    exit(2);
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: %s <case|all> <n> <reps> <warmup>\n", argv[0]);
        return 2;
    }
    const char *which = argv[1];
    u64 n = strtoull(argv[2], NULL, 10);
    u64 reps = strtoull(argv[3], NULL, 10);
    u64 warmup = strtoull(argv[4], NULL, 10);
    if (n < 1) {
        fprintf(stderr, "n must be at least 1\n");
        return 2;
    }
    for (size_t ci = 0; ci < sizeof CASES / sizeof CASES[0]; ci++) {
        const char *name = CASES[ci];
        if (strcmp(which, "all") != 0 && strcmp(which, name) != 0) continue;
        for (u64 rep = 0; rep < warmup + reps; rep++) {
            Result r = run_case(name, n);
            printf("{\"case\":\"%s\",\"n\":%llu,\"rep\":%llu,\"warmup\":%s,\"ops\":%llu,"
                   "\"ns\":%llu,\"checksum\":\"%llu\",\"verify\":\"%llu\"}\n",
                   name, (unsigned long long)n, (unsigned long long)rep,
                   rep < warmup ? "true" : "false", (unsigned long long)r.ops,
                   (unsigned long long)r.ns, (unsigned long long)r.checksum,
                   (unsigned long long)r.verify);
            fflush(stdout);
        }
    }
    return 0;
}
