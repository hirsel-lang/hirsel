// Skip list benchmark driver (C). This is a port of lang/cpp/driver.cpp,
// the canonical driver; it must produce identical "checksum" and "verify"
// values for a correct skip list. Keep it in step with that file case by
// case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"get_hit","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the list
//   timed   (timed)    a tight loop of skip list operations; results are summed
//                      into "checksum" (wrapping u64 arithmetic). A few
//                      cases run it in several rounds and add the times up;
//                      the work between rounds (refilling the list) is untimed
//   verify  (untimed)  inspect the list; results are hashed into "verify"

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "skiplist.h"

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

// The value first stored for a key. Always odd, so never INT64_MIN.
static inline i64 val_of(i64 k) {
    return (i64)(mix64((u64)k ^ 0xA5A5A5A5A5A5A5A5ULL) | 1);
}

// The j-th pseudo-random number of stream `salt`.
static inline u64 rnd(u64 salt, u64 j) { return mix64(mix64(salt) + j); }

// Order-sensitive hash step (FNV-1a over 64-bit words).
static const u64 FOLD_INIT = 0xCBF29CE484222325ULL;
static inline void fold(u64 *h, u64 x) { *h = (*h ^ x) * 0x100000001B3ULL; }

static inline i64 sat_add(i64 a, i64 span) {
    return a > I64_MAX - span ? I64_MAX : a + span;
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
// that zero-length arrays (e.g. n/2 == 0) are still valid pointers.
static void *xmalloc(size_t count, size_t size) {
    void *p = malloc((count ? count : 1) * size);
    if (!p) abort();
    return p;
}

static int cmp_i64(const void *pa, const void *pb) {
    i64 a = *(const i64 *)pa, b = *(const i64 *)pb;
    return (a > b) - (a < b);
}

// key_at(0..n), sorted ascending (untimed setup). Caller frees.
static i64 *sorted_keys(u64 n) {
    i64 *s = xmalloc(n, sizeof *s);
    for (u64 i = 0; i < n; i++) s[i] = key_at(i);
    qsort(s, n, sizeof *s, cmp_i64);
    return s;
}

// Check the tower heights of a skip list holding `len` keys through
// skiplist_height() and skiplist_level_count(). Tower heights are random, so
// these numbers differ between correct implementations: they are checked but
// never hashed. The checks are exact where the structure dictates the answer,
// and statistical where it does not, with bounds that a correct list drawing
// heights with any p between 1/8 and 3/4 fails with probability far below
// 1e-9 per check:
//   - height() is 0 for an empty list, and otherwise between
//     max(1, floor(log2(len)) / 4) (integer division) and 64;
//   - level_count(0) == len, the counts never grow with the level,
//     level_count(height - 1) >= 1 and level_count(height) == 0;
//   - with 4096 keys or more, between len/16 and 0.8 * len nodes reach
//     level 1.
static void check_levels(const char *case_name, u64 n, const skiplist *t, u64 len) {
    u64 height = (u64)skiplist_height(t);
    u64 lo = 0, hi = 0;
    if (len > 0) {
        u64 lg = 0;  // floor(log2(len))
        while ((len >> lg) > 1) lg++;
        lo = max_u64(1, lg / 4);
        hi = 64;
    }
    if (height < lo || height > hi) {
        fail(case_name, n,
             "height() = %llu but a skip list with %llu keys must have between "
             "%llu and %llu levels",
             (unsigned long long)height, (unsigned long long)len, (unsigned long long)lo,
             (unsigned long long)hi);
    }
    u64 prev = len;
    for (u64 level = 0; level <= height; level++) {
        u64 c = (u64)skiplist_level_count(t, (size_t)level);
        if (level == 0 && c != len) {
            fail(case_name, n, "level_count(0) = %llu but len() = %llu", (unsigned long long)c,
                 (unsigned long long)len);
        }
        if (level > 0 && c > prev) {
            fail(case_name, n, "level_count(%llu) = %llu is larger than level_count(%llu) = %llu",
                 (unsigned long long)level, (unsigned long long)c, (unsigned long long)(level - 1),
                 (unsigned long long)prev);
        }
        if (level + 1 == height && c == 0) {
            fail(case_name, n, "height() = %llu but level_count(%llu) = 0",
                 (unsigned long long)height, (unsigned long long)level);
        }
        if (level == height && c != 0) {
            fail(case_name, n, "height() = %llu but level_count(%llu) = %llu",
                 (unsigned long long)height, (unsigned long long)level, (unsigned long long)c);
        }
        if (level == 1 && len >= 4096 && (c * 16 < len || c * 10 > len * 8)) {
            fail(case_name, n,
                 "level_count(1) = %llu for %llu keys, but between len/16 and 0.8 * len nodes "
                 "must reach level 1",
                 (unsigned long long)c, (unsigned long long)len);
        }
        prev = c;
    }
}

// Look up `k` and fold (present, value) into h, as the C++ driver does with
// std::optional: (1, v) when present, (0, 0) when absent.
static inline void fold_get(u64 *h, const skiplist *t, i64 k) {
    i64 v = 0;
    bool found = skiplist_get(t, k, &v);
    fold(h, found ? 1 : 0);
    fold(h, found ? (u64)v : 0);
}

// Hash the observable state of the list: its length, a full in-order scan,
// some point lookups, and some range queries with arbitrary bounds.
static u64 verify_full(const char *case_name, u64 n, const skiplist *t) {
    u64 h = FOLD_INIT;
    u64 len = (u64)skiplist_len(t);
    fold(&h, len);
    check_levels(case_name, n, t, len);

    i64 *bk = xmalloc(len + 1, sizeof *bk);
    i64 *bv = xmalloc(len + 1, sizeof *bv);
    u64 c = (u64)skiplist_range(t, I64_MIN, I64_MAX, bk, bv, len + 1);
    fold(&h, c);
    for (u64 i = 0; i < c; i++) {
        fold(&h, (u64)bk[i]);
        fold(&h, (u64)bv[i]);
    }
    free(bk);
    free(bv);

    for (u64 j = 0; j < 64; j++) {
        i64 k = key_at(rnd(101, j) % (2 * n));
        fold_get(&h, t, k);
    }

    i64 pk[8], pv[8];
    i64 span = (I64_MAX / (i64)(len + 64)) * 16;
    for (u64 j = 0; j < 32; j++) {
        i64 lo = (i64)rnd(102, j);
        i64 hi = sat_add(lo, span);
        c = (u64)skiplist_range(t, lo, hi, pk, pv, 8);
        fold(&h, c);
        for (u64 i = 0; i < c; i++) {
            fold(&h, (u64)pk[i]);
            fold(&h, (u64)pv[i]);
        }
    }

    c = (u64)skiplist_range(t, -5, 5, pk, pv, 8);
    fold(&h, c);
    for (u64 i = 0; i < c; i++) {
        fold(&h, (u64)pk[i]);
        fold(&h, (u64)pv[i]);
    }
    fold(&h, (u64)skiplist_range(t, 5, 4, pk, pv, 8));              // lo > hi
    fold(&h, (u64)skiplist_range(t, I64_MIN, I64_MAX, pk, pv, 0));  // limit 0
    return h;
}

// A new list holding key_at(0..n) with their initial values (untimed setup).
static skiplist *new_filled(u64 n) {
    skiplist *t = skiplist_new();
    for (u64 i = 0; i < n; i++) {
        i64 k = key_at(i);
        skiplist_insert(t, k, val_of(k));
    }
    return t;
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// insert_sequential: 6 rounds of n inserts of ascending keys into an empty list.
// insert_random:     n inserts of random keys into an empty list.
// Each round builds a new list; the previous one is destroyed outside the
// timed region.
static Result case_insert(const char *name, u64 n, bool sequential) {
    const u64 rounds = sequential ? 6 : 1;
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        ks[i] = sequential ? (i64)i - (i64)(n / 2) : key_at(i);
        vs[i] = val_of(ks[i]);
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        skiplist *t = skiplist_new();
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            acc += skiplist_insert(t, ks[i], vs[i]) ? 1 : 0;
        }
        ns += now_ns() - t0;
        fold(&h, (u64)skiplist_len(t));
        if (round + 1 == rounds) fold(&h, verify_full(name, n, t));
        skiplist_free(t);
    }
    Result r = {rounds * n, ns, acc, h};
    free(ks);
    free(vs);
    return r;
}

// get_hit:  2 passes of n lookups of keys that are present, in random order.
// get_miss: 2 passes of n lookups of keys that are absent.
static Result case_get(const char *name, u64 n, bool hit) {
    const u64 passes = 2;
    skiplist *t = new_filled(n);
    i64 *q = xmalloc(n, sizeof *q);
    for (u64 j = 0; j < n; j++) {
        q[j] = hit ? key_at(rnd(3, j) % n) : key_at(n + j);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            i64 v;
            if (skiplist_get(t, q[j], &v)) {
                acc += (u64)v + 1;
            }
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * n, ns, acc, verify_full(name, n, t)};
    skiplist_free(t);
    free(q);
    return r;
}

// range_short: n/8 range queries that each return 100 entries.
// range_long:  200 range queries that each return n/10 entries.
static Result case_range(const char *name, u64 n, bool is_short) {
    skiplist *t = new_filled(n);
    i64 *sorted = sorted_keys(n);

    u64 span = is_short ? min_u64(100, n) : max_u64(1, n / 10);
    u64 q = is_short ? max_u64(1, n / 8) : 200;
    u64 limit = is_short ? 128 : span;
    i64 *lo = xmalloc(q, sizeof *lo);
    i64 *hi = xmalloc(q, sizeof *hi);
    for (u64 j = 0; j < q; j++) {
        u64 start = rnd(is_short ? 5 : 6, j) % (n - span + 1);
        lo[j] = sorted[start];
        hi[j] = sorted[start + span - 1];
    }
    i64 *bk = xmalloc(limit, sizeof *bk);
    i64 *bv = xmalloc(limit, sizeof *bv);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < q; j++) {
        u64 c = (u64)skiplist_range(t, lo[j], hi[j], bk, bv, limit);
        acc += c;
        for (u64 x = 0; x < c; x++) {
            acc += (u64)bk[x] + (u64)bv[x];
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {q, ns, acc, verify_full(name, n, t)};
    skiplist_free(t);
    free(sorted);
    free(lo);
    free(hi);
    free(bk);
    free(bv);
    return r;
}

// delete_random: 2 rounds that each remove half of the keys of a list of n
// keys, in random order. Between rounds the removed keys are inserted again
// (untimed).
static Result case_delete_random(const char *name, u64 n) {
    const u64 rounds = 2;
    skiplist *t = new_filled(n);
    u64 m = n / 2;
    i64 *d = xmalloc(m, sizeof *d);
    i64 *dv = xmalloc(m, sizeof *dv);
    for (u64 j = 0; j < m; j++) {
        d[j] = key_at(2 * j + 1);
        dv[j] = val_of(d[j]);
    }
    u64 acc = 0, ns = 0;
    for (u64 round = 0; round < rounds; round++) {
        if (round > 0) {  // put the removed keys back (untimed)
            for (u64 j = 0; j < m; j++) skiplist_insert(t, d[j], dv[j]);
        }
        u64 t0 = now_ns();
        for (u64 j = 0; j < m; j++) {
            acc += skiplist_remove(t, d[j]) ? 1 : 0;
        }
        ns += now_ns() - t0;
    }

    u64 h = verify_full(name, n, t);
    for (u64 i = 0; i < n; i++) {  // removed keys are gone, the rest remain
        fold_get(&h, t, key_at(i));
    }
    for (u64 j = 0; j < 16; j++) {  // removing keys that were never present
        fold(&h, skiplist_remove(t, key_at(n + j)) ? 1 : 0);
    }
    if (n >= 2) fold(&h, skiplist_remove(t, key_at(1)) ? 1 : 0);  // already removed
    fold(&h, (u64)skiplist_len(t));
    skiplist_free(t);
    free(d);
    free(dv);
    return (Result){rounds * m, ns, acc, h};
}

// delete_sequential: 5 rounds that each remove every key of a list of n keys
// in ascending order, leaving an empty list. The list is filled before each
// round (untimed): the first time from new, after that by refilling the
// emptied list, always in the same random order.
static Result case_delete_sequential(const char *name, u64 n) {
    const u64 rounds = 5;
    skiplist *t = skiplist_new();
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    i64 *sorted = xmalloc(n, sizeof *sorted);
    for (u64 i = 0; i < n; i++) {
        ks[i] = key_at(i);
        vs[i] = val_of(ks[i]);
        sorted[i] = ks[i];
    }
    qsort(sorted, n, sizeof *sorted, cmp_i64);
    u64 acc = 0, ns = 0;
    for (u64 round = 0; round < rounds; round++) {
        for (u64 i = 0; i < n; i++) skiplist_insert(t, ks[i], vs[i]);  // (re)fill, untimed
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            acc += skiplist_remove(t, sorted[i]) ? 1 : 0;
        }
        ns += now_ns() - t0;
    }

    u64 h = verify_full(name, n, t);
    u64 m = min_u64(n, 100);  // an emptied list must be usable again
    for (u64 i = 0; i < m; i++) {
        i64 k = key_at(i);
        fold(&h, skiplist_insert(t, k, val_of(k)) ? 1 : 0);
    }
    fold(&h, verify_full(name, n, t));
    skiplist_free(t);
    free(ks);
    free(vs);
    free(sorted);
    return (Result){rounds * n, ns, acc, h};
}

enum { OP_GET = 0, OP_INSERT = 1, OP_REMOVE = 2, OP_RANGE = 3 };

// Run a precomputed operation stream of length n; shared by `mixed` and `churn`.
static inline u64 run_ops(skiplist *t, u64 n, const u8 *op, const i64 *a, const i64 *b, i64 *bk,
                          i64 *bv, u64 limit) {
    u64 acc = 0;
    for (u64 j = 0; j < n; j++) {
        switch (op[j]) {
            case OP_GET: {
                i64 v;
                if (skiplist_get(t, a[j], &v)) acc += (u64)v + 1;
                break;
            }
            case OP_INSERT:
                acc += skiplist_insert(t, a[j], b[j]) ? 1 : 0;
                break;
            case OP_REMOVE:
                acc += skiplist_remove(t, a[j]) ? 1 : 0;
                break;
            default: {
                u64 c = (u64)skiplist_range(t, a[j], b[j], bk, bv, limit);
                acc += c;
                for (u64 x = 0; x < c; x++) acc += (u64)bk[x] + (u64)bv[x];
            }
        }
    }
    return acc;
}

// mixed: n operations on a list of n keys: 70% get, 12% insert, 12% remove,
// 6% range (about 32 entries each). Keys are drawn from a domain of 2n keys,
// half of which start out present.
static Result case_mixed(const char *name, u64 n) {
    skiplist *t = new_filled(n);
    u8 *op = xmalloc(n, sizeof *op);
    i64 *a = xmalloc(n, sizeof *a);
    i64 *b = xmalloc(n, sizeof *b);
    i64 span = (I64_MAX / (i64)(n + 64)) * 64;
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(9, j);
        u64 p = r % 100;
        i64 k = key_at((r >> 8) % (2 * n));
        a[j] = k;
        if (p < 70) {
            op[j] = OP_GET;
            b[j] = 0;
        } else if (p < 82) {
            op[j] = OP_INSERT;
            b[j] = (i64)(mix64(r) | 1);
        } else if (p < 94) {
            op[j] = OP_REMOVE;
            b[j] = 0;
        } else {
            op[j] = OP_RANGE;
            b[j] = sat_add(k, span);
        }
    }
    i64 bk[64], bv[64];
    u64 t0 = now_ns();
    u64 acc = run_ops(t, n, op, a, b, bk, bv, 64);
    u64 ns = now_ns() - t0;
    Result r = {n, ns, acc, verify_full(name, n, t)};
    skiplist_free(t);
    free(op);
    free(a);
    free(b);
    return r;
}

// churn: 3 passes over a stream of n write-heavy operations on an initially
// empty list, over a domain of n/16 keys. The stream alternates between
// growing phases (75% insert, 5% remove) and shrinking phases (5% insert,
// 75% remove); the rest is 15% get and 5% range. Each pass starts from the
// list the previous one left behind.
static Result case_churn(const char *name, u64 n) {
    const u64 passes = 3;
    skiplist *t = skiplist_new();
    u64 domain = max_u64(1, n / 16);
    u8 *op = xmalloc(n, sizeof *op);
    i64 *a = xmalloc(n, sizeof *a);
    i64 *b = xmalloc(n, sizeof *b);
    i64 span = (I64_MAX / (i64)(domain + 64)) * 16;
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(10, j);
        u64 p = r % 100;
        i64 k = key_at((r >> 8) % domain);
        bool grow = ((j * 8 / n) % 2) == 0;
        u64 insert_below = grow ? 75 : 5;
        a[j] = k;
        if (p < insert_below) {
            op[j] = OP_INSERT;
            b[j] = (i64)(mix64(r) | 1);
        } else if (p < 80) {
            op[j] = OP_REMOVE;
            b[j] = 0;
        } else if (p < 95) {
            op[j] = OP_GET;
            b[j] = 0;
        } else {
            op[j] = OP_RANGE;
            b[j] = sat_add(k, span);
        }
    }
    i64 bk[64], bv[64];
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        acc += run_ops(t, n, op, a, b, bk, bv, 64);
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * n, ns, acc, verify_full(name, n, t)};
    skiplist_free(t);
    free(op);
    free(a);
    free(b);
    return r;
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "insert_sequential", "insert_random", "get_hit",           "get_miss", "range_short",
    "range_long",        "delete_random", "delete_sequential", "mixed",    "churn",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "insert_sequential")) return case_insert(name, n, true);
    if (!strcmp(name, "insert_random")) return case_insert(name, n, false);
    if (!strcmp(name, "get_hit")) return case_get(name, n, true);
    if (!strcmp(name, "get_miss")) return case_get(name, n, false);
    if (!strcmp(name, "range_short")) return case_range(name, n, true);
    if (!strcmp(name, "range_long")) return case_range(name, n, false);
    if (!strcmp(name, "delete_random")) return case_delete_random(name, n);
    if (!strcmp(name, "delete_sequential")) return case_delete_sequential(name, n);
    if (!strcmp(name, "mixed")) return case_mixed(name, n);
    if (!strcmp(name, "churn")) return case_churn(name, n);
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
