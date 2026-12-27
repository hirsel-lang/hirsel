// Binary heap benchmark driver (C). This is a port of lang/cpp/driver.cpp,
// the canonical driver; it must produce identical "checksum" and "verify"
// values for a correct heap. Keep it in step with that file case by case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"pop_all","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the heap
//   timed   (timed)    a tight loop of heap operations; results are combined
//                      into "checksum" (wrapping u64 arithmetic). A few cases
//                      run it in several rounds and add the times up; the
//                      work between rounds is untimed
//   verify  (untimed)  inspect the heap; results are hashed into "verify"
//
// The timed loops only read precomputed arrays and combine what the heap
// returns; they never compute a workload value from a returned entry.

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "heap.h"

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

// The i-th workload key. Distinct i give distinct keys.
static inline i64 key_at(u64 i) { return (i64)mix64(i); }

// The value that goes with a key.
static inline i64 val_of(i64 k) {
    return (i64)(mix64((u64)k ^ 0xA5A5A5A5A5A5A5A5ULL) | 1);
}

// The j-th pseudo-random number of stream `salt`.
static inline u64 rnd(u64 salt, u64 j) { return mix64(mix64(salt) + j); }

// Order-sensitive hash step (FNV-1a over 64-bit words).
static const u64 FOLD_INIT = 0xCBF29CE484222325ULL;
static inline void fold(u64 *h, u64 x) { *h = (*h ^ x) * 0x100000001B3ULL; }

// Combine the j-th entry a timed loop received into its checksum. The sum
// depends on which entry arrived at which step, and has no dependency chain.
static inline void take(u64 *acc, u64 j, i64 key, i64 value) {
    *acc += ((u64)key ^ j) + ((u64)value ^ (j << 32));
}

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

static inline bool entry_less(i64 ak, i64 av, i64 bk, i64 bv) {
    return ak < bk || (ak == bk && av < bv);
}

// Entries pushed during verification: extreme keys and values, equal keys
// with different values, and one entry twice.
static const i64 EDGE[8][2] = {
    {I64_MIN, 5}, {I64_MAX, 0}, {I64_MIN, -5},      {0, 0},
    {I64_MIN, -5}, {-1, I64_MIN}, {I64_MAX, I64_MAX}, {I64_MIN, I64_MIN},
};

// Hash the observable state of the heap. Checks the heap property at every
// position through slot(), hashes the contents independently of their
// layout, then pushes a few special entries and pops the smallest entries.
// The heap is modified: this is the last thing a case does with it.
//
// Where the C++ driver dereferences an optional it knows to be present, this
// port reads the outputs of the call; they are preset to 0 so that a missing
// entry is folded as (0, 0) instead of being undefined.
static u64 verify_full(const char *case_name, u64 n, heap *hp) {
    u64 h = FOLD_INIT;
    u64 len = (u64)heap_len(hp);
    fold(&h, len);

    i64 *bk = xmalloc(len, sizeof *bk);
    i64 *bv = xmalloc(len, sizeof *bv);
    for (u64 i = 0; i < len; i++) {
        heap_slot(hp, (size_t)i, &bk[i], &bv[i]);
    }
    u64 sum = 0, xr = 0;
    for (u64 i = 0; i < len; i++) {
        if (i > 0) {
            u64 p = (i - 1) / 2;
            if (entry_less(bk[i], bv[i], bk[p], bv[p])) {
                fail(case_name, n,
                     "heap property violated: slot(%llu) is smaller than its parent slot(%llu)",
                     (unsigned long long)i, (unsigned long long)p);
            }
        }
        u64 e = mix64((u64)bk[i] ^ mix64((u64)bv[i]));
        sum += e;
        xr ^= e;
    }
    fold(&h, sum);
    fold(&h, xr);
    free(bk);
    free(bv);

    i64 tk = 0, tv = 0;
    bool t = heap_peek(hp, &tk, &tv);
    fold(&h, t ? 1 : 0);
    if (t) {
        fold(&h, (u64)tk);
        fold(&h, (u64)tv);
    }

    for (u64 j = 0; j < 8; j++) heap_push(hp, EDGE[j][0], EDGE[j][1]);
    fold(&h, (u64)heap_len(hp));
    tk = 0, tv = 0;
    t = heap_peek(hp, &tk, &tv);
    fold(&h, (u64)tk);
    fold(&h, (u64)tv);

    // The smallest entries, in order.
    u64 takes = min_u64(len + 8, 72);
    for (u64 j = 0; j < takes; j++) {
        tk = 0, tv = 0;
        t = heap_pop(hp, &tk, &tv);
        fold(&h, t ? 1 : 0);
        fold(&h, (u64)tk);
        fold(&h, (u64)tv);
    }
    fold(&h, (u64)heap_len(hp));

    // replace and push_pop, with a new entry that is smaller than everything
    // and one that is larger than everything.
    tk = 0, tv = 0;
    t = heap_replace(hp, I64_MIN, I64_MIN, &tk, &tv);
    fold(&h, t ? 1 : 0);
    if (t) {
        fold(&h, (u64)tk);
        fold(&h, (u64)tv);
    }
    tk = 0, tv = 0;
    t = heap_replace(hp, I64_MAX, I64_MAX, &tk, &tv);
    fold(&h, (u64)tk);
    fold(&h, (u64)tv);
    i64 ek = 0, ev = 0;
    heap_push_pop(hp, I64_MIN, I64_MIN, &ek, &ev);
    fold(&h, (u64)ek);
    fold(&h, (u64)ev);
    heap_push_pop(hp, I64_MAX, I64_MAX, &ek, &ev);
    fold(&h, (u64)ek);
    fold(&h, (u64)ev);
    fold(&h, (u64)heap_len(hp));

    if (len + 8 <= 72) {  // small heap: empty it completely
        while (heap_pop(hp, &tk, &tv)) {
            fold(&h, (u64)tk);
            fold(&h, (u64)tv);
        }
        fold(&h, (u64)heap_len(hp));
        t = heap_peek(hp, &tk, &tv);
        fold(&h, t ? 1 : 0);
        t = heap_pop(hp, &tk, &tv);
        fold(&h, t ? 1 : 0);
        heap_push_pop(hp, 3, 4, &ek, &ev);  // on an empty heap: returns the new entry
        fold(&h, (u64)ek);
        fold(&h, (u64)ev);
        fold(&h, (u64)heap_len(hp));
        t = heap_replace(hp, 1, 2, &tk, &tv);  // on an empty heap: adds the entry
        fold(&h, t ? 1 : 0);
        heap_push(hp, 1, 1);
        tk = 0, tv = 0;
        t = heap_pop(hp, &tk, &tv);
        fold(&h, (u64)tk);
        fold(&h, (u64)tv);
        fold(&h, (u64)heap_len(hp));
    }
    (void)t;
    return h;
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// push_random:     8 rounds of n pushes of random keys into an empty heap.
// push_descending: 6 rounds of n pushes of descending keys, so that every
//                  new entry travels all the way up to the root.
// Each round builds a new heap; the previous one is destroyed outside the
// timed region.
static Result case_push(const char *name, u64 n, bool descending) {
    const u64 rounds = descending ? 6 : 8;
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        ks[i] = descending ? (i64)(2 * (n - i)) : key_at(i);
        vs[i] = val_of(ks[i]);
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        heap *hp = heap_new();
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            heap_push(hp, ks[i], vs[i]);
        }
        ns += now_ns() - t0;
        acc += (u64)heap_len(hp);
        i64 tk = 0, tv = 0;
        heap_peek(hp, &tk, &tv);
        fold(&h, (u64)tk);
        fold(&h, (u64)tv);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, hp));
        heap_free(hp);
    }
    free(ks);
    free(vs);
    return (Result){rounds * n, ns, acc, h};
}

// build: 12 rounds that each build a heap of n entries from arrays in random
// order.
static Result case_build(const char *name, u64 n) {
    const u64 rounds = 12;
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        ks[i] = key_at(i);
        vs[i] = val_of(ks[i]);
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        u64 t0 = now_ns();
        heap *hp = heap_build(ks, vs, (size_t)n);
        ns += now_ns() - t0;
        acc += (u64)heap_len(hp);
        i64 tk = 0, tv = 0;
        heap_peek(hp, &tk, &tv);
        fold(&h, (u64)tk);
        fold(&h, (u64)tv);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, hp));
        heap_free(hp);
    }
    free(ks);
    free(vs);
    return (Result){rounds * n, ns, acc, h};
}

// pop_all: pop every entry of a heap of n entries (the second half of a heap
// sort), leaving an empty heap that must still be usable.
static Result case_pop_all(const char *name, u64 n) {
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        ks[i] = key_at(i);
        vs[i] = val_of(ks[i]);
    }
    heap *hp = heap_build(ks, vs, (size_t)n);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        i64 ek = 0, ev = 0;
        heap_pop(hp, &ek, &ev);
        take(&acc, j, ek, ev);
    }
    u64 ns = now_ns() - t0;
    Result r = {n, ns, acc, verify_full(name, n, hp)};
    heap_free(hp);
    free(ks);
    free(vs);
    return r;
}

// hold:    n times, pop the smallest entry and push a new one (the "hold"
//          model of a simulation's event queue), on a heap of n entries.
// replace: the same workload with one replace() per step.
// Step j adds an entry whose key lies a random distance above (j + 1) * 4096,
// which is roughly where the smallest key is by then.
static Result case_hold(const char *name, u64 n, bool use_replace) {
    const u64 step = 4096;
    u64 span = n * step;       // the initial keys are spread over [0, span)
    u64 ahead = span / 8 + 1;  // new keys land in the lowest eighth of that
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    i64 *nk = xmalloc(n, sizeof *nk);
    i64 *nv = xmalloc(n, sizeof *nv);
    for (u64 i = 0; i < n; i++) {
        u64 r = rnd(4, i);
        ks[i] = (i64)(r % span);
        vs[i] = (i64)(mix64(r) | 1);
    }
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(5, j);
        nk[j] = (i64)((j + 1) * step + r % ahead);
        nv[j] = (i64)(mix64(r) | 1);
    }
    heap *hp = heap_build(ks, vs, (size_t)n);
    u64 acc = 0;
    u64 t0 = now_ns();
    if (use_replace) {
        for (u64 j = 0; j < n; j++) {
            i64 ek = 0, ev = 0;
            heap_replace(hp, nk[j], nv[j], &ek, &ev);
            take(&acc, j, ek, ev);
        }
    } else {
        for (u64 j = 0; j < n; j++) {
            i64 ek = 0, ev = 0;
            heap_pop(hp, &ek, &ev);
            take(&acc, j, ek, ev);
            heap_push(hp, nk[j], nv[j]);
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {n, ns, acc, verify_full(name, n, hp)};
    heap_free(hp);
    free(ks);
    free(vs);
    free(nk);
    free(nv);
    return r;
}

// merge: a k-way merge of k = min(n, 4096) sorted runs holding 4n entries in
// total. The heap holds the next entry of every run, with the run's number
// as its value. Each step looks at the smallest entry and replaces it with
// the next entry of the same run, or pops it when that run is used up. The
// heap stays small enough for the CPU caches.
static Result case_merge(const char *name, u64 n) {
    u64 k = min_u64(n, 4096);
    u64 per = 4 * n / k;  // entries per run
    // Run r is rk[r * per .. (r + 1) * per), ascending.
    i64 *rk = xmalloc(k * per, sizeof *rk);
    u64 *pos = xmalloc(k, sizeof *pos);
    u64 *end = xmalloc(k, sizeof *end);
    heap *hp = heap_new();
    for (u64 r = 0; r < k; r++) {
        u64 key = rnd(6, r) % 1024;
        for (u64 i = 0; i < per; i++) {
            rk[r * per + i] = (i64)key;
            key += rnd(7, r * per + i) % 1024 + 1;
        }
        heap_push(hp, rk[r * per], (i64)r);  // the run's first entry
        pos[r] = r * per + 1;
        end[r] = (r + 1) * per;
    }
    u64 count = k * per;
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        i64 tk = 0, tv = 0;
        heap_peek(hp, &tk, &tv);
        u64 r = (u64)tv;
        i64 ek = 0, ev = 0;
        if (pos[r] < end[r]) {
            heap_replace(hp, rk[pos[r]], (i64)r, &ek, &ev);
            pos[r]++;
        } else {
            heap_pop(hp, &ek, &ev);
        }
        take(&acc, j, ek, ev);
    }
    u64 ns = now_ns() - t0;
    Result res = {count, ns, acc, verify_full(name, n, hp)};
    heap_free(hp);
    free(rk);
    free(pos);
    free(end);
    return res;
}

// top_k: keep the k = max(1, n / 4) largest of a stream of 4n random
// entries: push the first k, then push_pop each of the others, which drops
// the smallest of the k + 1.
static Result case_top_k(const char *name, u64 n) {
    u64 k = max_u64(1, n / 4);
    u64 count = 4 * n;
    i64 *ks = xmalloc(count, sizeof *ks);
    i64 *vs = xmalloc(count, sizeof *vs);
    for (u64 j = 0; j < count; j++) {
        ks[j] = key_at(j);
        vs[j] = val_of(ks[j]);
    }
    heap *hp = heap_new();
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < k; j++) {
        heap_push(hp, ks[j], vs[j]);
    }
    for (u64 j = k; j < count; j++) {
        i64 ek, ev;
        heap_push_pop(hp, ks[j], vs[j], &ek, &ev);
        take(&acc, j, ek, ev);
    }
    u64 ns = now_ns() - t0;
    Result r = {count, ns, acc, verify_full(name, n, hp)};
    heap_free(hp);
    free(ks);
    free(vs);
    return r;
}

// sort_blocks: 2 passes that sort the n entries in blocks of 1024: push a
// block, pop it all, then the next block, on one heap that is emptied again
// and again and stays inside the CPU caches.
static Result case_sort_blocks(const char *name, u64 n) {
    const u64 passes = 2, block = 1024;
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        ks[i] = key_at(i);
        vs[i] = val_of(ks[i]);
    }
    heap *hp = heap_new();
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 lo = 0; lo < n; lo += block) {
            u64 hi = min_u64(n, lo + block);
            for (u64 i = lo; i < hi; i++) {
                heap_push(hp, ks[i], vs[i]);
            }
            for (u64 i = lo; i < hi; i++) {
                i64 ek = 0, ev = 0;
                heap_pop(hp, &ek, &ev);
                take(&acc, i, ek, ev);
            }
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * 2 * n, ns, acc, verify_full(name, n, hp)};
    heap_free(hp);
    free(ks);
    free(vs);
    return r;
}

enum { OP_PUSH = 0, OP_POP = 1, OP_PEEK = 2 };

// mixed: a stream of 2n operations on a heap of n entries: 50% push, 40% pop,
// 10% peek. Keys are drawn from a domain of n / 16 values, so many entries
// share a key and are ordered by their values.
static Result case_mixed(const char *name, u64 n) {
    u64 domain = n / 16 + 1;
    u64 count = 2 * n;
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        u64 r = rnd(8, i);
        ks[i] = (i64)(r % domain);
        vs[i] = (i64)(mix64(r) | 1);
    }
    u8 *op = xmalloc(count, sizeof *op);
    i64 *a = xmalloc(count, sizeof *a);
    i64 *b = xmalloc(count, sizeof *b);
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(9, j);
        u64 p = r % 100;
        a[j] = (i64)((r >> 8) % domain);
        b[j] = (i64)(mix64(r) | 1);
        op[j] = p < 50 ? OP_PUSH : p < 90 ? OP_POP : OP_PEEK;
    }
    heap *hp = heap_build(ks, vs, (size_t)n);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        i64 ek, ev;
        switch (op[j]) {
            case OP_PUSH:
                heap_push(hp, a[j], b[j]);
                break;
            case OP_POP:
                if (heap_pop(hp, &ek, &ev)) take(&acc, j, ek, ev);
                break;
            default:
                if (heap_peek(hp, &ek, &ev)) take(&acc, j, ek, ev);
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {count, ns, acc, verify_full(name, n, hp)};
    heap_free(hp);
    free(ks);
    free(vs);
    free(op);
    free(a);
    free(b);
    return r;
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "push_random", "push_descending", "build", "pop_all",     "hold",
    "replace",     "merge",           "top_k", "sort_blocks", "mixed",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "push_random")) return case_push(name, n, false);
    if (!strcmp(name, "push_descending")) return case_push(name, n, true);
    if (!strcmp(name, "build")) return case_build(name, n);
    if (!strcmp(name, "pop_all")) return case_pop_all(name, n);
    if (!strcmp(name, "hold")) return case_hold(name, n, false);
    if (!strcmp(name, "replace")) return case_hold(name, n, true);
    if (!strcmp(name, "merge")) return case_merge(name, n);
    if (!strcmp(name, "top_k")) return case_top_k(name, n);
    if (!strcmp(name, "sort_blocks")) return case_sort_blocks(name, n);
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
