// Radix tree benchmark driver (C). This is a port of lang/cpp/driver.cpp,
// the canonical driver; it must produce identical "checksum" and "verify"
// values for a correct radix tree. Keep it in step with that file case by
// case.
//
// usage: driver <case|all> <n> <reps> <warmup>
//
// For each repetition of each case, prints one JSON line:
//   {"case":"get_hit","n":1000,"rep":0,"warmup":true,"ops":1000,
//    "ns":12345,"checksum":"...","verify":"..."}
//
// Each repetition has three parts:
//   setup   (untimed)  build the workload keys and arrays and, if needed,
//                      the tree
//   timed   (timed)    a tight loop of tree operations; results are combined
//                      into "checksum" (wrapping u64 arithmetic). A few cases
//                      run it in several rounds and add the times up; the
//                      work between rounds is untimed
//   verify  (untimed)  inspect the tree; results are hashed into "verify"
//
// The timed loops only read precomputed arrays and combine what the tree
// returns; they never compute a workload value from a returned value.
//
// Keys are byte strings. All the keys of a workload live in one contiguous
// byte buffer with an array of offsets (KeyList), built in setup; the tree
// receives each key as a pointer into that buffer and a length, and must
// copy whatever it keeps.
//
// Where the C++ driver dereferences an optional it knows to be present, this
// port reads the outputs of the call; they are preset to 0.

#define _POSIX_C_SOURCE 199309L  // clock_gettime / CLOCK_MONOTONIC under -std=c17

#include "radix.h"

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

// The value first stored for workload key i (any i64, also negative).
static inline i64 val_at(u64 i) { return (i64)mix64(i ^ 0x5DEECE66DULL); }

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

// A growable byte buffer (std::vector<u8>).
typedef struct {
    u8 *p;
    size_t len, cap;
} Bytes;

static void bytes_reserve(Bytes *b, size_t need) {
    if (need <= b->cap) return;
    size_t cap = b->cap ? b->cap : 64;
    while (cap < need) cap *= 2;
    b->p = realloc(b->p, cap);
    if (!b->p) abort();
    b->cap = cap;
}

static void bytes_push(Bytes *b, u8 x) {
    bytes_reserve(b, b->len + 1);
    b->p[b->len++] = x;
}

static void bytes_append(Bytes *b, const u8 *s, size_t len) {
    bytes_reserve(b, b->len + len);
    if (len) memcpy(b->p + b->len, s, len);
    b->len += len;
}

static void bytes_free(Bytes *b) {
    free(b->p);
    b->p = NULL;
    b->len = b->cap = 0;
}

// ------------------------------------------------------------ workload keys
//
// Workload key i (any u64 i) is a path of '/'-separated segments with an
// optional decimal tail, built from the digits of i:
//
//   d0 = i % 16, r = i / 16       d0 picks the first segment
//   m  = d0 % 4                   number of further segments (0 to 3)
//   bin = d0 == 3 || d0 == 14     binary keys (2 of the 16 groups)
//   key = SEG[bin][0][d0]
//   for level = 1 .. m:  key += '/' + SEG[bin][level][r % 32];  r /= 32
//   if r > 0:            key += '/' + decimal(r)
//
// decimal(r) is r in ASCII decimal digits, most significant first, with no
// leading zeros. SEG[bin][level][d] (level 0: d < 16; levels 1-3: d < 32) is
// a segment of 2 to 8 bytes made by make_segments() below: its first two
// "letters" are d >> 3 and d & 7, the rest are pseudo-random letters 0..25;
// text segments write letter x as the byte 'a' + x, binary segments as x / 2
// for even x and 255 - x / 2 for odd x (bytes 0x00-0x0C and 0xF3-0xFF).
//
// So keys share long prefixes at several depths (the same 16 first segments,
// the same 32 segments at each further level), vary from 2 to about 40
// bytes, and many are proper prefixes of others: the key with r == 0 ends
// where the keys of the same path with a tail begin, and the tail "/12" is a
// prefix of "/123". One key in eight is binary and starts with 0x00 or 0xFF.
//
// Distinct i give distinct keys: segments contain neither '/' nor digits,
// the two letters at the start of a segment identify its d, d0 fixes m and
// bin, and the tail (if any) gives r.
//
// No workload key contains '.', '~' or '!', and no tail is "0"; the driver
// uses this to make keys that are certainly absent.

static u8 SEG[2][4][32][8];
static size_t SEG_LEN[2][4][32];

static void make_segments(void) {
    for (u64 bin = 0; bin < 2; bin++) {
        for (u64 level = 0; level < 4; level++) {
            u64 count = level == 0 ? 16 : 32;
            for (u64 d = 0; d < count; d++) {
                u64 r = rnd(100 + level, d);
                u64 len = 2 + r % 7;
                for (u64 k = 0; k < len; k++) {
                    u64 x = k == 0 ? d >> 3 : k == 1 ? d & 7 : (r >> (5 * k + 3)) % 26;
                    u8 b;
                    if (bin == 1) {
                        b = (u8)(x % 2 == 0 ? x / 2 : 255 - x / 2);
                    } else {
                        b = (u8)('a' + x);
                    }
                    SEG[bin][level][d][k] = b;
                }
                SEG_LEN[bin][level][d] = (size_t)len;
            }
        }
    }
}

static void append_seg(Bytes *out, u64 bin, u64 level, u64 d) {
    bytes_append(out, SEG[bin][level][d], SEG_LEN[bin][level][d]);
}

// Append v in decimal (no leading zeros; "0" for 0).
static void append_decimal(Bytes *out, u64 v) {
    u8 digits[20];
    u64 c = 0;
    do {
        digits[c++] = (u8)('0' + v % 10);
        v /= 10;
    } while (v > 0);
    while (c > 0) bytes_push(out, digits[--c]);
}

// Append workload key i.
static void append_key(Bytes *out, u64 i) {
    u64 d0 = i % 16;
    u64 r = i / 16;
    u64 m = d0 % 4;
    u64 bin = (d0 == 3 || d0 == 14) ? 1 : 0;
    append_seg(out, bin, 0, d0);
    for (u64 level = 1; level <= m; level++) {
        bytes_push(out, '/');
        append_seg(out, bin, level, r % 32);
        r /= 32;
    }
    if (r > 0) {
        bytes_push(out, '/');
        append_decimal(out, r);
    }
}

// Many keys in one contiguous buffer: key j is bytes[off[j] .. off[j + 1]).
// Append a key's bytes to `bytes`, then call kl_close().
typedef struct {
    Bytes bytes;
    u64 *off;
    size_t noff, capoff;
} KeyList;

static KeyList kl_new(void) {
    KeyList kl = {{NULL, 0, 0}, NULL, 1, 64};
    kl.off = xmalloc(kl.capoff, sizeof *kl.off);
    kl.off[0] = 0;
    return kl;
}

static void kl_close(KeyList *kl) {
    if (kl->noff == kl->capoff) {
        kl->capoff *= 2;
        kl->off = realloc(kl->off, kl->capoff * sizeof *kl->off);
        if (!kl->off) abort();
    }
    kl->off[kl->noff++] = kl->bytes.len;
}

static inline u64 kl_count(const KeyList *kl) { return kl->noff - 1; }
static inline u64 kl_last_off(const KeyList *kl) { return kl->off[kl->noff - 1]; }
// Length of the key being built.
static inline u64 kl_last_len(const KeyList *kl) { return kl->bytes.len - kl_last_off(kl); }
static inline const u8 *kp(const KeyList *kl, u64 j) { return kl->bytes.p + kl->off[j]; }
static inline size_t kn(const KeyList *kl, u64 j) { return (size_t)(kl->off[j + 1] - kl->off[j]); }

static void kl_free(KeyList *kl) {
    bytes_free(&kl->bytes);
    free(kl->off);
}

// Workload keys 0 .. count-1.
static KeyList workload_keys(u64 count) {
    KeyList kl = kl_new();
    for (u64 i = 0; i < count; i++) {
        append_key(&kl.bytes, i);
        kl_close(&kl);
    }
    return kl;
}

// Insert keys[i] with val_at(i) for every i, in index order (untimed setup).
static void fill(radix *t, const KeyList *keys) {
    for (u64 i = 0; i < kl_count(keys); i++) {
        radix_insert(t, kp(keys, i), kn(keys, i), val_at(i));
    }
}

// A pseudo-random permutation of 0 .. n-1 (Fisher-Yates driven by `salt`).
// Caller frees.
static u64 *permutation(u64 n, u64 salt) {
    u64 *p = xmalloc(n, sizeof *p);
    for (u64 i = 0; i < n; i++) p[i] = i;
    for (u64 i = n; i > 1; i--) {
        u64 j = rnd(salt, i) % i;
        u64 t = p[i - 1];
        p[i - 1] = p[j];
        p[j] = t;
    }
    return p;
}

// --------------------------------------------------------------- checking

#define S(lit) (const u8 *)(lit), strlen(lit)

// node_count() and height() must be possible for a compressed trie of len
// keys: it has the root plus at most 2 * len - 1 further nodes, at least one
// node per key, and every edge consumes at least one byte of a key of at
// most 255 bytes, and at least one key below each step.
static void check_shape(const char *case_name, u64 n, u64 len, u64 nodes, u64 height) {
    u64 lo = max_u64(1, len);
    u64 hi = max_u64(1, 2 * len);
    if (nodes < lo || nodes > hi) {
        fail(case_name, n,
             "node_count() = %llu is impossible for a compressed trie of %llu keys (it must lie "
             "between %llu and %llu)",
             (unsigned long long)nodes, (unsigned long long)len, (unsigned long long)lo,
             (unsigned long long)hi);
    }
    if (height > len || height > 255) {
        fail(case_name, n,
             "height() = %llu is impossible for a compressed trie of %llu keys of at most 255 bytes",
             (unsigned long long)height, (unsigned long long)len);
    }
}

static void expect(const char *case_name, u64 n, bool ok, const char *what) {
    if (!ok) fail(case_name, n, "small tree: %s", what);
}

static void expect_shape(const char *case_name, u64 n, radix *s, u64 len, u64 nodes, u64 height,
                         const char *after) {
    u64 l = (u64)radix_len(s), nc = (u64)radix_node_count(s), ht = (u64)radix_height(s);
    if (l != len) {
        fail(case_name, n, "small tree: len() = %llu, expected %llu after %s", (unsigned long long)l,
             (unsigned long long)len, after);
    }
    if (nc != nodes) {
        fail(case_name, n, "small tree: node_count() = %llu, expected %llu after %s",
             (unsigned long long)nc, (unsigned long long)nodes, after);
    }
    if (ht != height) {
        fail(case_name, n, "small tree: height() = %llu, expected %llu after %s",
             (unsigned long long)ht, (unsigned long long)height, after);
    }
}

static const char *const WORDS[7] = {"romane", "romanus", "romulus", "rubens",
                                     "ruber",  "rubicon", "rubicundus"};

// A small tree with known shape, built and taken apart again: checks
// node_count() and height() exactly against the definition in the
// specification, including the splits and merges.
static u64 check_small_tree(const char *case_name, u64 n) {
    u64 h = FOLD_INIT;
    radix *s = radix_new();
    i64 out[16];
    i64 gv = 0;
    size_t ml = 0;
    i64 mv = 0;
    bool mt;
    expect_shape(case_name, n, s, 0, 1, 0, "new()");
    expect(case_name, n, !radix_get(s, NULL, 0, &gv), "get(\"\") on an empty tree found a value");
    expect(case_name, n, radix_prefix_count(s, NULL, 0) == 0, "prefix_count(\"\") on an empty tree");
    expect(case_name, n, radix_prefix_values(s, NULL, 0, out, 16) == 0,
           "prefix_values(\"\") on an empty tree");
    expect(case_name, n, !radix_longest_prefix(s, S("rom"), &ml, &mv),
           "longest_prefix on an empty tree found a key");
    expect(case_name, n, !radix_remove(s, S("rom")), "remove on an empty tree");

    for (u64 j = 0; j < 7; j++) {
        if (!radix_insert(s, S(WORDS[j]), (i64)j + 1)) {
            fail(case_name, n, "small tree: insert(\"%s\") of a new key returned false", WORDS[j]);
        }
    }
    // root, r, rom, roman, romane, romanus, romulus, rub, rube, rubens,
    // ruber, rubic, rubicon, rubicundus
    expect_shape(case_name, n, s, 7, 14, 4, "inserting romane romanus romulus rubens ruber rubicon rubicundus");
    radix_insert(s, S("rom"), 10);  // a key at an existing branching node
    expect_shape(case_name, n, s, 8, 14, 4, "inserting rom");
    radix_insert(s, S("ro"), 11);  // splits the edge r -> rom
    expect_shape(case_name, n, s, 9, 15, 5, "inserting ro");
    expect(case_name, n, !radix_insert(s, S("ro"), 12), "insert(\"ro\") of a present key returned true");

    ml = 0, mv = 0;
    mt = radix_longest_prefix(s, S("romanesque"), &ml, &mv);
    expect(case_name, n, mt && ml == 6 && mv == 1,
           "longest_prefix(\"romanesque\") should be romane (length 6, value 1)");
    ml = 0, mv = 0;
    mt = radix_longest_prefix(s, S("romb"), &ml, &mv);
    expect(case_name, n, mt && ml == 3 && mv == 10,
           "longest_prefix(\"romb\") should be rom (length 3, value 10)");
    ml = 0, mv = 0;
    mt = radix_longest_prefix(s, S("r"), &ml, &mv);
    expect(case_name, n, !mt, "longest_prefix(\"r\") should be absent");
    expect(case_name, n, radix_prefix_count(s, S("rom")) == 4, "prefix_count(\"rom\") != 4");
    expect(case_name, n, radix_prefix_count(s, S("ru")) == 4, "prefix_count(\"ru\") != 4");
    expect(case_name, n, radix_prefix_count(s, S("rubi")) == 2, "prefix_count(\"rubi\") != 2");
    expect(case_name, n, radix_prefix_count(s, S("romanes")) == 0, "prefix_count(\"romanes\") != 0");
    expect(case_name, n, radix_prefix_count(s, NULL, 0) == 9, "prefix_count(\"\") != 9");
    u64 c = (u64)radix_prefix_values(s, S("r"), out, 16);
    expect(case_name, n, c == 9, "prefix_values(\"r\", limit 16) did not return 9 values");
    // ro rom romane romanus romulus rubens ruber rubicon rubicundus
    const i64 order[9] = {12, 10, 1, 2, 3, 4, 5, 6, 7};
    for (u64 x = 0; x < 9; x++) {
        expect(case_name, n, out[x] == order[x],
               "prefix_values(\"r\") did not return the values in key order");
    }
    c = (u64)radix_prefix_values(s, S("rub"), out, 3);
    expect(case_name, n, c == 3 && out[0] == 4 && out[1] == 5 && out[2] == 6,
           "prefix_values(\"rub\", limit 3) should be the values of rubens ruber rubicon");
    expect(case_name, n, radix_prefix_values(s, S("rub"), out, 0) == 0,
           "prefix_values with limit 0 returned values");

    expect(case_name, n, radix_remove(s, S("romulus")), "remove(\"romulus\") returned false");
    expect_shape(case_name, n, s, 8, 14, 5, "removing romulus");
    radix_remove(s, S("rom"));  // rom is left with one child: merged
    expect_shape(case_name, n, s, 7, 13, 4, "removing rom");
    radix_remove(s, S("ro"));  // ro is left with one child: merged
    expect_shape(case_name, n, s, 6, 12, 4, "removing ro");
    radix_remove(s, S("ruber"));
    expect_shape(case_name, n, s, 5, 10, 4, "removing ruber");
    radix_remove(s, S("romane"));
    expect_shape(case_name, n, s, 4, 8, 4, "removing romane");
    radix_remove(s, S("romanus"));  // r is left with one child: merged
    expect_shape(case_name, n, s, 3, 6, 3, "removing romanus");
    expect(case_name, n, !radix_remove(s, S("romanus")),
           "remove(\"romanus\") of an absent key returned true");
    expect(case_name, n, !radix_remove(s, S("rub")),
           "remove(\"rub\") of a key that is only a branching point returned true");
    radix_remove(s, S("rubens"));
    expect_shape(case_name, n, s, 2, 4, 2, "removing rubens");
    radix_remove(s, S("rubicon"));
    expect_shape(case_name, n, s, 1, 2, 1, "removing rubicon");
    ml = 0, mv = 0;
    mt = radix_longest_prefix(s, S("rubicundusx"), &ml, &mv);
    expect(case_name, n, mt && ml == 10 && mv == 7,
           "longest_prefix(\"rubicundusx\") should be rubicundus (length 10, value 7)");
    radix_remove(s, S("rubicundus"));
    expect_shape(case_name, n, s, 0, 1, 0, "removing every key");

    // The empty key lives at the root.
    expect(case_name, n, radix_insert(s, NULL, 0, I64_MIN), "insert(\"\") of a new key returned false");
    expect_shape(case_name, n, s, 1, 1, 0, "inserting the empty key into an empty tree");
    radix_insert(s, S("a"), I64_MAX);
    expect_shape(case_name, n, s, 2, 2, 1, "inserting \"\" and \"a\"");
    ml = 0, mv = 0;
    mt = radix_longest_prefix(s, S("b"), &ml, &mv);
    expect(case_name, n, mt && ml == 0 && mv == I64_MIN, "longest_prefix(\"b\") should be the empty key");
    radix_remove(s, NULL, 0);
    expect_shape(case_name, n, s, 1, 2, 1, "removing the empty key from {\"\", \"a\"}");
    gv = 0;
    bool found = radix_get(s, S("a"), &gv);
    expect(case_name, n, found && gv == I64_MAX, "get(\"a\") lost its value");
    fold(&h, (u64)radix_len(s));
    radix_free(s);
    return h;
}

// Keys inserted during verification. None of them is a workload key.
#define NSPECIAL 8
static void special_keys(Bytes ks[NSPECIAL]) {
    memset(ks, 0, NSPECIAL * sizeof *ks);
    bytes_push(&ks[0], 0x00);
    bytes_push(&ks[1], 0xFF);
    for (u64 x = 0; x < 64; x++) bytes_push(&ks[2], 0x00);
    for (u64 x = 0; x < 255; x++) bytes_push(&ks[3], 0x00);
    for (u64 x = 0; x < 255; x++) bytes_push(&ks[4], 0xFF);
    for (u64 x = 0; x < 32; x++) bytes_push(&ks[5], x % 2 == 0 ? 0x00 : 0xFF);
    append_key(&ks[6], 0);  // a workload key extended by a 0x00 byte
    bytes_push(&ks[6], 0x00);
    append_key(&ks[7], 0);  // the first byte of a workload key alone
    ks[7].len = 1;
}

static const i64 SPECIAL_VALS[NSPECIAL] = {I64_MIN, I64_MAX, -1, 0, 1, I64_MIN + 1, 42, -42};

// Look up the longest stored prefix of key and fold (present, length, value),
// as the C++ driver does with std::optional<Match>.
static void fold_match(u64 *h, const radix *t, const u8 *key, size_t len) {
    size_t ml = 0;
    i64 mv = 0;
    bool mt = radix_longest_prefix(t, key, len, &ml, &mv);
    fold(h, mt ? 1 : 0);
    fold(h, mt ? (u64)ml : 0);
    fold(h, mt ? (u64)mv : 0);
}

// Hash the observable state of the tree: its length and shape, every value
// in key order, point lookups and prefix queries; then insert and remove
// special keys (the empty key, long runs of 0x00 and 0xFF bytes, extreme
// values) and check that the shape returns to what it was; check that the
// tree copies its keys; and check a small tree of known shape. The tree is
// left with the keys it had.
static u64 verify_full(const char *case_name, u64 n, radix *t) {
    u64 h = FOLD_INIT;
    u64 len = (u64)radix_len(t);
    fold(&h, len);
    u64 nodes0 = (u64)radix_node_count(t);
    u64 height0 = (u64)radix_height(t);
    check_shape(case_name, n, len, nodes0, height0);
    fold(&h, nodes0);
    fold(&h, height0);

    // Every value, in key order.
    i64 *all = xmalloc(len + 1, sizeof *all);
    u64 c = (u64)radix_prefix_values(t, NULL, 0, all, len + 1);
    if (c != len) {
        fail(case_name, n, "prefix_values(\"\") returned %llu values but len() = %llu",
             (unsigned long long)c, (unsigned long long)len);
    }
    for (u64 x = 0; x < c; x++) fold(&h, (u64)all[x]);
    free(all);
    u64 pc = (u64)radix_prefix_count(t, NULL, 0);
    if (pc != len) {
        fail(case_name, n, "prefix_count(\"\") = %llu but len() = %llu", (unsigned long long)pc,
             (unsigned long long)len);
    }

    // Point lookups and prefix queries around workload keys.
    i64 *out = xmalloc(4097, sizeof *out);
    Bytes k = {0}, q = {0};
    for (u64 j = 0; j < 64; j++) {
        k.len = 0;
        append_key(&k, rnd(101, j) % (2 * n));
        i64 v = 0;
        bool found = radix_get(t, k.p, k.len, &v);
        fold(&h, found ? 1 : 0);
        fold(&h, found ? (u64)v : 0);

        q.len = 0;
        bytes_append(&q, k.p, k.len);
        bytes_push(&q, '/');
        append_decimal(&q, rnd(102, j) % 1000);
        fold_match(&h, t, q.p, q.len);

        size_t plen = (size_t)(rnd(103, j) % (k.len + 1));  // k cut to plen bytes
        u64 cnt = (u64)radix_prefix_count(t, k.p, plen);
        fold(&h, cnt);
        u64 got = (u64)radix_prefix_values(t, k.p, plen, out, 16);
        if (got != min_u64(cnt, 16)) {
            fail(case_name, n,
                 "prefix_values with limit 16 returned %llu values for a prefix with prefix_count() = %llu",
                 (unsigned long long)got, (unsigned long long)cnt);
        }
        for (u64 x = 0; x < got; x++) fold(&h, (u64)out[x]);
        if (cnt < 4096) {
            got = (u64)radix_prefix_values(t, k.p, plen, out, 4097);
            if (got != cnt) {
                fail(case_name, n,
                     "prefix_values returned %llu values for a prefix with prefix_count() = %llu",
                     (unsigned long long)got, (unsigned long long)cnt);
            }
            for (u64 x = 0; x < got; x++) fold(&h, (u64)out[x]);
        }
    }

    // The empty key.
    i64 v = 0;
    bool found = radix_get(t, NULL, 0, &v);
    fold(&h, found ? 1 : 0);
    fold(&h, radix_insert(t, NULL, 0, I64_MIN) ? 1 : 0);
    fold(&h, radix_insert(t, NULL, 0, I64_MAX) ? 1 : 0);  // replaces the value
    v = 0;
    found = radix_get(t, NULL, 0, &v);
    fold(&h, found ? (u64)v : 0);
    Bytes probe = {0};
    append_key(&probe, n);
    bytes_push(&probe, '~');
    fold_match(&h, t, probe.p, probe.len);  // at least the empty key
    fold_match(&h, t, NULL, 0);
    fold(&h, (u64)radix_prefix_count(t, NULL, 0));
    fold(&h, (u64)radix_len(t));
    fold(&h, radix_remove(t, NULL, 0) ? 1 : 0);
    fold(&h, radix_remove(t, NULL, 0) ? 1 : 0);  // already removed
    found = radix_get(t, NULL, 0, &v);
    fold(&h, found ? 1 : 0);

    // Special keys: runs of 0x00 and 0xFF up to the longest key, keys that
    // are prefixes of each other, a key that extends a workload key and a
    // one-byte key that splits an edge near the root.
    Bytes sk[NSPECIAL];
    special_keys(sk);
    for (u64 j = 0; j < NSPECIAL; j++) fold(&h, radix_insert(t, sk[j].p, sk[j].len, SPECIAL_VALS[j]) ? 1 : 0);
    u64 len1 = (u64)radix_len(t);
    u64 nodes1 = (u64)radix_node_count(t);
    u64 height1 = (u64)radix_height(t);
    check_shape(case_name, n, len1, nodes1, height1);
    fold(&h, len1);
    fold(&h, nodes1);
    fold(&h, height1);
    for (u64 j = 0; j < NSPECIAL; j++) {
        v = 0;
        found = radix_get(t, sk[j].p, sk[j].len, &v);
        fold(&h, found ? 1 : 0);
        fold(&h, found ? (u64)v : 0);
    }
    u8 zeros[255], ones[255];
    memset(zeros, 0x00, sizeof zeros);
    memset(ones, 0xFF, sizeof ones);
    fold_match(&h, t, zeros, 255);
    fold_match(&h, t, zeros, 200);
    fold_match(&h, t, ones, 254);
    const u8 zf[2] = {0x00, 0x01};
    fold_match(&h, t, zf, 2);
    fold(&h, (u64)radix_prefix_count(t, zeros, 1));
    fold(&h, (u64)radix_prefix_count(t, ones, 1));
    fold(&h, (u64)radix_prefix_count(t, zeros, 64));
    fold(&h, (u64)radix_prefix_count(t, zeros, 65));
    c = (u64)radix_prefix_values(t, zeros, 1, out, 8);
    fold(&h, c);
    for (u64 x = 0; x < c; x++) fold(&h, (u64)out[x]);
    c = (u64)radix_prefix_values(t, ones, 1, out, 8);
    fold(&h, c);
    for (u64 x = 0; x < c; x++) fold(&h, (u64)out[x]);
    for (u64 j = 0; j < NSPECIAL; j++) fold(&h, radix_insert(t, sk[j].p, sk[j].len, (i64)j) ? 1 : 0);
    for (u64 j = 0; j < NSPECIAL; j++) fold(&h, radix_remove(t, sk[j].p, sk[j].len) ? 1 : 0);
    for (u64 j = 0; j < NSPECIAL; j++) fold(&h, radix_remove(t, sk[j].p, sk[j].len) ? 1 : 0);
    u64 len2 = (u64)radix_len(t);
    u64 nodes2 = (u64)radix_node_count(t);
    u64 height2 = (u64)radix_height(t);
    if (len2 != len || nodes2 != nodes0 || height2 != height0) {
        fail(case_name, n,
             "after inserting and removing again some keys, len() = %llu, node_count() = %llu, "
             "height() = %llu, but they were %llu, %llu, %llu before (removal must merge nodes back)",
             (unsigned long long)len2, (unsigned long long)nodes2, (unsigned long long)height2,
             (unsigned long long)len, (unsigned long long)nodes0, (unsigned long long)height0);
    }

    // The tree must copy the keys it keeps: the caller's buffer is reused.
    Bytes buf = {0};
    append_key(&buf, 1);
    bytes_push(&buf, '!');
    Bytes same = {0};
    bytes_append(&same, buf.p, buf.len);
    fold(&h, radix_insert(t, buf.p, buf.len, 77) ? 1 : 0);
    memset(buf.p, 'x', buf.len);
    v = 0;
    found = radix_get(t, same.p, same.len, &v);
    if (!found || v != 77) fail(case_name, n, "the tree does not keep its own copy of a key");
    fold(&h, radix_remove(t, same.p, same.len) ? 1 : 0);

    for (u64 j = 0; j < NSPECIAL; j++) bytes_free(&sk[j]);
    bytes_free(&k);
    bytes_free(&q);
    bytes_free(&probe);
    bytes_free(&buf);
    bytes_free(&same);
    free(out);

    fold(&h, check_small_tree(case_name, n));
    return h;
}

typedef struct {
    u64 ops, ns, checksum, verify;
} Result;

// ------------------------------------------------------------------ cases

// insert: n inserts of the workload keys in random order into an empty tree,
// which splits edges as it grows.
static Result case_insert(const char *name, u64 n) {
    KeyList keys = workload_keys(n);
    u64 *order = permutation(n, 1);
    i64 *vals = xmalloc(n, sizeof *vals);
    for (u64 j = 0; j < n; j++) vals[j] = val_at(order[j]);
    radix *t = radix_new();
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        acc += radix_insert(t, kp(&keys, order[j]), kn(&keys, order[j]), vals[j]) ? 1 : 0;
    }
    u64 ns = now_ns() - t0;
    Result res = {n, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    free(order);
    free(vals);
    return res;
}

// get_hit: n lookups of present keys, in random order.
static Result case_get_hit(const char *name, u64 n) {
    KeyList keys = workload_keys(n);
    radix *t = radix_new();
    fill(t, &keys);
    u64 *q = xmalloc(n, sizeof *q);
    for (u64 j = 0; j < n; j++) q[j] = rnd(3, j) % n;
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        i64 v;
        if (radix_get(t, kp(&keys, q[j]), kn(&keys, q[j]), &v)) acc += (u64)v + 1;
    }
    u64 ns = now_ns() - t0;
    Result res = {n, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    free(q);
    return res;
}

// get_miss: n lookups of absent keys that share long prefixes with present
// ones, on a tree of n keys. For query j, with r = rnd(4, j) and i = r % n:
//   (r >> 32) % 3 == 0: key i followed by "/0" (extends a present key)
//   (r >> 32) % 3 == 1: key i with its last byte replaced by '.'
//   (r >> 32) % 3 == 2: key n + i (the same path as key i, another tail)
static Result case_get_miss(const char *name, u64 n) {
    KeyList keys = workload_keys(n);
    radix *t = radix_new();
    fill(t, &keys);
    KeyList q = kl_new();
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(4, j);
        u64 i = r % n;
        u64 kind = (r >> 32) % 3;
        if (kind == 0) {
            append_key(&q.bytes, i);
            bytes_push(&q.bytes, '/');
            bytes_push(&q.bytes, '0');
        } else if (kind == 1) {
            append_key(&q.bytes, i);
            q.bytes.p[q.bytes.len - 1] = '.';
        } else {
            append_key(&q.bytes, n + i);
        }
        kl_close(&q);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        i64 v;
        if (radix_get(t, kp(&q, j), kn(&q, j), &v)) acc += (u64)v + 1;
    }
    u64 ns = now_ns() - t0;
    Result res = {n, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    kl_free(&q);
    return res;
}

// longest_prefix: n longest-prefix queries on a tree of n keys.
// Query j, with r = rnd(5, j), is workload key r % (2n) (present or absent)
// followed by, depending on (r >> 40) % 4: nothing; three more digits
// (100 + (r >> 48) % 900); '/' and two digits (10 + (r >> 48) % 90); or the
// bytes 0x00 0xFF.
static Result case_longest_prefix(const char *name, u64 n) {
    KeyList keys = workload_keys(n);
    radix *t = radix_new();
    fill(t, &keys);
    KeyList q = kl_new();
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(5, j);
        append_key(&q.bytes, r % (2 * n));
        u64 ext = (r >> 40) % 4;
        if (ext == 1) {
            append_decimal(&q.bytes, 100 + (r >> 48) % 900);
        } else if (ext == 2) {
            bytes_push(&q.bytes, '/');
            append_decimal(&q.bytes, 10 + (r >> 48) % 90);
        } else if (ext == 3) {
            bytes_push(&q.bytes, 0x00);
            bytes_push(&q.bytes, 0xFF);
        }
        kl_close(&q);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        size_t ml;
        i64 mv;
        if (radix_longest_prefix(t, kp(&q, j), kn(&q, j), &ml, &mv)) {
            acc += (u64)mv + ((u64)ml << 40);
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {n, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    kl_free(&q);
    return res;
}

// prefix_count: 4 passes of n counts on a tree of n keys. Prefix j, with
// r = rnd(6, j), is workload key r % n cut to (r >> 32) % (len + 1) bytes,
// so answers range from 1 key to the whole tree.
static Result case_prefix_count(const char *name, u64 n) {
    const u64 passes = 4;
    KeyList keys = workload_keys(n);
    radix *t = radix_new();
    fill(t, &keys);
    KeyList q = kl_new();
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(6, j);
        append_key(&q.bytes, r % n);
        u64 len = kl_last_len(&q);
        q.bytes.len = (size_t)(kl_last_off(&q) + (r >> 32) % (len + 1));
        kl_close(&q);
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            acc += (u64)radix_prefix_count(t, kp(&q, j), kn(&q, j));
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {passes * n, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    kl_free(&q);
    return res;
}

// autocomplete: 2 passes of n prefix_values queries with limit 8 on a tree of
// n keys (the first 8 completions of a typed prefix). Prefix j, with
// r = rnd(7, j), is workload key r % n cut to 1 + (r >> 32) % len bytes.
static Result case_autocomplete(const char *name, u64 n) {
    const u64 passes = 2, limit = 8;
    KeyList keys = workload_keys(n);
    radix *t = radix_new();
    fill(t, &keys);
    KeyList q = kl_new();
    for (u64 j = 0; j < n; j++) {
        u64 r = rnd(7, j);
        append_key(&q.bytes, r % n);
        u64 len = kl_last_len(&q);
        q.bytes.len = (size_t)(kl_last_off(&q) + 1 + (r >> 32) % len);
        kl_close(&q);
    }
    i64 out[8];
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < n; j++) {
            u64 c = (u64)radix_prefix_values(t, kp(&q, j), kn(&q, j), out, limit);
            acc += c;
            for (u64 x = 0; x < c; x++) acc += (u64)out[x] ^ x;
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {passes * n, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    kl_free(&q);
    return res;
}

// scan: 8 passes that read every value of large subtrees in key order with
// prefix_values (no limit): the whole tree (prefix ""), each of the 16
// subtrees of a first segment, and each of the 384 subtrees of a first and
// second segment. A pass makes 401 calls and reads about 2.75n values.
static Result case_scan(const char *name, u64 n) {
    const u64 passes = 8;
    KeyList keys = workload_keys(n);
    radix *t = radix_new();
    fill(t, &keys);
    KeyList q = kl_new();
    kl_close(&q);  // the empty prefix
    for (u64 d0 = 0; d0 < 16; d0++) {
        u64 bin = (d0 == 3 || d0 == 14) ? 1 : 0;
        append_seg(&q.bytes, bin, 0, d0);
        kl_close(&q);
    }
    for (u64 d0 = 0; d0 < 16; d0++) {
        u64 bin = (d0 == 3 || d0 == 14) ? 1 : 0;
        if (d0 % 4 == 0) continue;  // keys of this group have no second segment
        for (u64 d1 = 0; d1 < 32; d1++) {
            append_seg(&q.bytes, bin, 0, d0);
            bytes_push(&q.bytes, '/');
            append_seg(&q.bytes, bin, 1, d1);
            kl_close(&q);
        }
    }
    u64 count = kl_count(&q);
    i64 *out = xmalloc(n, sizeof *out);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 pass = 0; pass < passes; pass++) {
        for (u64 j = 0; j < count; j++) {
            u64 c = (u64)radix_prefix_values(t, kp(&q, j), kn(&q, j), out, n);
            acc += c;
            for (u64 x = 0; x < c; x++) acc += (u64)out[x] ^ x;
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {passes * count, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    kl_free(&q);
    free(out);
    return res;
}

// remove: n removes that take all n keys out of a tree in random order,
// merging nodes all the way back to an empty tree, which must still be
// usable.
static Result case_remove(const char *name, u64 n) {
    KeyList keys = workload_keys(n);
    u64 *order = permutation(n, 8);
    radix *t = radix_new();
    fill(t, &keys);
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < n; j++) {
        acc += radix_remove(t, kp(&keys, order[j]), kn(&keys, order[j])) ? 1 : 0;
    }
    u64 ns = now_ns() - t0;

    u64 h = verify_full(name, n, t);
    u64 again = min_u64(n, 100);  // an emptied tree must be usable again
    for (u64 i = 0; i < again; i++) fold(&h, radix_insert(t, kp(&keys, i), kn(&keys, i), val_at(i)) ? 1 : 0);
    fold(&h, verify_full(name, n, t));
    radix_free(t);
    kl_free(&keys);
    free(order);
    return (Result){n, ns, acc, h};
}

enum {
    OP_GET = 0,
    OP_LONGEST = 1,
    OP_COUNT = 2,
    OP_VALUES = 3,
    OP_INSERT = 4,
    OP_REMOVE = 5
};

// mixed: a read-heavy stream of n operations on a tree that starts with n
// keys, over a domain of the 2n workload keys 0 .. 2n-1, where op j has
// r = rnd(9, j), p = r % 100 and key k = (r >> 8) % (2n):
//   p < 60  get(key k)
//   p < 70  longest_prefix(key k + '/' + two digits 10 + (r >> 48) % 90)
//   p < 75  prefix_count(key k without its last byte)
//   p < 80  prefix_values(key k without its last byte, limit 4)
//   p < 90  insert(key k, value (i64)mix64(r))
//   else    remove(key k)
static Result case_mixed(const char *name, u64 n) {
    const u64 limit = 4;
    u64 domain = 2 * n;
    u64 count = n;
    KeyList keys = workload_keys(domain);
    radix *t = radix_new();
    for (u64 i = 0; i < n; i++) radix_insert(t, kp(&keys, i), kn(&keys, i), val_at(i));
    u8 *op = xmalloc(count, sizeof *op);
    u64 *a = xmalloc(count, sizeof *a);
    i64 *b = xmalloc(count, sizeof *b);
    KeyList q = kl_new();  // the derived keys of longest_prefix, prefix_count and prefix_values
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(9, j);
        u64 p = r % 100;
        u64 k = (r >> 8) % domain;
        a[j] = k;
        b[j] = 0;
        if (p < 60) {
            op[j] = OP_GET;
        } else if (p < 80) {
            op[j] = p < 70 ? OP_LONGEST : p < 75 ? OP_COUNT : OP_VALUES;
            append_key(&q.bytes, k);
            if (p < 70) {
                bytes_push(&q.bytes, '/');
                append_decimal(&q.bytes, 10 + (r >> 48) % 90);
            } else {
                q.bytes.len--;
            }
            kl_close(&q);
            a[j] = kl_count(&q) - 1;  // index into q
        } else if (p < 90) {
            op[j] = OP_INSERT;
            b[j] = (i64)mix64(r);
        } else {
            op[j] = OP_REMOVE;
        }
    }
    i64 out[4];
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        switch (op[j]) {
            case OP_GET: {
                i64 v;
                if (radix_get(t, kp(&keys, a[j]), kn(&keys, a[j]), &v)) acc += (u64)v + 1;
                break;
            }
            case OP_LONGEST: {
                size_t ml;
                i64 mv;
                if (radix_longest_prefix(t, kp(&q, a[j]), kn(&q, a[j]), &ml, &mv)) {
                    acc += (u64)mv + ((u64)ml << 40);
                }
                break;
            }
            case OP_COUNT:
                acc += (u64)radix_prefix_count(t, kp(&q, a[j]), kn(&q, a[j]));
                break;
            case OP_VALUES: {
                u64 c = (u64)radix_prefix_values(t, kp(&q, a[j]), kn(&q, a[j]), out, limit);
                acc += c;
                for (u64 x = 0; x < c; x++) acc += (u64)out[x] ^ x;
                break;
            }
            case OP_INSERT:
                acc += radix_insert(t, kp(&keys, a[j]), kn(&keys, a[j]), b[j]) ? 1 : 0;
                break;
            default:
                acc += radix_remove(t, kp(&keys, a[j]), kn(&keys, a[j])) ? 1 : 0;
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {count, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    kl_free(&q);
    free(op);
    free(a);
    free(b);
    return res;
}

// churn: 3n inserts and removes on a small tree that stays inside the CPU
// caches. The domain is the workload keys 0 .. D-1 with D = 2 * min(n, 16384);
// the tree starts with keys 0 .. D/2 - 1. Op j, with r = rnd(10, j), works on
// key (r >> 1) % D: an insert with value (i64)mix64(r) if r is odd, else a
// remove. Inserts of absent keys split edges, removes merge nodes again.
static Result case_churn(const char *name, u64 n) {
    u64 domain = 2 * min_u64(n, 16384);
    u64 count = 3 * n;
    KeyList keys = workload_keys(domain);
    radix *t = radix_new();
    for (u64 i = 0; i < domain / 2; i++) radix_insert(t, kp(&keys, i), kn(&keys, i), val_at(i));
    u8 *op = xmalloc(count, sizeof *op);
    u64 *a = xmalloc(count, sizeof *a);
    i64 *b = xmalloc(count, sizeof *b);
    for (u64 j = 0; j < count; j++) {
        u64 r = rnd(10, j);
        a[j] = (r >> 1) % domain;
        if (r & 1) {
            op[j] = OP_INSERT;
            b[j] = (i64)mix64(r);
        } else {
            op[j] = OP_REMOVE;
            b[j] = 0;
        }
    }
    u64 acc = 0;
    u64 t0 = now_ns();
    for (u64 j = 0; j < count; j++) {
        if (op[j] == OP_INSERT) {
            acc += radix_insert(t, kp(&keys, a[j]), kn(&keys, a[j]), b[j]) ? 1 : 0;
        } else {
            acc += radix_remove(t, kp(&keys, a[j]), kn(&keys, a[j])) ? 1 : 0;
        }
    }
    u64 ns = now_ns() - t0;
    Result res = {count, ns, acc, verify_full(name, n, t)};
    radix_free(t);
    kl_free(&keys);
    free(op);
    free(a);
    free(b);
    return res;
}

// ------------------------------------------------------------------- main

static const char *const CASES[] = {
    "insert",       "get_hit", "get_miss", "longest_prefix", "prefix_count",
    "autocomplete", "scan",    "remove",   "mixed",          "churn",
};

static Result run_case(const char *name, u64 n) {
    if (!strcmp(name, "insert")) return case_insert(name, n);
    if (!strcmp(name, "get_hit")) return case_get_hit(name, n);
    if (!strcmp(name, "get_miss")) return case_get_miss(name, n);
    if (!strcmp(name, "longest_prefix")) return case_longest_prefix(name, n);
    if (!strcmp(name, "prefix_count")) return case_prefix_count(name, n);
    if (!strcmp(name, "autocomplete")) return case_autocomplete(name, n);
    if (!strcmp(name, "scan")) return case_scan(name, n);
    if (!strcmp(name, "remove")) return case_remove(name, n);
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
    make_segments();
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
