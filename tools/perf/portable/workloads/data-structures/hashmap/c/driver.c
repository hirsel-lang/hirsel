// Hash map benchmark driver (C). This is a port of lang/cpp/driver.cpp, the
// canonical driver; it must produce identical "checksum" and "verify" values
// for a correct hash map. Keep it in step with that file case by case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"get_hit","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the map
//   timed   (timed)    a tight loop of map operations; results are summed
//                      into "checksum" (wrapping u64 arithmetic). A few
//                      cases run it in several rounds and add the times up;
//                      the work between rounds (refilling the map) is untimed
//   verify  (untimed)  inspect the map; results are hashed into "verify"

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "hashmap.h"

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

// The smallest capacity (a power of two, at least 16) whose load factor stays
// at or below 7/8 with `entries` entries.
static u64 min_capacity(u64 entries) {
    u64 c = 16;
    while (entries * 8 > c * 7) c *= 2;
    return c;
}

// capacity() must be a power of two of at least 16, must respect the maximum
// load factor of 7/8, and must not exceed twice the smallest capacity that
// fits `max_keys` entries, where `max_keys` is an upper bound on the number
// of entries the map can ever have held in this case.
static void check_capacity(const char *case_name, u64 n, u64 len, u64 cap, u64 max_keys) {
    if (cap < 16 || (cap & (cap - 1)) != 0) {
        fail(case_name, n, "capacity() = %llu is not a power of two of at least 16",
             (unsigned long long)cap);
    }
    if (len * 8 > cap * 7) {
        fail(case_name, n, "load factor above 7/8: len() = %llu with capacity() = %llu",
             (unsigned long long)len, (unsigned long long)cap);
    }
    u64 limit = 2 * min_capacity(max_keys);
    if (cap > limit) {
        fail(case_name, n,
             "capacity() = %llu but a map that has held at most %llu entries may have a "
             "capacity of at most %llu",
             (unsigned long long)cap, (unsigned long long)max_keys, (unsigned long long)limit);
    }
}

static const i64 EDGE_KEYS[5] = {0, -1, 1, I64_MIN, I64_MAX};

// Hash the observable state of the map: its length, a full scan (hashed
// independently of the order the entries come in), some point lookups, and
// the behaviour of a few special keys. The map is left as it was found.
static u64 verify_full(const char *case_name, u64 n, hashmap *m, u64 max_keys) {
    u64 h = FOLD_INIT;
    u64 len = (u64)hashmap_len(m);
    fold(&h, len);
    check_capacity(case_name, n, len, (u64)hashmap_capacity(m), max_keys);

    i64 *bk = xmalloc(len + 1, sizeof *bk);
    i64 *bv = xmalloc(len + 1, sizeof *bv);
    u64 c = (u64)hashmap_scan(m, bk, bv);
    fold(&h, c);
    u64 sum = 0, xr = 0;
    for (u64 i = 0; i < c; i++) {
        u64 e = mix64((u64)bk[i] ^ mix64((u64)bv[i]));
        sum += e;
        xr ^= e;
    }
    fold(&h, sum);
    fold(&h, xr);
    free(bk);
    free(bv);

    for (u64 j = 0; j < 64; j++) {
        i64 k = key_at(rnd(101, j) % (2 * n));
        i64 v = 0;
        bool found = hashmap_get(m, k, &v);
        fold(&h, found ? 1 : 0);
        fold(&h, found ? (u64)v : 0);
    }

    for (u64 j = 0; j < 5; j++) {
        i64 k = EDGE_KEYS[j];
        i64 v = 0;
        bool found = hashmap_get(m, k, &v);
        fold(&h, found ? 1 : 0);
        fold(&h, found ? (u64)v : 0);
        if (found) continue;  // already an entry: leave it alone
        fold(&h, hashmap_insert(m, k, 7) ? 1 : 0);  // new key
        found = hashmap_get(m, k, &v);
        fold(&h, found ? (u64)v : 0);
        fold(&h, hashmap_insert(m, k, 9) ? 1 : 0);  // replaces the value
        found = hashmap_get(m, k, &v);
        fold(&h, found ? (u64)v : 0);
        fold(&h, (u64)hashmap_len(m));
        fold(&h, hashmap_remove(m, k) ? 1 : 0);
        fold(&h, hashmap_remove(m, k) ? 1 : 0);  // already removed
        found = hashmap_get(m, k, &v);
        fold(&h, found ? 1 : 0);
    }
    fold(&h, (u64)hashmap_len(m));
    return h;
}

// Look up `k` and fold (present, value) into h, as the C++ driver does with
// std::optional: (1, v) when present, (0, 0) when absent.
static inline void fold_get(u64 *h, const hashmap *m, i64 k) {
    i64 v = 0;
    bool found = hashmap_get(m, k, &v);
    fold(h, found ? 1 : 0);
    fold(h, found ? (u64)v : 0);
}

// Insert key_at(0..count) with their initial values (untimed setup).
static void fill(hashmap *m, u64 count) {
    for (u64 i = 0; i < count; i++) {
        i64 k = key_at(i);
        hashmap_insert(m, k, val_of(k));
    }
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// insert: 2 rounds of n inserts of new keys into an empty map, growing it
// from 16 slots. Each round builds a new map; the previous one is destroyed
// outside the timed region.
static Result case_insert(const char *name, u64 n) {
    const u64 rounds = 2;
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 i = 0; i < n; i++) {
        ks[i] = key_at(i);
        vs[i] = val_of(ks[i]);
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        hashmap *m = hashmap_new();
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            acc += hashmap_insert(m, ks[i], vs[i]) ? 1 : 0;
        }
        ns += now_ns() - t0;
        fold(&h, (u64)hashmap_len(m));
        fold(&h, (u64)hashmap_capacity(m));
        if (round + 1 == rounds) fold(&h, verify_full(name, n, m, n));
        hashmap_free(m);
    }
    Result r = {rounds * n, ns, acc, h};
    free(ks);
    free(vs);
    return r;
}

// update: 6 passes of n inserts that each replace the value of a key that is
// already present.
static Result case_update(const char *name, u64 n) {
    const u64 passes = 6;
    hashmap *m = hashmap_new();
    fill(m, n);
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(2, j);
        ks[j] = key_at(r % n);
        vs[j] = (i64)(mix64(r) | 1);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            acc += hashmap_insert(m, ks[j], vs[j]) ? 1 : 0;
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * n, ns, acc, verify_full(name, n, m, n)};
    hashmap_free(m);
    free(ks);
    free(vs);
    return r;
}

// get_hit:  8 passes of n lookups of keys that are present, in random order.
// get_miss: 4 passes of n lookups of keys that are absent.
static Result case_get(const char *name, u64 n, bool hit) {
    const u64 passes = hit ? 8 : 4;
    hashmap *m = hashmap_new();
    fill(m, n);
    i64 *q = xmalloc(n, sizeof *q);
    for (u64 j = 0; j < n; j++) {
        q[j] = hit ? key_at(rnd(3, j) % n) : key_at(n + j);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            i64 v;
            if (hashmap_get(m, q[j], &v)) {
                acc += (u64)v + 1;
            }
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * n, ns, acc, verify_full(name, n, m, n)};
    hashmap_free(m);
    free(q);
    return r;
}

// get_dense: n lookups, half of present and half of absent keys, on a map
// filled to just under the maximum load factor for its capacity.
static Result case_get_dense(const char *name, u64 n) {
    u64 count = min_capacity(n) * 7 / 8 - 2;
    hashmap *m = hashmap_new();
    fill(m, count);
    i64 *q = xmalloc(n, sizeof *q);
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(7, j);
        q[j] = (r & 1) ? key_at((r >> 8) % count) : key_at(count + j);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        i64 v;
        if (hashmap_get(m, q[j], &v)) {
            acc += (u64)v + 1;
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {n, ns, acc, verify_full(name, n, m, count)};
    hashmap_free(m);
    free(q);
    return r;
}

// scan: 80 full scans of a map of n entries.
static Result case_scan(const char *name, u64 n) {
    hashmap *m = hashmap_new();
    fill(m, n);
    const u64 scans = 80;
    i64 *bk = xmalloc(n, sizeof *bk);
    i64 *bv = xmalloc(n, sizeof *bv);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 s = 0; s < scans; s++) {
        u64 c = (u64)hashmap_scan(m, bk, bv);
        acc += c;
        for (u64 x = 0; x < c; x++) {
            acc += (u64)bk[x] + (u64)bv[x];
        }
    }
    u64 ns = now_ns() - t0;
    Result r = {scans, ns, acc, verify_full(name, n, m, n)};
    hashmap_free(m);
    free(bk);
    free(bv);
    return r;
}

// delete_half: 4 rounds that each remove half of the keys of a map of n keys.
// Between rounds the removed keys are inserted again (untimed).
static Result case_delete_half(const char *name, u64 n) {
    const u64 rounds = 4;
    hashmap *m = hashmap_new();
    fill(m, n);
    u64 count = n / 2;
    i64 *d = xmalloc(count, sizeof *d);
    i64 *dv = xmalloc(count, sizeof *dv);
    for (u64 j = 0; j < count; j++) {
        d[j] = key_at(2 * j + 1);
        dv[j] = val_of(d[j]);
    }
    u64 acc = 0, ns = 0;
    for (u64 round = 0; round < rounds; round++) {
        if (round > 0) {  // put the removed keys back (untimed)
            for (u64 j = 0; j < count; j++) hashmap_insert(m, d[j], dv[j]);
        }
        u64 t0 = now_ns();
        for (u64 j = 0; j < count; j++) {
            acc += hashmap_remove(m, d[j]) ? 1 : 0;
        }
        ns += now_ns() - t0;
    }

    u64 h = verify_full(name, n, m, n);
    for (u64 i = 0; i < n; i++) {  // removed keys are gone, the rest remain
        fold_get(&h, m, key_at(i));
    }
    for (u64 j = 0; j < 16; j++) {  // removing keys that were never present
        fold(&h, hashmap_remove(m, key_at(n + j)) ? 1 : 0);
    }
    if (n >= 2) fold(&h, hashmap_remove(m, key_at(1)) ? 1 : 0);  // already removed
    fold(&h, (u64)hashmap_len(m));
    hashmap_free(m);
    free(d);
    free(dv);
    return (Result){rounds * count, ns, acc, h};
}

// delete_all: 3 rounds that each remove every key of a map of n keys, in an
// order unrelated to the order of insertion, leaving an empty map that must
// still be usable. The map is filled before each round (untimed): the first
// time from new, after that by refilling the emptied map.
static Result case_delete_all(const char *name, u64 n) {
    const u64 rounds = 3;
    hashmap *m = hashmap_new();
    i64 *ks = xmalloc(n, sizeof *ks);
    i64 *vs = xmalloc(n, sizeof *vs);
    i64 *d = xmalloc(n, sizeof *d);
    for (u64 i = 0; i < n; i++) {
        ks[i] = key_at(i);
        vs[i] = val_of(ks[i]);
    }
    for (u64 j = 0; j < n; j++) d[j] = ks[(j * 1000000007ULL) % n];
    u64 acc = 0, ns = 0;
    for (u64 round = 0; round < rounds; round++) {
        for (u64 i = 0; i < n; i++) hashmap_insert(m, ks[i], vs[i]);  // (re)fill, untimed
        u64 t0 = now_ns();
        for (u64 j = 0; j < n; j++) {
            acc += hashmap_remove(m, d[j]) ? 1 : 0;
        }
        ns += now_ns() - t0;
    }

    u64 h = verify_full(name, n, m, n);
    u64 again = min_u64(n, 100);  // an emptied map must be usable again
    for (u64 i = 0; i < again; i++) {
        i64 k = key_at(i);
        fold(&h, hashmap_insert(m, k, val_of(k)) ? 1 : 0);
    }
    fold(&h, verify_full(name, n, m, n));
    hashmap_free(m);
    free(ks);
    free(vs);
    free(d);
    return (Result){rounds * n, ns, acc, h};
}

enum { OP_GET = 0, OP_INSERT = 1, OP_REMOVE = 2 };

// Run a precomputed operation stream of length n; shared by `mixed` and `churn`.
static inline u64 run_ops(hashmap *m, u64 n, const u8 *op, const i64 *a, const i64 *b) {
    u64 acc = 0;
    for (u64 j = 0; j < n; j++) {
        switch (op[j]) {
            case OP_GET: {
                i64 v;
                if (hashmap_get(m, a[j], &v)) acc += (u64)v + 1;
                break;
            }
            case OP_INSERT:
                acc += hashmap_insert(m, a[j], b[j]) ? 1 : 0;
                break;
            default:
                acc += hashmap_remove(m, a[j]) ? 1 : 0;
        }
    }
    return acc;
}

// mixed: 4 passes over a stream of n operations on a map of n keys: 70% get,
// 15% insert, 15% remove. Keys are drawn from a domain of 2n keys, half of
// which start out present. Each pass starts from the map the previous one
// left behind.
static Result case_mixed(const char *name, u64 n) {
    const u64 passes = 4;
    hashmap *m = hashmap_new();
    fill(m, n);
    u8 *op = xmalloc(n, sizeof *op);
    i64 *a = xmalloc(n, sizeof *a);
    i64 *b = xmalloc(n, sizeof *b);
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(9, j);
        u64 p = r % 100;
        a[j] = key_at((r >> 8) % (2 * n));
        if (p < 70) {
            op[j] = OP_GET;
            b[j] = 0;
        } else if (p < 85) {
            op[j] = OP_INSERT;
            b[j] = (i64)(mix64(r) | 1);
        } else {
            op[j] = OP_REMOVE;
            b[j] = 0;
        }
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        acc += run_ops(m, n, op, a, b);
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * n, ns, acc, verify_full(name, n, m, 2 * n)};
    hashmap_free(m);
    free(op);
    free(a);
    free(b);
    return r;
}

// churn: 2 passes over a stream of 2n write-heavy operations on an initially
// empty map, over a domain of n/4 keys. The stream alternates between growing
// phases (75% insert, 5% remove) and shrinking phases (5% insert, 75% remove);
// the rest is get. The second pass starts from the map the first left behind.
static Result case_churn(const char *name, u64 n) {
    const u64 passes = 2;
    hashmap *m = hashmap_new();
    u64 domain = max_u64(1, n / 4);
    u64 count = 2 * n;
    u8 *op = xmalloc(count, sizeof *op);
    i64 *a = xmalloc(count, sizeof *a);
    i64 *b = xmalloc(count, sizeof *b);
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(10, j);
        u64 p = r % 100;
        bool grow = ((j * 8 / count) % 2) == 0;
        u64 insert_below = grow ? 75 : 5;
        a[j] = key_at((r >> 8) % domain);
        if (p < insert_below) {
            op[j] = OP_INSERT;
            b[j] = (i64)(mix64(r) | 1);
        } else if (p < 80) {
            op[j] = OP_REMOVE;
            b[j] = 0;
        } else {
            op[j] = OP_GET;
            b[j] = 0;
        }
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        acc += run_ops(m, count, op, a, b);
    }
    u64 ns = now_ns() - t0;
    Result r = {passes * count, ns, acc, verify_full(name, n, m, domain)};
    hashmap_free(m);
    free(op);
    free(a);
    free(b);
    return r;
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "insert", "update",      "get_hit",    "get_miss", "get_dense",
    "scan",   "delete_half", "delete_all", "mixed",    "churn",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "insert")) return case_insert(name, n);
    if (!strcmp(name, "update")) return case_update(name, n);
    if (!strcmp(name, "get_hit")) return case_get(name, n, true);
    if (!strcmp(name, "get_miss")) return case_get(name, n, false);
    if (!strcmp(name, "get_dense")) return case_get_dense(name, n);
    if (!strcmp(name, "scan")) return case_scan(name, n);
    if (!strcmp(name, "delete_half")) return case_delete_half(name, n);
    if (!strcmp(name, "delete_all")) return case_delete_all(name, n);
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
