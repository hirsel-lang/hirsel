// R-tree benchmark driver (C). This is a port of lang/cpp/driver.cpp, the
// canonical driver; it must produce identical "checksum" and "verify" values
// for a correct R-tree. Keep it in step with that file case by case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"search_small","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload arrays and, if needed, the tree
//   timed   (timed)    a tight loop of tree operations; results are combined
//                      into "checksum" (wrapping arithmetic). The insert
//                      cases run it in several rounds and add the times up;
//                      the work between rounds is untimed
//   verify  (untimed)  query the tree; results are hashed into "verify"
//
// Two correct R-trees may have different shapes (tie-breaking is left to the
// implementation), so nothing that is hashed depends on the shape: search
// results are sets and are hashed independently of their order, nearest()
// results are fully determined, and height() and node_count() are only
// checked against bounds that every legal tree meets.
//
// The timed loops only read precomputed arrays and combine what the tree
// returns; they never compute a workload value from a returned id. Their
// accumulators are 32-bit (lo and hi halves of the checksum), so that every
// value in a hot loop is a small integer in every language.

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "rtree.h"

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef uint64_t u64;
typedef int64_t i64;
typedef uint32_t u32;
typedef int32_t i32;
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

// Order-sensitive hash step (FNV-1a over 64-bit words).
static const u64 FOLD_INIT = 0xCBF29CE484222325ULL;
static inline void fold(u64 *h, u64 x) { *h = (*h ^ x) * 0x100000001B3ULL; }

static inline u64 min_u64(u64 a, u64 b) { return a < b ? a : b; }
static inline u64 max_u64(u64 a, u64 b) { return a > b ? a : b; }
static inline i64 min_i64(i64 a, i64 b) { return a < b ? a : b; }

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

// Coordinates are integers in [0, W).
#define W ((i64)1 << 20)
#define MAX_ID ((i32)2147483647)

// The id of the i-th workload entry: a bijection from i < 2^30 onto the even
// numbers in [0, 2^31). Odd ids are left for the edge cases of verify_full.
static inline i32 id_of(u64 i) { return (i32)(((i * 0x9E3779B1ULL) & 0x3FFFFFFFULL) << 1); }

// 32-bit mix of an id, for the checksums of the timed loops (wrapping u32
// multiplication; Math.imul in JavaScript).
static inline u32 idmix(u32 a) { return a * 0x9E3779B1u; }

// Fold the ids a search returned (the j-th search of a timed loop) into the
// two halves of a checksum, independently of their order.
static inline void take_set(u32 *lo, u32 *hi, u64 j, const i32 *ids, u64 t) {
    u32 s = 0, x = 0;
    for (u64 i = 0; i < t; i++) {
        s += idmix((u32)ids[i]);
        x ^= (u32)ids[i];
    }
    *lo += s ^ (u32)j;
    *hi += x + (u32)t;
}

// Fold the ids nearest() returned (in order) into the two halves of a
// checksum.
static inline void take_list(u32 *lo, u32 *hi, u64 j, const i32 *ids, u64 c) {
    for (u64 i = 0; i < c; i++) {
        *lo += idmix((u32)ids[i] ^ (u32)i);
        *hi += (u32)ids[i] ^ (u32)j;
    }
    *hi += (u32)c;
}

static inline u64 halves(u32 lo, u32 hi) { return ((u64)hi << 32) | (u64)lo; }

static inline i64 clamp(i64 v, i64 lo, i64 hi) { return v < lo ? lo : (v > hi ? hi : v); }
static inline u64 clamp_u64(u64 v, u64 lo, u64 hi) { return v < lo ? lo : (v > hi ? hi : v); }

// floor(sqrt(v)) for v < 2^62, by bisection (exact in every language).
static u64 isqrt(u64 v) {
    u64 lo = 0, hi = 1ULL << 31;
    while (lo < hi) {
        u64 mid = (lo + hi + 1) / 2;
        if (mid * mid <= v) lo = mid; else hi = mid - 1;
    }
    return lo;
}

// The side of a square window that holds about `per` entries' worth of area
// when n entries are spread over the whole domain (clamped to [1, W]).
static i64 side_for(u64 per, u64 n) {
    return clamp((i64)isqrt(per * (1ULL << 40) / n), 1, W);
}

// --------------------------------------------------------- workload data
//
// Data: rectangles of mixed sizes (20% points, 70% small with sides below
// 128, 9.8% medium with sides below 1024, 0.2% large with sides below 2^14),
// 70% of them around 4096 cluster centres (each with a spread between 2^11
// and 2^15) and 30% spread uniformly, and 1% exact copies of an earlier
// rectangle (under a different id). 64 square holes of side 2^14, on a
// grid of pitch 2^17, are kept empty: a rectangle that would overlap a hole
// is moved to the right of it. The search_miss queries lie inside the holes.

#define CLUSTERS ((u64)4096)
#define HOLE_PITCH ((i64)1 << 17)
#define HOLE_SIDE ((i64)1 << 14)
#define HOLE_OFF ((HOLE_PITCH - HOLE_SIDE) / 2)  // start of a hole in its cell

typedef struct {
    i32 *x0, *y0, *x1, *y1, *id;
} Rects;

static Rects rects_new(u64 count) {
    Rects r = {xmalloc(count, sizeof(i32)), xmalloc(count, sizeof(i32)), xmalloc(count, sizeof(i32)),
               xmalloc(count, sizeof(i32)), xmalloc(count, sizeof(i32))};
    return r;
}

static Rects rects_copy(const Rects *s, u64 count) {
    Rects r = rects_new(count);
    memcpy(r.x0, s->x0, count * sizeof(i32));
    memcpy(r.y0, s->y0, count * sizeof(i32));
    memcpy(r.x1, s->x1, count * sizeof(i32));
    memcpy(r.y1, s->y1, count * sizeof(i32));
    memcpy(r.id, s->id, count * sizeof(i32));
    return r;
}

static void rects_free(Rects *r) {
    free(r->x0);
    free(r->y0);
    free(r->x1);
    free(r->y1);
    free(r->id);
}

// Does [lo, hi] (at most 2^15 long) overlap a hole on one axis? Only the
// last hole starting at or before hi can overlap it.
static bool hole_axis(i64 lo, i64 hi) {
    if (hi < HOLE_OFF) return false;
    i64 start = (hi - HOLE_OFF) / HOLE_PITCH * HOLE_PITCH + HOLE_OFF;
    return lo <= start + HOLE_SIDE - 1;
}

// The rectangle of width w and height h (both below 2^15) centred on
// (cx, cy), clipped to the domain and moved out of the holes.
static void make_rect(i64 cx, i64 cy, i64 w, i64 h, i32 *out) {
    i64 x0 = clamp(cx - w / 2, 0, W - 1);
    i64 x1 = min_i64(x0 + w, W - 1);
    i64 y0 = clamp(cy - h / 2, 0, W - 1);
    i64 y1 = min_i64(y0 + h, W - 1);
    if (hole_axis(x0, x1) && hole_axis(y0, y1)) {
        x0 += HOLE_SIDE + w;  // just right of the hole, before the next one
        x1 = min_i64(x0 + w, W - 1);
    }
    out[0] = (i32)x0;
    out[1] = (i32)y0;
    out[2] = (i32)x1;
    out[3] = (i32)y1;
}

// A point from the data's spatial distribution: 70% near a cluster centre,
// 30% uniform. r is a random number.
static void sample_point(u64 r, i64 *px, i64 *py) {
    u64 b = mix64(r);
    if (r % 10 < 7) {
        u64 c = rnd(1, (r >> 8) % CLUSTERS);  // the cluster's centre and spread
        i64 spread = (i64)2048 << ((c >> 40) % 5);
        u64 d = mix64(b);
        *px = clamp((i64)(c % W) + (i64)(b % (u64)spread) - (i64)((b >> 32) % (u64)spread), 0, W - 1);
        *py = clamp((i64)((c >> 20) % W) + (i64)(d % (u64)spread) - (i64)((d >> 32) % (u64)spread), 0,
                    W - 1);
    } else {
        *px = (i64)(b % W);
        *py = (i64)((b >> 32) % W);
    }
}

// Entries first .. first + count - 1 of the workload (entry i gets id_of(i)).
// Copies refer to earlier entries of the same call.
static void gen_entries(Rects *d, u64 first, u64 count) {
    for (u64 k = 0; k < count; k++) {
        u64 i = first + k;
        u64 r = rnd(2, i);
        u64 a = mix64(r);
        d->id[k] = id_of(i);
        if (k > 0 && (r >> 40) % 100 == 0) {  // an exact copy of an earlier rectangle
            u64 src = (r >> 48) % k;
            d->x0[k] = d->x0[src];
            d->y0[k] = d->y0[src];
            d->x1[k] = d->x1[src];
            d->y1[k] = d->y1[src];
            continue;
        }
        u64 kind = r % 1000;
        i64 w = 0, h = 0;
        if (kind < 200) {  // a point
        } else if (kind < 900) {
            w = (i64)(a % 128);
            h = (i64)((a >> 16) % 128);
        } else if (kind < 998) {
            w = (i64)(a % 1024);
            h = (i64)((a >> 16) % 1024);
        } else {
            w = (i64)(a % 16384);
            h = (i64)((a >> 16) % 16384);
        }
        i64 cx, cy;
        sample_point(mix64(a), &cx, &cy);
        i32 out[4];
        make_rect(cx, cy, w, h, out);
        d->x0[k] = out[0];
        d->y0[k] = out[1];
        d->x1[k] = out[2];
        d->y1[k] = out[3];
    }
}

static void insert_all(rtree *t, const Rects *d, u64 count) {
    for (u64 i = 0; i < count; i++) rtree_insert(t, d->x0[i], d->y0[i], d->x1[i], d->y1[i], d->id[i]);
}

// A query window of about side s (each side between s/2 and 3s/2) around a
// point of the data distribution.
static void make_window(u64 r, i64 s, i32 *out) {
    i64 px, py;
    sample_point(r, &px, &py);
    u64 a = mix64(r ^ 0x5555555555555555ULL);
    i64 w = s / 2 + (i64)(a % (u64)(s + 1));
    i64 h = s / 2 + (i64)((a >> 32) % (u64)(s + 1));
    i64 x0 = clamp(px - w / 2, 0, W - 1);
    i64 y0 = clamp(py - h / 2, 0, W - 1);
    out[0] = (i32)x0;
    out[1] = (i32)y0;
    out[2] = (i32)min_i64(x0 + w, W - 1);
    out[3] = (i32)min_i64(y0 + h, W - 1);
}

// A query window inside one of the 64 holes (so it matches nothing), with
// sides between 1 and 2^13.
static void make_miss(u64 r, i32 *out) {
    u64 a = mix64(r);
    i64 hx = (i64)(r % 8) * HOLE_PITCH + HOLE_OFF;
    i64 hy = (i64)((r >> 3) % 8) * HOLE_PITCH + HOLE_OFF;
    i64 w = 1 + (i64)(a % (u64)(HOLE_SIDE / 2));
    i64 h = 1 + (i64)((a >> 16) % (u64)(HOLE_SIDE / 2));
    i64 x0 = hx + (i64)((a >> 32) % (u64)(HOLE_SIDE - w));
    i64 y0 = hy + (i64)((a >> 48) % (u64)(HOLE_SIDE - h));
    out[0] = (i32)x0;
    out[1] = (i32)y0;
    out[2] = (i32)(x0 + w - 1);
    out[3] = (i32)(y0 + h - 1);
}

// A point query (as a degenerate window) at a random point inside a random
// one of the first n entries of d, so that it matches at least that entry
// while it is in the tree.
static void stab_point(u64 r, const Rects *d, u64 n, i32 *out) {
    u64 e = r % n;
    u64 a = mix64(r);
    i32 px = d->x0[e] + (i32)(a % (u64)(d->x1[e] - d->x0[e] + 1));
    i32 py = d->y0[e] + (i32)((a >> 32) % (u64)(d->y1[e] - d->y0[e] + 1));
    out[0] = out[2] = px;
    out[1] = out[3] = py;
}

// Z-order (Morton) code of a point: the bits of x and y interleaved.
static u64 morton(u64 x, u64 y) {
    u64 z = 0;
    for (u64 b = 0; b < 20; b++) {
        z |= ((x >> b) & 1) << (2 * b);
        z |= ((y >> b) & 1) << (2 * b + 1);
    }
    return z;
}

static int cmp_u64(const void *a, const void *b) {
    u64 x = *(const u64 *)a, y = *(const u64 *)b;
    return (x > y) - (x < y);
}

static int cmp_i32(const void *a, const void *b) {
    i32 x = *(const i32 *)a, y = *(const i32 *)b;
    return (x > y) - (x < y);
}

// ------------------------------------------------------------ verification

// The legal range of height() and node_count() for a tree of `len` entries
// with at most 16 and (except the root) at least 6 entries per node, and an
// internal root with at least 2 children.
static void check_shape(const char *case_name, u64 n, rtree *t) {
    u64 len = (u64)rtree_len(t);
    u64 ht = (u64)rtree_height(t);
    u64 nc = (u64)rtree_node_count(t);
    if (len == 0) {
        if (ht != 0) fail(case_name, n, "height() of an empty tree is %llu, not 0", (unsigned long long)ht);
        if (nc != 0) fail(case_name, n, "node_count() of an empty tree is %llu, not 0", (unsigned long long)nc);
        return;
    }
    // Fewest levels: a node holds at most 16 entries, so h levels hold at
    // most 16^h. Most levels: 2 * 6^(h-1) entries are needed for h >= 2.
    u64 hmin = 1, cap = 16;
    while (cap < len) {
        cap *= 16;
        hmin++;
    }
    u64 hmax = 1, need = 12;
    while (need <= len) {
        need *= 6;
        hmax++;
    }
    if (ht < hmin || ht > hmax) {
        fail(case_name, n, "height() = %llu is impossible for %llu entries (it must be between %llu and %llu)",
             (unsigned long long)ht, (unsigned long long)len, (unsigned long long)hmin,
             (unsigned long long)hmax);
    }
    // Fewest nodes: every level has at least ceil(below / 16) nodes. Most
    // nodes: every level below the root has at most floor(below / 6), plus
    // the root.
    u64 nlo = 0, c = len;
    do {
        c = (c + 15) / 16;
        nlo += c;
    } while (c > 1);
    u64 nhi = 1;
    c = len / 6;
    while (c > 0) {
        nhi += c;
        c /= 6;
    }
    if (nc < nlo || nc > nhi) {
        fail(case_name, n,
             "node_count() = %llu is impossible for %llu entries (it must be between %llu and %llu)",
             (unsigned long long)nc, (unsigned long long)len, (unsigned long long)nlo,
             (unsigned long long)nhi);
    }
}

// Hash a set of ids independently of their order.
static void fold_set(u64 *h, const i32 *ids, u64 t) {
    u64 s = 0, x = 0;
    for (u64 i = 0; i < t; i++) {
        u64 e = mix64((u64)(u32)ids[i]);
        s += e;
        x ^= e;
    }
    fold(h, t);
    fold(h, s);
    fold(h, x);
}

// Run one search through a buffer large enough for any answer (`cap`
// elements), check that the answer fits, and hash it.
static u64 search_fold(const char *case_name, u64 n, rtree *t, u64 *h, i32 *buf, u64 cap, i64 x0,
                       i64 y0, i64 x1, i64 y1) {
    u64 got = (u64)rtree_search(t, (i32)x0, (i32)y0, (i32)x1, (i32)y1, buf, (size_t)cap);
    if (got > (u64)rtree_len(t)) fail(case_name, n, "search() reports more matches than len()");
    fold_set(h, buf, got);
    return got;
}

// Rectangles inserted (and removed again) by verify_full, with odd ids.
static const i32 EDGE[6][5] = {
    {0, 0, 0, 0, 1},                                   // the smallest point
    {1048575, 1048575, 1048575, 1048575, MAX_ID},      // the largest point, the largest id
    {0, 0, 1048575, 1048575, 3},                       // the whole domain
    {5, 100, 5, 900000, 5},                            // a vertical line
    {777777, 333333, 777800, 333400, 7},               // the same rectangle ...
    {777777, 333333, 777800, 333400, 9},               // ... twice
};

// Hash the observable state of the tree: its length, the set of all ids, the
// answers to window, point and nearest queries, then the effect of inserting
// and removing some special entries. Checks height() and node_count()
// against the bounds every legal tree meets, and that search() respects its
// cap. The tree is left with the entries it had.
static u64 verify_full(const char *case_name, u64 n, rtree *t) {
    u64 h = FOLD_INIT;
    u64 len = (u64)rtree_len(t);
    fold(&h, len);
    check_shape(case_name, n, t);
    u64 bufcap = len + 16;
    i32 *buf = xmalloc(bufcap, sizeof *buf);

    // Every entry, through a search of the whole domain.
    u64 got = search_fold(case_name, n, t, &h, buf, bufcap, 0, 0, W - 1, W - 1);
    if (got != len) {
        fail(case_name, n, "a search of the whole domain finds %llu entries, but len() = %llu",
             (unsigned long long)got, (unsigned long long)len);
    }
    i32 *all = xmalloc(len, sizeof *all);
    if (len > 0) memcpy(all, buf, len * sizeof *all);
    qsort(all, len, sizeof *all, cmp_i32);
    for (u64 i = 1; i < len; i++) {
        if (all[i] == all[i - 1]) fail(case_name, n, "a search reports the same id twice");
    }

    // The cap: nothing is written with cap 0, and with cap 3 three distinct
    // ids of the answer are written. Either way the total is returned.
    buf[0] = -1;
    got = (u64)rtree_search(t, 0, 0, (i32)(W - 1), (i32)(W - 1), buf, 0);
    if (got != len || buf[0] != -1) fail(case_name, n, "search() with cap 0 must write nothing and return the total");
    if (len >= 3) {
        got = (u64)rtree_search(t, 0, 0, (i32)(W - 1), (i32)(W - 1), buf, 3);
        if (got != len) fail(case_name, n, "search() with a small cap must still return the total");
        for (u64 i = 0; i < 3; i++) {
            if (!bsearch(&buf[i], all, len, sizeof *all, cmp_i32) || (i > 0 && buf[i] == buf[0]) ||
                (i > 1 && buf[i] == buf[1])) {
                fail(case_name, n, "search() with a small cap must write distinct ids of the answer");
            }
        }
    }

    // A grid of 8 x 8 tiles.
    for (i64 ty = 0; ty < 8; ty++) {
        for (i64 tx = 0; tx < 8; tx++) {
            i64 s = W / 8;
            search_fold(case_name, n, t, &h, buf, bufcap, tx * s, ty * s, tx * s + s - 1, ty * s + s - 1);
        }
    }
    // Windows of three sizes, points, and windows in the holes.
    i64 sides[3] = {side_for(2, n), side_for(100, n), side_for(1000, n)};
    for (u64 j = 0; j < 48; j++) {
        i32 q[4];
        make_window(rnd(20, j), sides[j % 3], q);
        search_fold(case_name, n, t, &h, buf, bufcap, q[0], q[1], q[2], q[3]);
    }
    for (u64 j = 0; j < 32; j++) {
        i64 px, py;
        sample_point(rnd(21, j), &px, &py);
        search_fold(case_name, n, t, &h, buf, bufcap, px, py, px, py);
    }
    for (u64 j = 0; j < 8; j++) {
        i32 q[4];
        make_miss(rnd(22, j), q);
        search_fold(case_name, n, t, &h, buf, bufcap, q[0], q[1], q[2], q[3]);
    }

    // Nearest neighbours: k = 1, 8 and more than len, and k = 0.
    i32 near[32];
    for (u64 j = 0; j < 24; j++) {
        i64 px, py;
        sample_point(rnd(23, j), &px, &py);
        u64 k = j % 3 == 0 ? 1 : (j % 3 == 1 ? 8 : 17);
        u64 c = (u64)rtree_nearest(t, (i32)px, (i32)py, (size_t)k, near);
        if (c != min_u64(k, len)) fail(case_name, n, "nearest() must return min(k, len()) ids");
        fold(&h, c);
        for (u64 i = 0; i < c; i++) fold(&h, (u64)(u32)near[i]);
    }
    if (rtree_nearest(t, 0, 0, 0, near) != 0) fail(case_name, n, "nearest() with k = 0 must return 0");

    // Special entries: extreme coordinates and ids, the whole domain, a
    // line, and one rectangle twice.
    for (u64 e = 0; e < 6; e++) rtree_insert(t, EDGE[e][0], EDGE[e][1], EDGE[e][2], EDGE[e][3], EDGE[e][4]);
    fold(&h, (u64)rtree_len(t));
    check_shape(case_name, n, t);
    u64 bigcap = len + 32;
    i32 *big = xmalloc(bigcap, sizeof *big);
    search_fold(case_name, n, t, &h, big, bigcap, 0, 0, 0, 0);
    search_fold(case_name, n, t, &h, big, bigcap, W - 1, W - 1, W - 1, W - 1);
    search_fold(case_name, n, t, &h, big, bigcap, 777777, 333333, 777800, 333400);
    search_fold(case_name, n, t, &h, big, bigcap, 5, 900000, 5, 900000);
    search_fold(case_name, n, t, &h, big, bigcap, 0, 950000, 4, 1000000);  // just misses the line ...
    search_fold(case_name, n, t, &h, big, bigcap, 6, 0, 6, 99);  // ... and so does this
    u64 c = (u64)rtree_nearest(t, (i32)(W - 1), (i32)(W - 1), 3, near);
    fold(&h, c);
    for (u64 i = 0; i < c; i++) fold(&h, (u64)(u32)near[i]);
    c = (u64)rtree_nearest(t, 777790, 333350, 2, near);
    fold(&h, c);
    for (u64 i = 0; i < c; i++) fold(&h, (u64)(u32)near[i]);

    // Removal: only an entry with exactly that rectangle and id goes.
    fold(&h, rtree_remove(t, 0, 0, 0, 0, 3) ? 1 : 0);     // wrong id
    fold(&h, rtree_remove(t, 0, 0, 0, 1, 1) ? 1 : 0);     // wrong rectangle
    fold(&h, rtree_remove(t, 0, 0, 0, 0, 1) ? 1 : 0);
    fold(&h, rtree_remove(t, 0, 0, 0, 0, 1) ? 1 : 0);     // already gone
    fold(&h, rtree_remove(t, 777777, 333333, 777800, 333400, 7) ? 1 : 0);
    search_fold(case_name, n, t, &h, big, bigcap, 777777, 333333, 777800, 333400);
    for (u64 e = 1; e < 6; e++) {
        if (e == 4) continue;
        fold(&h, rtree_remove(t, EDGE[e][0], EDGE[e][1], EDGE[e][2], EDGE[e][3], EDGE[e][4]) ? 1 : 0);
    }
    fold(&h, (u64)rtree_len(t));
    check_shape(case_name, n, t);
    if ((u64)rtree_len(t) != len) fail(case_name, n, "len() is wrong after inserting and removing entries");
    got = search_fold(case_name, n, t, &h, buf, bufcap, 0, 0, W - 1, W - 1);
    if (got != len) fail(case_name, n, "a search of the whole domain disagrees with len()");
    if (len == 0) {
        fold(&h, rtree_remove(t, 0, 0, 0, 0, 1) ? 1 : 0);  // remove from an empty tree
        fold(&h, (u64)rtree_nearest(t, 5, 5, 4, near));
    }
    free(buf);
    free(all);
    free(big);
    return h;
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// insert_random: 3 rounds that each insert the n entries, in the order they
//                were generated (spatially random), into an empty tree.
// insert_sorted: 4 rounds of the same with the entries in Z-order of their
//                centres, as data from a spatially sorted source arrives.
// Each round builds a new tree; the previous one is destroyed untimed. Below
// 1,000,000 entries there are fewer rounds (at least 1), to keep the test
// suite fast.
static Result case_insert(const char *name, u64 n, bool sorted) {
    const u64 rounds = sorted ? clamp_u64(n / 250000, 1, 4) : clamp_u64(n / 330000, 1, 3);
    Rects d = rects_new(n);
    gen_entries(&d, 0, n);
    if (sorted) {
        u64 *key = xmalloc(n, sizeof *key);
        for (u64 i = 0; i < n; i++) {
            u64 cx = ((u64)d.x0[i] + (u64)d.x1[i]) / 2, cy = ((u64)d.y0[i] + (u64)d.y1[i]) / 2;
            key[i] = (morton(cx, cy) << 24) | i;  // distinct keys: n < 2^24
        }
        qsort(key, n, sizeof *key, cmp_u64);
        Rects s = rects_new(n);
        for (u64 j = 0; j < n; j++) {
            u64 i = key[j] & 0xFFFFFF;
            s.x0[j] = d.x0[i];
            s.y0[j] = d.y0[i];
            s.x1[j] = d.x1[i];
            s.y1[j] = d.y1[i];
            s.id[j] = d.id[i];
        }
        free(key);
        rects_free(&d);
        d = s;
    }
    u64 acc = 0, ns = 0, h = FOLD_INIT;
    for (u64 round = 0; round < rounds; round++) {
        rtree *t = rtree_new();
        u64 t0 = now_ns();
        for (u64 i = 0; i < n; i++) {
            rtree_insert(t, d.x0[i], d.y0[i], d.x1[i], d.y1[i], d.id[i]);
        }
        ns += now_ns() - t0;
        acc += (u64)rtree_len(t);
        if (round + 1 == rounds) fold(&h, verify_full(name, n, t));
        rtree_free(t);
    }
    rects_free(&d);
    return (Result){rounds * n, ns, acc, h};
}

// All on a tree of the n entries:
// search_small: n windows around points of the data distribution, sized to
//               match about 10 entries each.
// search_large: n / 16 windows sized to match about 1000 entries each.
// search_miss:  2n windows inside the empty holes, which match nothing but
//               overlap the bounding rectangles of nearby nodes.
// point:        n points, each inside a random entry (stabbing queries).
enum { Q_SMALL = 0, Q_LARGE = 1, Q_MISS = 2, Q_POINT = 3 };

static Result case_search(const char *name, u64 n, u8 kind) {
    u64 count = kind == Q_LARGE ? max_u64(1, n / 16) : (kind == Q_MISS ? 2 * n : n);
    Rects d = rects_new(n);
    gen_entries(&d, 0, n);
    rtree *t = rtree_new();
    insert_all(t, &d, n);
    i32 *q = xmalloc(4 * count, sizeof *q);
    i64 s = kind == Q_LARGE ? side_for(1000, n) : side_for(2, n);
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(10 + kind, j);
        if (kind == Q_MISS) {
            make_miss(r, &q[4 * j]);
        } else if (kind == Q_POINT) {
            stab_point(r, &d, n, &q[4 * j]);
        } else {
            make_window(r, s, &q[4 * j]);
        }
    }
    u64 cap = n + 16;
    i32 *out = xmalloc(cap, sizeof *out);
    u32 lo = 0, hi = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        u64 got = (u64)rtree_search(t, q[4 * j], q[4 * j + 1], q[4 * j + 2], q[4 * j + 3], out, cap);
        if (got > cap) fail(name, n, "search() reports more matches than the tree holds");
        take_set(&lo, &hi, j, out, got);
    }
    u64 ns = now_ns() - t0;
    Result res = {count, ns, halves(lo, hi), verify_full(name, n, t)};
    rtree_free(t);
    rects_free(&d);
    free(q);
    free(out);
    return res;
}

// nearest: n / 4 queries for the 8 entries nearest to a point of the data
// distribution, on a tree of the n entries.
static Result case_nearest(const char *name, u64 n) {
    const u64 k = 8;
    u64 count = max_u64(1, n / 4);
    Rects d = rects_new(n);
    gen_entries(&d, 0, n);
    rtree *t = rtree_new();
    insert_all(t, &d, n);
    i32 *px = xmalloc(count, sizeof *px);
    i32 *py = xmalloc(count, sizeof *py);
    for (u64 j = 0; j < count; j++) {
        i64 x, y;
        sample_point(rnd(14, j), &x, &y);
        px[j] = (i32)x;
        py[j] = (i32)y;
    }
    i32 out[8];
    u32 lo = 0, hi = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        u64 c = (u64)rtree_nearest(t, px[j], py[j], k, out);
        take_list(&lo, &hi, j, out, c);
    }
    u64 ns = now_ns() - t0;
    Result res = {count, ns, halves(lo, hi), verify_full(name, n, t)};
    rtree_free(t);
    rects_free(&d);
    free(px);
    free(py);
    return res;
}

// remove: remove all n entries of a tree in random order, which empties it.
// The emptied tree is verified, refilled with a few entries and verified
// again.
static Result case_remove(const char *name, u64 n) {
    Rects d = rects_new(n);
    gen_entries(&d, 0, n);
    u64 *order = xmalloc(n, sizeof *order);
    for (u64 j = 0; j < n; j++) order[j] = j;
    for (u64 j = n - 1; j > 0; j--) {  // a random permutation (Fisher-Yates)
        u64 k = rnd(15, j) % (j + 1);
        u64 tmp = order[j];
        order[j] = order[k];
        order[k] = tmp;
    }
    Rects r = rects_new(n);
    for (u64 j = 0; j < n; j++) {
        u64 i = order[j];
        r.x0[j] = d.x0[i];
        r.y0[j] = d.y0[i];
        r.x1[j] = d.x1[i];
        r.y1[j] = d.y1[i];
        r.id[j] = d.id[i];
    }
    rtree *t = rtree_new();
    insert_all(t, &d, n);
    u32 lo = 0, hi = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        bool ok = rtree_remove(t, r.x0[j], r.y0[j], r.x1[j], r.y1[j], r.id[j]);
        lo += ok ? (u32)j : 1;
        hi += ok ? 1 : 0;
    }
    u64 ns = now_ns() - t0;
    u64 h = FOLD_INIT;
    fold(&h, verify_full(name, n, t));
    u64 again = min_u64(n, 100);  // an emptied tree must be usable again
    insert_all(t, &d, again);
    fold(&h, verify_full(name, n, t));
    rtree_free(t);
    rects_free(&d);
    rects_free(&r);
    free(order);
    return (Result){n, ns, halves(lo, hi), h};
}

// move: n steps of a moving-objects simulation on a tree of n entries: each
// step removes a random entry and inserts it again (same id and size) up to
// 1024 units away from where it was.
static Result case_move(const char *name, u64 n) {
    u64 count = n;
    Rects d = rects_new(n);
    gen_entries(&d, 0, n);
    rtree *t = rtree_new();
    insert_all(t, &d, n);
    Rects cur = rects_copy(&d, n);
    Rects from = rects_new(count), to = rects_new(count);
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(16, j);
        u64 e = r % n;
        i64 w = cur.x1[e] - cur.x0[e], h = cur.y1[e] - cur.y0[e];
        i64 cx = ((i64)cur.x0[e] + cur.x1[e]) / 2 + (i64)((r >> 32) % 2049) - 1024;
        i64 cy = ((i64)cur.y0[e] + cur.y1[e]) / 2 + (i64)((r >> 44) % 2049) - 1024;
        from.x0[j] = cur.x0[e];
        from.y0[j] = cur.y0[e];
        from.x1[j] = cur.x1[e];
        from.y1[j] = cur.y1[e];
        from.id[j] = cur.id[e];
        i32 out[4];
        make_rect(cx, cy, w, h, out);
        to.x0[j] = cur.x0[e] = out[0];
        to.y0[j] = cur.y0[e] = out[1];
        to.x1[j] = cur.x1[e] = out[2];
        to.y1[j] = cur.y1[e] = out[3];
        to.id[j] = cur.id[e];
    }
    u32 lo = 0, hi = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        bool ok = rtree_remove(t, from.x0[j], from.y0[j], from.x1[j], from.y1[j], from.id[j]);
        rtree_insert(t, to.x0[j], to.y0[j], to.x1[j], to.y1[j], to.id[j]);
        lo += ok ? (u32)j : 1;
        hi += ok ? 1 : 0;
    }
    u64 ns = now_ns() - t0;
    Result res = {2 * count, ns, halves(lo, hi), verify_full(name, n, t)};
    rtree_free(t);
    rects_free(&d);
    rects_free(&cur);
    rects_free(&from);
    rects_free(&to);
    return res;
}

enum { OP_SEARCH = 0, OP_POINT = 1, OP_NEAR1 = 2, OP_NEAR8 = 3, OP_INSERT = 4, OP_REMOVE = 5 };

// mixed: a read-heavy stream of 2n operations on a small tree that stays in
// the CPU caches (m = n / 16 entries, the same density of queries): 40%
// small-window searches, 20% point queries, 15% nearest with k = 1, 5%
// nearest with k = 8, 10% inserts of new entries and 10% removals of random
// entries. The driver keeps the indexes of the live entries in an array to
// choose what to remove.
static Result case_mixed(const char *name, u64 n) {
    u64 m = max_u64(1, n / 16);
    u64 count = 2 * n;
    Rects d = rects_new(m + count);  // entries m .. m + count - 1 are inserted by the stream
    gen_entries(&d, 0, m + count);
    u8 *op = xmalloc(count, sizeof *op);
    i32 *q = calloc(5 * count, sizeof *q);
    if (!q) abort();
    u64 *live = xmalloc(m + count, sizeof *live);
    for (u64 i = 0; i < m; i++) live[i] = i;
    u64 nlive = m, added = m;
    i64 s = side_for(2, m);
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(17, j);
        u64 p = r % 100;
        i32 *x = &q[5 * j];
        if (p < 40) {
            op[j] = OP_SEARCH;
            make_window(r >> 8, s, x);
        } else if (p < 60) {
            op[j] = OP_POINT;
            stab_point(r >> 8, &d, m, x);
        } else if (p < 80) {
            i64 px, py;
            sample_point(r >> 8, &px, &py);
            op[j] = p < 75 ? OP_NEAR1 : OP_NEAR8;
            x[0] = x[2] = (i32)px;
            x[1] = x[3] = (i32)py;
        } else if (p < 90 || nlive == 0) {
            op[j] = OP_INSERT;
            u64 e = added++;
            x[0] = d.x0[e];
            x[1] = d.y0[e];
            x[2] = d.x1[e];
            x[3] = d.y1[e];
            x[4] = d.id[e];
            live[nlive++] = e;
        } else {
            op[j] = OP_REMOVE;
            u64 at = (r >> 8) % nlive;
            u64 e = live[at];
            x[0] = d.x0[e];
            x[1] = d.y0[e];
            x[2] = d.x1[e];
            x[3] = d.y1[e];
            x[4] = d.id[e];
            live[at] = live[--nlive];
        }
    }
    rtree *t = rtree_new();
    insert_all(t, &d, m);
    u64 cap = m + count + 16;
    i32 *out = xmalloc(cap, sizeof *out);
    u32 lo = 0, hi = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        const i32 *x = &q[5 * j];
        switch (op[j]) {
            case OP_SEARCH:
            case OP_POINT: {
                u64 got = (u64)rtree_search(t, x[0], x[1], x[2], x[3], out, cap);
                if (got > cap) fail(name, n, "search() reports more matches than the tree holds");
                take_set(&lo, &hi, j, out, got);
                break;
            }
            case OP_NEAR1:
            case OP_NEAR8: {
                u64 c = (u64)rtree_nearest(t, x[0], x[1], op[j] == OP_NEAR1 ? 1 : 8, out);
                take_list(&lo, &hi, j, out, c);
                break;
            }
            case OP_INSERT:
                rtree_insert(t, x[0], x[1], x[2], x[3], x[4]);
                break;
            default: {
                bool ok = rtree_remove(t, x[0], x[1], x[2], x[3], x[4]);
                lo += ok ? (u32)j : 1;
            }
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {count, ns, halves(lo, hi), verify_full(name, n, t)};
    rtree_free(t);
    rects_free(&d);
    free(op);
    free(q);
    free(live);
    free(out);
    return res;
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "insert_random", "insert_sorted", "search_small", "search_large", "search_miss",
    "point",         "nearest",       "remove",       "move",         "mixed",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "insert_random")) return case_insert(name, n, false);
    if (!strcmp(name, "insert_sorted")) return case_insert(name, n, true);
    if (!strcmp(name, "search_small")) return case_search(name, n, Q_SMALL);
    if (!strcmp(name, "search_large")) return case_search(name, n, Q_LARGE);
    if (!strcmp(name, "search_miss")) return case_search(name, n, Q_MISS);
    if (!strcmp(name, "point")) return case_search(name, n, Q_POINT);
    if (!strcmp(name, "nearest")) return case_nearest(name, n);
    if (!strcmp(name, "remove")) return case_remove(name, n);
    if (!strcmp(name, "move")) return case_move(name, n);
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
