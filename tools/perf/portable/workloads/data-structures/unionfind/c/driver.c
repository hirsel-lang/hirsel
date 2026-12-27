// Union-find benchmark driver (C). This is a port of lang/cpp/driver.cpp,
// the canonical driver; it must produce identical "checksum" and "verify"
// values for a correct union-find. Keep it in step with that file case by
// case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"random_unions","n":1000,"rep":0,"warmup":true,"ops":2000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the forest
//   timed   (timed)    a tight loop of union-find operations; results are
//                      summed into "checksum". Most cases run it in several
//                      rounds, each on a new structure, and add the times up;
//                      the work between rounds is untimed
//   verify  (untimed)  inspect the forest; results are hashed into "verify"
//
// Which element represents a set is up to the implementation, so a
// representative never enters a checksum or a hash. Checksums are built from
// what uf_union() and uf_connected() answer and from set sizes; the partition
// itself is hashed through the smallest element of every element's set.
//
// Every checksum accumulated in a timed loop stays below 2^53, so the
// JavaScript drivers can keep it in a plain number.

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "unionfind.h"

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef uint64_t u64;
typedef uint32_t u32;
typedef uint8_t u8;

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

// The j-th random pair of elements below m (m >= 1) of stream `salt`, both
// taken from one random number: the low 32 bits give a, the high 32 bits b.
static inline void pair_at(u64 salt, u64 j, u64 m, u32 *a, u32 *b) {
    u64 r = rnd(salt, j);
    *a = (u32)((r & 0xFFFFFFFFULL) % m);
    *b = (u32)((r >> 32) % m);
}

// Order-sensitive hash step (FNV-1a over 64-bit words).
static const u64 FOLD_INIT = 0xCBF29CE484222325ULL;
static inline void fold(u64 *h, u64 x) { *h = (*h ^ x) * 0x100000001B3ULL; }

// What a true answer at step j adds to a checksum: a small weight that
// depends on the step, so the sum records which steps answered true.
static inline u64 tag(u64 j) { return (j & 1023) + 1; }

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

// calloc counterpart of xmalloc (zero-filled).
static void *xcalloc(size_t count, size_t size) {
    void *p = calloc(count ? count : 1, size);
    if (!p) abort();
    return p;
}

// floor(log2(x)) for x >= 1.
static inline u32 floor_log2(u64 x) {
    u32 r = 0;
    while (x > 1) {
        x >>= 1;
        r++;
    }
    return r;
}

// A random permutation of 0 .. m-1 (Fisher-Yates over stream `salt`).
static void permutation(u32 *p, u64 m, u64 salt) {
    for (u64 i = 0; i < m; i++) p[i] = (u32)i;
    for (u64 i = m; i > 1; i--) {
        u64 k = rnd(salt, i - 1) % i;
        u32 t = p[i - 1];
        p[i - 1] = p[k];
        p[k] = t;
    }
}

// Follow uf_parent() from x up to the root of its tree, which is returned;
// its distance from x is stored in `*depth`. Fails if uf_parent() leaves the
// elements, or if the root is more than `cap` steps away (which also stops a
// cycle).
static u32 walk_root(const char *case_name, u64 n, unionfind *uf, u32 x, u32 cap, u32 *depth) {
    u32 m = uf_len(uf);
    u32 y = x;
    u32 d = 0;
    for (;;) {
        u32 p = uf_parent(uf, y);
        if (p == y) break;
        if (p >= m) {
            fail(case_name, n, "parent(%u) = %u is not an element", y, p);
        }
        d++;
        if (d > cap) {
            fail(case_name, n,
                 "following parent() from element %u does not reach a root within %u steps; "
                 "union by size or by rank keeps every tree of %u elements at most "
                 "floor(log2(%u)) levels deep",
                 x, cap, m, m);
        }
        y = p;
    }
    *depth = d;
    return y;
}

// The root of x's tree, found through uf_parent() only (no uf_find(), so
// nothing is compressed).
static u32 root_of(const char *case_name, u64 n, unionfind *uf, u32 x) {
    u32 d = 0;
    return walk_root(case_name, n, uf, x, floor_log2(uf_len(uf)), &d);
}

// Check that uf_find(x) shortens the path of an element x that is `d` >= 2
// levels deep: afterwards x must be at most ceil(d / 2) levels deep (path
// halving and path splitting reach exactly that, full path compression 1).
static void check_shortening(const char *case_name, u64 n, unionfind *uf, u32 x, u32 d, u32 root) {
    u32 f = uf_find(uf, x);
    if (f != root) {
        fail(case_name, n, "find(%u) is not the root reached by following parent()", x);
    }
    u32 d2 = 0;
    walk_root(case_name, n, uf, x, d, &d2);
    if (d2 > (d + 1) / 2) {
        fail(case_name, n,
             "element %u was %u levels deep and is still %u levels deep after find(); find must "
             "shorten the path (full compression, halving or splitting)",
             x, d, d2);
    }
}

// Behaviour on fresh structures, independent of the case: the empty and the
// one-element structure, two long chains of unions that build a degenerate
// tree without a union heuristic, and a balanced build of maximal height
// whose deepest element must get closer to the root through uf_find().
static u64 verify_fresh(const char *case_name, u64 n) {
    u64 h = FOLD_INIT;
    {
        unionfind *e = uf_new(0);
        fold(&h, uf_len(e));
        fold(&h, uf_sets(e));
        uf_free(e);
    }
    {
        unionfind *one = uf_new(1);
        fold(&h, uf_len(one));
        fold(&h, uf_sets(one));
        fold(&h, uf_find(one, 0) == 0 ? 1 : 0);
        fold(&h, uf_parent(one, 0) == 0 ? 1 : 0);
        fold(&h, uf_set_size(one, 0));
        fold(&h, uf_connected(one, 0, 0) ? 1 : 0);
        fold(&h, uf_union(one, 0, 0) ? 1 : 0);
        fold(&h, uf_sets(one));
        uf_free(one);
    }
    // Chains: uf_union(i, i + 1) for ascending i, then for descending i. A
    // forest that links without a heuristic (always the first root under the
    // second, or the second under the first, or by element number) turns one
    // of them into a path of 1000 levels.
    const u32 c = 1000;
    for (u32 dir = 0; dir < 2; dir++) {
        unionfind *ch = uf_new(c);
        for (u32 k = 0; k + 1 < c; k++) {
            u32 i = dir == 0 ? k : c - 2 - k;
            fold(&h, uf_union(ch, i, i + 1) ? 1 : 0);
        }
        fold(&h, uf_sets(ch));
        fold(&h, uf_union(ch, 0, c - 1) ? 1 : 0);
        fold(&h, uf_union(ch, c / 2, c / 3) ? 1 : 0);
        u32 cap = floor_log2(c);
        for (u32 x = 0; x < c; x++) {
            u32 d = 0;
            walk_root(case_name, n, ch, x, cap, &d);
        }
        fold(&h, uf_set_size(ch, c - 1));
        fold(&h, uf_connected(ch, 0, c - 1) ? 1 : 0);
        fold(&h, uf_sets(ch));
        uf_free(ch);
    }
    // Balanced build of 1024 elements: level by level, unite the roots of
    // the sets {i .. i+s-1} and {i+s .. i+2s-1}. Uniting roots compresses
    // nothing, so union by size or rank builds a tree of exactly 10 levels.
    const u32 b = 1024;
    unionfind *bt = uf_new(b);
    for (u32 s = 1; s < b; s *= 2) {
        for (u32 i = 0; i + s < b; i += 2 * s) {
            u32 ra = root_of(case_name, n, bt, i);
            u32 rb = root_of(case_name, n, bt, i + s);
            fold(&h, uf_union(bt, ra, rb) ? 1 : 0);
        }
        fold(&h, uf_sets(bt));
    }
    u32 cap = floor_log2(b), deep = 0, dmax = 0, droot = 0;
    for (u32 x = 0; x < b; x++) {
        u32 d = 0;
        u32 r = walk_root(case_name, n, bt, x, cap, &d);
        if (d > dmax) {
            dmax = d;
            deep = x;
            droot = r;
        }
    }
    if (dmax >= 2) check_shortening(case_name, n, bt, deep, dmax, droot);
    fold(&h, uf_set_size(bt, deep));
    fold(&h, uf_connected(bt, 0, b - 1) ? 1 : 0);
    fold(&h, uf_union(bt, b - 1, 0) ? 1 : 0);
    fold(&h, uf_sets(bt));
    uf_free(bt);
    return h;
}

// Hash the observable state of the forest: its size, its number of sets, and
// for every element the smallest element of its set (which describes the
// partition exactly, whatever the representatives are), then set sizes and
// uf_connected() for sampled elements and pairs. Checks that following
// uf_parent() from every element reaches, within floor(log2(size of its
// set)) steps, the root that uf_find() returns; that uf_sets() is the number
// of roots; that uf_find() shortens the longest path; and that uf_set_size()
// and uf_connected() agree with the partition. The forest is modified
// (uf_find() compresses paths); this is the last thing a case does with it.
static u64 verify_full(const char *case_name, u64 n, unionfind *uf) {
    u64 h = FOLD_INIT;
    u32 m = uf_len(uf);
    u32 s = uf_sets(uf);
    fold(&h, m);
    fold(&h, s);

    // The tree of every element, through uf_parent() only.
    u32 cap = m > 0 ? floor_log2(m) : 0;
    u32 *root = xmalloc(m, sizeof *root);
    u8 *depth = xmalloc(m, sizeof *depth);
    u32 deep = 0, dmax = 0;
    for (u32 x = 0; x < m; x++) {
        u32 d = 0;
        root[x] = walk_root(case_name, n, uf, x, cap, &d);
        depth[x] = (u8)d;
        if (d > dmax) {
            dmax = d;
            deep = x;
        }
    }
    if (dmax >= 2) check_shortening(case_name, n, uf, deep, dmax, root[deep]);

    // uf_find() returns the root; the number and size of the sets.
    u32 *cnt = xcalloc(m, sizeof *cnt);  // indexed by root
    u32 *low = xcalloc(m, sizeof *low);  // indexed by root
    u32 roots = 0;
    for (u32 x = 0; x < m; x++) {
        u32 f = uf_find(uf, x);
        if (f != root[x]) {
            fail(case_name, n, "find(%u) = %u is not the root reached by following parent() (%u)", x,
                 f, root[x]);
        }
        if (cnt[f] == 0) {
            low[f] = x;
            roots++;
        }
        cnt[f]++;
    }
    if (roots != s) {
        fail(case_name, n, "sets() = %u, but the forest has %u trees", s, roots);
    }
    for (u32 x = 0; x < m; x++) {
        u32 r = root[x];
        if (((u64)1 << depth[x]) > cnt[r]) {
            fail(case_name, n,
                 "element %u is %u levels deep in a set of %u elements; union by size or by rank "
                 "never builds a tree deeper than floor(log2(size of the set))",
                 x, (u32)depth[x], cnt[r]);
        }
        fold(&h, low[r]);
    }

    // Sampled set sizes and pairs: a random pair, then an element and the
    // smallest element of its set.
    u64 samples = min_u64(m, 65536);
    for (u64 j = 0; j < samples; j++) {
        u32 a = 0, b = 0;
        pair_at(11, j, m, &a, &b);
        u32 sz = uf_set_size(uf, a);
        if (sz != cnt[root[a]]) {
            fail(case_name, n, "set_size(%u) = %u, but its set has %u elements", a, sz,
                 cnt[root[a]]);
        }
        fold(&h, sz);
        bool c1 = uf_connected(uf, a, b);
        if (c1 != (root[a] == root[b])) {
            fail(case_name, n, "connected(%u, %u) disagrees with find()", a, b);
        }
        fold(&h, c1 ? 1 : 0);
        u32 l = low[root[b]];
        bool c2 = uf_connected(uf, l, b);
        if (!c2) {
            fail(case_name, n, "connected(%u, %u) is false for two elements of one set", l, b);
        }
        fold(&h, l);
    }
    if (m > 0) {
        fold(&h, uf_connected(uf, 0, m - 1) ? 1 : 0);
        fold(&h, uf_union(uf, m - 1, m - 1) ? 1 : 0);
        fold(&h, uf_sets(uf));
    }
    free(root);
    free(depth);
    free(cnt);
    free(low);
    fold(&h, verify_fresh(case_name, n));
    return h;
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// random_unions: rounds of n unions of random pairs on n singletons, which
// ends with one giant set and many small ones. Each round starts from a new
// structure, created untimed.
static Result case_random_unions(const char *name, u64 n) {
    const u64 rounds = 4;
    u32 *ua = xmalloc(n, sizeof *ua);
    u32 *ub = xmalloc(n, sizeof *ub);
    for (u64 j = 0; j < n; j++) pair_at(1, j, n, &ua[j], &ub[j]);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        unionfind *uf = uf_new((u32)n);
        u64 t0 = now_ns();
        for (u64 j = 0; j < n; j++) {
            acc += uf_union(uf, ua[j], ub[j]) ? tag(j) : 0;
        }
        ns += now_ns() - t0;
        acc += uf_sets(uf);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, uf));
        uf_free(uf);
    }
    free(ua);
    free(ub);
    return (Result){rounds * n, ns, acc, h};
}

// chain: rounds of the n - 1 unions uf_union(i, i + 1), for ascending i in
// even rounds and for descending i in odd rounds. Without a union heuristic,
// one of the two orders builds a single path of n levels.
static Result case_chain(const char *name, u64 n) {
    const u64 rounds = 28;
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        unionfind *uf = uf_new((u32)n);
        u64 t0 = now_ns();
        if (round % 2 == 0) {
            for (u64 i = 0; i + 1 < n; i++) {
                acc += uf_union(uf, (u32)i, (u32)(i + 1)) ? tag(i) : 0;
            }
        } else {
            for (u64 i = n - 1; i > 0; i--) {
                acc += uf_union(uf, (u32)(i - 1), (u32)i) ? tag(i) : 0;
            }
        }
        ns += now_ns() - t0;
        acc += uf_sets(uf);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, uf));
        uf_free(uf);
    }
    return (Result){rounds * (n - 1), ns, acc, h};
}

// pairwise: rounds of balanced merging of the elements taken in a random
// order p. Level by level (s = 1, 2, 4, ...), uf_union(p[i], p[i + s]) for
// every i that is a multiple of 2s, so sets of size s are merged in pairs:
// n - 1 unions in all, on arbitrary members of the sets, which are scattered
// in memory.
static Result case_pairwise(const char *name, u64 n) {
    const u64 rounds = 7;
    u32 *p = xmalloc(n, sizeof *p);
    permutation(p, n, 3);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        unionfind *uf = uf_new((u32)n);
        u64 k = 0;
        u64 t0 = now_ns();
        for (u64 s = 1; s < n; s *= 2) {
            for (u64 i = 0; i + s < n; i += 2 * s) {
                acc += uf_union(uf, p[i], p[i + s]) ? tag(k) : 0;
                k++;
            }
        }
        ns += now_ns() - t0;
        acc += uf_sets(uf);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, uf));
        uf_free(uf);
    }
    free(p);
    return (Result){rounds * (n - 1), ns, acc, h};
}

// find_deep: rounds of n finds of random elements on forests built
// (untimed) to be as deep as the union heuristic allows: the elements, in a
// random order p, are merged level by level as in pairwise, but always by
// uniting the roots of the two sets, into sets of up to 2^k elements with
// 2^k < n / 8. Uniting two roots shortens no path, so with union by size or
// rank every set is a tree of exactly k levels, whose nodes are scattered in
// memory. The finds shorten the paths as they go. uf_find() returns
// representatives, which may not enter a checksum: they are stored, and
// afterwards each is checked to be a root and replaced by the smallest
// element of its set.
static Result case_find_deep(const char *name, u64 n) {
    const u64 rounds = 7;
    u64 cap = max_u64(1, n / 16);
    u32 *p = xmalloc(n, sizeof *p);
    u32 *q = xmalloc(n, sizeof *q);
    u32 *r = xmalloc(n, sizeof *r);
    u32 *cur = xmalloc(n, sizeof *cur);
    u32 *low = xcalloc(n, sizeof *low);
    permutation(p, n, 3);
    for (u64 j = 0; j < n; j++) q[j] = (u32)(rnd(4, j) % n);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        unionfind *uf = uf_new((u32)n);
        // cur[i] is the root of the set that starts at position i of p.
        for (u64 i = 0; i < n; i++) cur[i] = p[i];
        for (u64 s = 1; s < cap; s *= 2) {
            for (u64 i = 0; i + s < n; i += 2 * s) {
                u32 ra = cur[i];
                uf_union(uf, ra, cur[i + s]);
                u32 nr = uf_parent(uf, ra);  // ra itself, or the root it now hangs from
                if (uf_parent(uf, nr) != nr) {
                    fail(name, n, "after uniting two roots, the first is neither a root nor a child of one");
                }
                cur[i] = nr;
            }
        }
        u64 t0 = now_ns();
        for (u64 j = 0; j < n; j++) {
            r[j] = uf_find(uf, q[j]);
        }
        ns += now_ns() - t0;
        // The smallest element of every set, indexed by its root.
        for (u64 x = n; x > 0; x--) low[uf_find(uf, (u32)(x - 1))] = (u32)(x - 1);
        for (u64 j = 0; j < n; j++) {
            if (uf_parent(uf, r[j]) != r[j]) {
                fail(name, n, "find(%u) returned %u, which is not a root", q[j], r[j]);
            }
            acc += low[r[j]] ^ (j & 1023);
        }
        acc += uf_sets(uf);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, uf));
        uf_free(uf);
    }
    free(p);
    free(q);
    free(r);
    free(cur);
    free(low);
    return (Result){rounds * n, ns, acc, h};
}

// connected_same:   passes over n uf_connected() queries on a forest of sets
//                   of 1024 random elements each; 90% of the pairs are two
//                   elements of the same set, 10% are random.
// connected_random: the same with random pairs, which are almost never in
//                   the same set.
// The forest is built untimed: in each set, every element is united with a
// random earlier element of the set.
static Result case_connected(const char *name, u64 n, bool same) {
    const u64 passes = 14;
    const u64 g = 1024;
    u32 *p = xmalloc(n, sizeof *p);
    u32 *qa = xmalloc(n, sizeof *qa);
    u32 *qb = xmalloc(n, sizeof *qb);
    permutation(p, n, 3);
    unionfind *uf = uf_new((u32)n);
    for (u64 i = 0; i < n; i++) {
        u64 k = i % g;
        if (k > 0) uf_union(uf, p[i], p[i - 1 - rnd(5, i) % k]);
    }
    for (u64 j = 0; j < n; j++) {
        u64 x = rnd(6, j);
        if (same && x % 10 != 0) {
            u64 i = (x >> 8) % n;
            u64 g0 = i - i % g;
            u64 gs = min_u64(g, n - g0);
            qa[j] = p[i];
            qb[j] = p[g0 + (x >> 40) % gs];
        } else {
            pair_at(7, j, n, &qa[j], &qb[j]);
        }
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            acc += uf_connected(uf, qa[j], qb[j]) ? tag(j) : 0;
        }
    }
    u64 ns = now_ns() - t0;
    acc += uf_sets(uf);
    Result res = {passes * n, ns, acc, verify_full(name, n, uf)};
    uf_free(uf);
    free(p);
    free(qa);
    free(qb);
    return res;
}

// set_size: passes over n uf_set_size() queries of random elements, on a
// forest made (untimed) by n / 2 random unions, which leaves sets of very
// different sizes.
static Result case_set_size(const char *name, u64 n) {
    const u64 passes = 10;
    u32 *q = xmalloc(n, sizeof *q);
    unionfind *uf = uf_new((u32)n);
    for (u64 j = 0; j < n / 2; j++) {
        u32 a = 0, b = 0;
        pair_at(8, j, n, &a, &b);
        uf_union(uf, a, b);
    }
    for (u64 j = 0; j < n; j++) q[j] = (u32)(rnd(9, j) % n);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            acc += uf_set_size(uf, q[j]) ^ (j & 1023);
        }
    }
    u64 ns = now_ns() - t0;
    acc += uf_sets(uf);
    Result res = {passes * n, ns, acc, verify_full(name, n, uf)};
    uf_free(uf);
    free(q);
    return res;
}

enum { OP_UNION = 0, OP_CONNECTED = 1, OP_SET_SIZE = 2 };

// percolation: rounds of site percolation on a w x w grid, w = floor(sqrt(n
// / 2)), plus a virtual top and bottom element (w * w + 2 elements). The
// cells are opened in random order; opening a cell unites it with each open
// neighbour (and with top or bottom in the first and last row), and after
// every w openings uf_connected(top, bottom) asks whether the grid
// percolates. The stream of operations is precomputed.
static Result case_percolation(const char *name, u64 n) {
    const u64 rounds = 6;
    u64 w = 1;
    while ((w + 1) * (w + 1) <= n / 2) w++;
    u64 cells = w * w;
    u32 top = (u32)cells, bottom = (u32)(cells + 1);
    u32 *order = xmalloc(cells, sizeof *order);
    permutation(order, cells, 10);
    u8 *open = xcalloc(cells, sizeof *open);
    // At most 2w(w-1) neighbour unions, 2w top/bottom unions and w queries.
    u64 maxlen = 2 * cells + 3 * w;
    u8 *op = xmalloc(maxlen, sizeof *op);
    u32 *a = xmalloc(maxlen, sizeof *a);
    u32 *b = xmalloc(maxlen, sizeof *b);
    u64 len = 0;
    for (u64 k = 0; k < cells; k++) {
        u64 c = order[k];
        u64 row = c / w, col = c % w;
        open[c] = 1;
        u64 nb[4] = {c - w, c + w, c - 1, c + 1};
        bool ok[4] = {row > 0, row + 1 < w, col > 0, col + 1 < w};
        if (row == 0) {
            op[len] = OP_UNION;
            a[len] = (u32)c;
            b[len] = top;
            len++;
        }
        if (row + 1 == w) {
            op[len] = OP_UNION;
            a[len] = (u32)c;
            b[len] = bottom;
            len++;
        }
        for (u64 e = 0; e < 4; e++) {
            if (ok[e] && open[nb[e]]) {
                op[len] = OP_UNION;
                a[len] = (u32)c;
                b[len] = (u32)nb[e];
                len++;
            }
        }
        if ((k + 1) % w == 0) {
            op[len] = OP_CONNECTED;
            a[len] = top;
            b[len] = bottom;
            len++;
        }
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        unionfind *uf = uf_new((u32)(cells + 2));
        u64 t0 = now_ns();
        for (u64 j = 0; j < len; j++) {
            bool yes = op[j] == OP_UNION ? uf_union(uf, a[j], b[j]) : uf_connected(uf, a[j], b[j]);
            acc += yes ? tag(j) : 0;
        }
        ns += now_ns() - t0;
        acc += uf_sets(uf);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, uf));
        uf_free(uf);
    }
    free(order);
    free(open);
    free(op);
    free(a);
    free(b);
    return (Result){rounds * len, ns, acc, h};
}

// kruskal_small: Kruskal's algorithm on many small graphs of v = min(n,
// 4096) vertices and 4v random edges each, taken in order (as if sorted by
// weight): uf_union() says whether an edge joins two components, that is,
// whether it belongs to the minimum spanning forest. Each graph has its own
// structure, which fits in the CPU caches. A pass processes all the graphs
// (about n edges in all) in one timed region, on structures created untimed
// just before it; there are several passes.
static Result case_kruskal_small(const char *name, u64 n) {
    const u64 passes = 20;
    u64 v = min_u64(n, 4096);
    u64 e = 4 * v;
    u64 graphs = max_u64(1, n / e);
    u64 len = graphs * e;
    u32 *ea = xmalloc(len, sizeof *ea);
    u32 *eb = xmalloc(len, sizeof *eb);
    for (u64 j = 0; j < len; j++) pair_at(12, j, v, &ea[j], &eb[j]);
    unionfind **ufs = xmalloc(graphs, sizeof *ufs);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 gi = 0; gi < graphs; gi++) ufs[gi] = uf_new((u32)v);
        u64 t0 = now_ns();
        for (u64 gi = 0; gi < graphs; gi++) {
            unionfind *uf = ufs[gi];
            for (u64 j = gi * e; j < (gi + 1) * e; j++) {
                acc += uf_union(uf, ea[j], eb[j]) ? tag(j) : 0;
            }
        }
        ns += now_ns() - t0;
        for (u64 gi = 0; gi < graphs; gi++) acc += uf_sets(ufs[gi]);
        if (pass + 1 == passes) fold(&h, verify_full(name, n, ufs[graphs - 1]));
        for (u64 gi = 0; gi < graphs; gi++) uf_free(ufs[gi]);
    }
    free(ufs);
    free(ea);
    free(eb);
    return (Result){passes * len, ns, acc, h};
}

// mixed_small: streams of 2v operations on random elements of a structure of
// v = min(n, 65536) elements, which fits in the CPU caches: 40% union, 50%
// connected, 10% set_size. Over a stream the sets grow from singletons into
// one giant set. Each stream has its own structure. A pass runs all the
// streams (about n operations in all) in one timed region, on structures
// created untimed just before it; there are several passes.
static Result case_mixed_small(const char *name, u64 n) {
    const u64 passes = 10;
    u64 v = min_u64(n, 65536);
    u64 e = 2 * v;
    u64 streams = max_u64(1, n / e);
    u64 len = streams * e;
    u8 *op = xmalloc(len, sizeof *op);
    u32 *a = xmalloc(len, sizeof *a);
    u32 *b = xmalloc(len, sizeof *b);
    for (u64 j = 0; j < len; j++) {
        u64 x = rnd(13, j);
        u64 pc = x % 100;
        a[j] = (u32)((x >> 8) % v);
        b[j] = (u32)((x >> 36) % v);
        op[j] = pc < 40 ? OP_UNION : pc < 90 ? OP_CONNECTED : OP_SET_SIZE;
    }
    unionfind **ufs = xmalloc(streams, sizeof *ufs);
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 si = 0; si < streams; si++) ufs[si] = uf_new((u32)v);
        u64 t0 = now_ns();
        for (u64 si = 0; si < streams; si++) {
            unionfind *uf = ufs[si];
            for (u64 j = si * e; j < (si + 1) * e; j++) {
                switch (op[j]) {
                    case OP_UNION:
                        acc += uf_union(uf, a[j], b[j]) ? tag(j) : 0;
                        break;
                    case OP_CONNECTED:
                        acc += uf_connected(uf, a[j], b[j]) ? tag(j) : 0;
                        break;
                    default:
                        acc += uf_set_size(uf, a[j]) ^ (j & 1023);
                }
            }
        }
        ns += now_ns() - t0;
        for (u64 si = 0; si < streams; si++) acc += uf_sets(ufs[si]);
        if (pass + 1 == passes) fold(&h, verify_full(name, n, ufs[streams - 1]));
        for (u64 si = 0; si < streams; si++) uf_free(ufs[si]);
    }
    free(ufs);
    free(op);
    free(a);
    free(b);
    return (Result){passes * len, ns, acc, h};
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "random_unions",    "chain",    "pairwise",    "find_deep",     "connected_same",
    "connected_random", "set_size", "percolation", "kruskal_small", "mixed_small",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "random_unions")) return case_random_unions(name, n);
    if (!strcmp(name, "chain")) return case_chain(name, n);
    if (!strcmp(name, "pairwise")) return case_pairwise(name, n);
    if (!strcmp(name, "find_deep")) return case_find_deep(name, n);
    if (!strcmp(name, "connected_same")) return case_connected(name, n, true);
    if (!strcmp(name, "connected_random")) return case_connected(name, n, false);
    if (!strcmp(name, "set_size")) return case_set_size(name, n);
    if (!strcmp(name, "percolation")) return case_percolation(name, n);
    if (!strcmp(name, "kruskal_small")) return case_kruskal_small(name, n);
    if (!strcmp(name, "mixed_small")) return case_mixed_small(name, n);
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
