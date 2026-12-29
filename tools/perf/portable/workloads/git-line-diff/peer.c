// C twin of hirsel-lang/git line comparison (Myers and Histogram, exact whitespace,
// no blank suppression, no readable placement, zero context).
//
// Each comparison allocates and frees its own line offset arrays, scratch tables
// and edit list, matching git.repository.compare_text.
//
// Usage:
//   peer run   myers|histogram INPUT ROUNDS [--perf-fifo CTL ACK]
//   peer dump  myers|histogram INPUT TUPLES_OUT
//   peer check myers|histogram INPUT TUPLES_IN
#define _POSIX_C_SOURCE 200809L

#include <fcntl.h>
#include <immintrin.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum {
    ALGO_MYERS = 0,
    ALGO_HISTOGRAM = 1,
};

static const uint64_t LOW_HALF = 0xffffffffULL;
static const uint64_t ONE_HIGH = 0x100000000ULL;
static const uint64_t ODD = 0x9e3779b97f4a7c15ULL;
static const uint64_t FEW_LINES = 10ULL;
static const uint64_t COUNTED = 1048576ULL;
static const uint64_t SMALL_BOX = 64ULL;
static const int64_t OUTSIDE = -(1LL << 40);
static const uint64_t FNV_OFFSET = 14695981039346656037ULL;
static const uint64_t FNV_PRIME = 1099511628211ULL;

static inline uint64_t min_u64(uint64_t a, uint64_t b) { return a < b ? a : b; }
static inline uint64_t max_u64(uint64_t a, uint64_t b) { return a > b ? a : b; }
static inline int64_t max_i64(int64_t a, int64_t b) { return a > b ? a : b; }

static inline uint64_t load_u64_le(const uint8_t *p) {
    uint64_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

static inline uint32_t load_u32_le(const uint8_t *p) {
    uint32_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

static inline void store_u64_le(uint8_t *p, uint64_t v) {
    memcpy(p, &v, sizeof(v));
}

static void *xmalloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    return p;
}

static void *xrealloc(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    return q;
}

#define DEFINE_VEC(NAME, T)                                                              \
    typedef struct {                                                                     \
        T *d;                                                                            \
        uint64_t len;                                                                    \
        uint64_t cap;                                                                    \
    } NAME;                                                                              \
    static inline void NAME##_free(NAME *v) {                                            \
        free(v->d);                                                                      \
        v->d = NULL;                                                                     \
        v->len = 0;                                                                      \
        v->cap = 0;                                                                      \
    }                                                                                    \
    static inline void NAME##_reserve(NAME *v, uint64_t need) {                          \
        if (need <= v->cap) return;                                                      \
        uint64_t cap = v->cap ? v->cap : 8;                                              \
        while (cap < need) cap *= 2;                                                     \
        v->d = (T *)xrealloc(v->d, (size_t)cap * sizeof(T));                             \
        v->cap = cap;                                                                    \
    }                                                                                    \
    static inline void NAME##_push(NAME *v, T x) {                                       \
        if (v->len == v->cap) NAME##_reserve(v, v->cap ? v->cap * 2 : 8);                \
        v->d[v->len++] = x;                                                              \
    }                                                                                    \
    static inline void NAME##_fill_zero(NAME *v, uint64_t n) {                           \
        NAME##_reserve(v, n);                                                            \
        if (n > 0) memset(v->d, 0, (size_t)n * sizeof(T));                               \
        v->len = n;                                                                      \
    }

typedef struct {
    uint64_t before;
    uint64_t after;
    uint64_t removed;
    uint64_t added;
} LineChange;

typedef struct {
    uint64_t rank;
    uint64_t size;
} ChangeRun;

typedef struct {
    uint64_t left;
    uint64_t left_end;
    uint64_t right;
    uint64_t right_end;
} Area;

typedef struct {
    uint64_t left;
    uint64_t right;
    uint64_t width;
    uint64_t height;
    bool exact;
} EditSlice;

typedef struct {
    uint64_t x;
    uint64_t y;
    bool prefix;
    bool suffix;
} Crossing;

typedef struct {
    uint64_t a;
    uint64_t b;
} U64Pair;

typedef struct {
    uint64_t l;
    uint64_t m;
    uint64_t r;
    uint64_t n;
} Region;

DEFINE_VEC(VecU64, uint64_t)
DEFINE_VEC(VecU32, uint32_t)
DEFINE_VEC(VecI64, int64_t)
DEFINE_VEC(VecU8, uint8_t)
DEFINE_VEC(VecRun, ChangeRun)
DEFINE_VEC(VecChange, LineChange)
DEFINE_VEC(VecSlice, EditSlice)
DEFINE_VEC(VecPair, U64Pair)
DEFINE_VEC(VecRegion, Region)

typedef struct {
    VecU64 slots;
    VecU64 entries;
} LineTable;

typedef struct {
    VecU32 numbers;
    VecU64 lines;
} Shared;

typedef struct {
    LineTable table;
    Shared left;
    Shared right;
    VecU64 counts;
    VecU32 old_back;
    VecU32 fresh_back;
    VecU8 removed;
    VecU8 added;
    VecI64 front;
    VecI64 back;
    VecSlice remaining;
    VecRun old_runs;
    VecRun fresh_runs;
} EditScratch;

typedef struct {
    VecU32 left;
    VecU32 right;
    VecU64 counts;
    VecU32 following;
    VecRegion regions;
    VecPair ties;
    VecU64 seats;
    VecU64 later;
} AnchorScratch;

typedef struct {
    EditScratch search;
    AnchorScratch anchors;
    VecRun kept;
} DiffScratch;

typedef struct {
    VecU64 left;
    VecU64 right;
    VecChange changes;
} LineDiff;

static void diff_scratch_free(DiffScratch *s) {
    VecU64_free(&s->search.table.slots);
    VecU64_free(&s->search.table.entries);
    VecU32_free(&s->search.left.numbers);
    VecU64_free(&s->search.left.lines);
    VecU32_free(&s->search.right.numbers);
    VecU64_free(&s->search.right.lines);
    VecU64_free(&s->search.counts);
    VecU32_free(&s->search.old_back);
    VecU32_free(&s->search.fresh_back);
    VecU8_free(&s->search.removed);
    VecU8_free(&s->search.added);
    VecI64_free(&s->search.front);
    VecI64_free(&s->search.back);
    VecSlice_free(&s->search.remaining);
    VecRun_free(&s->search.old_runs);
    VecRun_free(&s->search.fresh_runs);
    VecU32_free(&s->anchors.left);
    VecU32_free(&s->anchors.right);
    VecU64_free(&s->anchors.counts);
    VecU32_free(&s->anchors.following);
    VecRegion_free(&s->anchors.regions);
    VecPair_free(&s->anchors.ties);
    VecU64_free(&s->anchors.seats);
    VecU64_free(&s->anchors.later);
    VecRun_free(&s->kept);
}

static void line_diff_free(LineDiff *d) {
    VecU64_free(&d->left);
    VecU64_free(&d->right);
    VecChange_free(&d->changes);
}

// --- Low-level byte scanning and line hashing (AVX2 / x86-64-v3) ---

static uint64_t agreeing(const uint8_t *a, uint64_t i, const uint8_t *b, uint64_t j, uint64_t most) {
    uint64_t done = 0;
    while (done + 32 <= most) {
        __m256i va = _mm256_loadu_si256((const __m256i *)(a + i + done));
        __m256i vb = _mm256_loadu_si256((const __m256i *)(b + j + done));
        uint32_t mask = (uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(va, vb));
        if (mask != 0xffffffffu) {
            return done + (uint64_t)__builtin_ctz(~mask);
        }
        done += 32;
    }
    while (done + 8 <= most) {
        uint64_t diff = load_u64_le(a + i + done) ^ load_u64_le(b + j + done);
        if (diff != 0) {
            return done + (uint64_t)__builtin_ctzll(diff) / 8;
        }
        done += 8;
    }
    while (done < most && a[i + done] == b[j + done]) {
        done++;
    }
    return done;
}

static uint64_t agreeing_back(
    const uint8_t *a,
    uint64_t end_a,
    const uint8_t *b,
    uint64_t end_b,
    uint64_t most
) {
    uint64_t done = 0;
    while (done + 32 <= most) {
        uint64_t next = done + 32;
        __m256i va = _mm256_loadu_si256((const __m256i *)(a + end_a - next));
        __m256i vb = _mm256_loadu_si256((const __m256i *)(b + end_b - next));
        uint32_t diff = ~(uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(va, vb));
        if (diff != 0) {
            return done + (uint64_t)__builtin_clz(diff);
        }
        done = next;
    }
    while (done + 8 <= most) {
        uint64_t next = done + 8;
        uint64_t diff = load_u64_le(a + end_a - next) ^ load_u64_le(b + end_b - next);
        if (diff != 0) {
            return done + (uint64_t)__builtin_clzll(diff) / 8;
        }
        done = next;
    }
    while (done < most && a[end_a - done - 1] == b[end_b - done - 1]) {
        done++;
    }
    return done;
}

static uint64_t count_lf(const uint8_t *raw, uint64_t len) {
    uint64_t total = 0;
    uint64_t at = 0;
    __m256i feed = _mm256_set1_epi8('\n');
    while (at + 64 <= len) {
        __m256i lo = _mm256_loadu_si256((const __m256i *)(raw + at));
        __m256i hi = _mm256_loadu_si256((const __m256i *)(raw + at + 32));
        uint64_t m = (uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(lo, feed))
                     | ((uint64_t)(uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(hi, feed)) << 32);
        total += (uint64_t)__builtin_popcountll(m);
        at += 64;
    }
    while (at < len) {
        total += (raw[at] == '\n');
        at++;
    }
    return total;
}

static uint64_t line_room(const uint8_t *raw, uint64_t size) {
    if (size > COUNTED) {
        return count_lf(raw, size) + 10;
    }
    return size / 24 + 10;
}

// The places of the line feeds among the 64 bytes at `text`.
static inline uint64_t feeds(const uint8_t *text) {
    __m256i feed = _mm256_set1_epi8('\n');
    __m256i low = _mm256_loadu_si256((const __m256i *)text);
    __m256i high = _mm256_loadu_si256((const __m256i *)(text + 32));
    return (uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(low, feed))
           | ((uint64_t)(uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(high, feed)) << 32);
}

// Appends where each line in `start .. end` stops.
static void lines_after(VecU64 *offsets, const uint8_t *raw, uint64_t start, uint64_t end) {
    if (start == end) {
        return;
    }
    uint64_t at = start;
    while (end - at >= 64) {
        uint64_t marks = feeds(raw + at);
        uint64_t count = (uint64_t)__builtin_popcountll(marks);
        VecU64_reserve(offsets, offsets->len + max_u64(count, 4));
        uint64_t *to = offsets->d + offsets->len;
        at++;
        // Most blocks hold at most four, so four are always written.
        for (int k = 0; k < 4; k++) {
            to[k] = at + _tzcnt_u64(marks);
            marks = _blsr_u64(marks);
        }
        for (uint64_t k = 4; marks != 0; k++) {
            to[k] = at + _tzcnt_u64(marks);
            marks = _blsr_u64(marks);
        }
        offsets->len += count;
        at += 63;
    }
    uint64_t marks = 0;
    if (end >= 64) {
        marks = at < end ? feeds(raw + end - 64) >> (64 - (end - at)) : 0;
    } else {
        __m128i feed = _mm_set1_epi8('\n');
        uint64_t from = at;
        while (end - from >= 16) {
            __m128i part = _mm_loadu_si128((const __m128i *)(raw + from));
            marks |= (uint64_t)(uint32_t)_mm_movemask_epi8(_mm_cmpeq_epi8(part, feed)) << (from - at);
            from += 16;
        }
        if (from < end) {
            if (end >= 16) {
                __m128i part = _mm_loadu_si128((const __m128i *)(raw + end - 16));
                uint64_t found = (uint32_t)_mm_movemask_epi8(_mm_cmpeq_epi8(part, feed));
                marks |= found >> (16 - (end - from)) << (from - at);
            } else {
                for (; from < end; from++) {
                    marks |= (uint64_t)(raw[from] == '\n') << (from - at);
                }
            }
        }
    }
    while (marks != 0) {
        VecU64_push(offsets, at + (uint64_t)__builtin_ctzll(marks) + 1);
        marks &= marks - 1;
    }
    if (raw[end - 1] != '\n') {
        VecU64_push(offsets, end);
    }
}

static uint64_t line_start_before(const uint8_t *raw, uint64_t pos) {
    while (pos > 0 && raw[pos - 1] != '\n') {
        pos--;
    }
    return pos;
}

static inline __m256i same_32(const uint8_t *a, const uint8_t *b) {
    return _mm256_cmpeq_epi8(
        _mm256_loadu_si256((const __m256i *)a), _mm256_loadu_si256((const __m256i *)b)
    );
}

static const uint64_t READABLE = 32;

static inline bool equal_exact(
    const uint8_t *a,
    uint64_t a0,
    uint64_t a1,
    const uint8_t *b,
    uint64_t b0,
    uint64_t b1
) {
    uint64_t size = a1 - a0;
    if (size != b1 - b0) {
        return false;
    }
    const uint8_t *left = a + a0;
    const uint8_t *right = b + b0;
    // Most lines have at most 32 bytes and take one comparison. The texts have READABLE bytes after them.
    if (size <= READABLE) {
        uint32_t same = (uint32_t)_mm256_movemask_epi8(same_32(left, right));
        return (~same & (uint32_t)((1ULL << size) - 1)) == 0;
    }
    // Two pieces that overlap spare a loop whose end is hard to predict.
    __m256i ends = _mm256_and_si256(
        same_32(left, right), same_32(left + size - 32, right + size - 32)
    );
    if (_mm256_movemask_epi8(ends) != -1) {
        return false;
    }
    for (uint64_t at = 32; at + 32 < size; at += 32) {
        if (_mm256_movemask_epi8(same_32(left + at, right + at)) != -1) {
            return false;
        }
    }
    return true;
}

static inline bool equal_line(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t i,
    const uint8_t *b,
    const uint64_t *y,
    uint64_t j
) {
    return equal_exact(a, x[i], x[i + 1], b, y[j], y[j + 1]);
}

static const uint64_t SECOND_MIX = 0xa0761d6478bd642fULL;
static const uint64_t THIRD_MIX = 0xe7037ed1a0b428dbULL;
static const uint64_t LAST_MIX = 0x8ebc6af09c88c6e3ULL;

static inline uint64_t folded(uint64_t a, uint64_t b) {
    __uint128_t product = (__uint128_t)a * b;
    return (uint64_t)(product >> 64) ^ (uint64_t)product;
}

static inline uint64_t mixed(uint64_t v) {
    return folded(v ^ ODD, 0xd6e8feb86659fd93ULL);
}

// Joins sixteen bytes with a key that tells their place.
static inline uint64_t pair_hash(const uint8_t *data, uint64_t key) {
    return folded(load_u64_le(data) ^ key, load_u64_le(data + 8) ^ ODD);
}

static uint64_t long_hash(const uint8_t *line, uint64_t size) {
    uint64_t hash = size;
    for (uint64_t at = 0; at < size; at += 64) {
        const uint8_t *block = line + (size - at > 64 ? at : size - 64);
        hash = pair_hash(block, hash) ^ pair_hash(block + 16, SECOND_MIX)
               ^ pair_hash(block + 32, THIRD_MIX) ^ pair_hash(block + 48, LAST_MIX);
    }
    return mixed(hash);
}

// The upper half tells lines of the same length apart when they have up to three bytes.
static uint64_t line_hash(const uint8_t *data, uint64_t start, uint64_t end) {
    const uint8_t *line = data + start;
    uint64_t size = end - start;
    if (size > 64) {
        return long_hash(line, size);
    }
    if (size >= 16) {
        // The first and the last sixteen bytes, and those next to them in lines beyond 32. They may
        // overlap, which spares a loop whose end is hard to predict.
        uint64_t hash = pair_hash(line, size) ^ pair_hash(line + size - 16, LAST_MIX);
        if (size > 32) {
            hash ^= pair_hash(line + 16, SECOND_MIX) ^ pair_hash(line + size - 32, THIRD_MIX);
        }
        return mixed(hash);
    }
    if (size >= 4) {
        // Two pairs of four bytes, which overlap unless there are sixteen.
        uint64_t step = size / 8 * 4;
        uint64_t last = size - 4;
        uint64_t a = load_u32_le(line);
        uint64_t b = load_u32_le(line + step);
        uint64_t c = load_u32_le(line + last - step);
        uint64_t d = load_u32_le(line + last);
        return mixed(folded(a << 32 ^ b ^ size, (c << 32 ^ d) ^ ODD));
    }
    if (size == 0) {
        return mixed(0);
    }
    uint64_t first = line[0];
    uint64_t middle = line[size / 2];
    uint64_t last = line[size - 1];
    uint64_t all = (first << 16) | (middle << 8) | last;
    return (all << 32) | (mixed(all) & LOW_HALF);
}

static inline uint64_t ends_key(const uint8_t *data, uint64_t start, uint64_t end) {
    uint64_t size = end - start;
    if (size >= 8) {
        uint64_t first = load_u64_le(data + start);
        uint64_t last = load_u64_le(data + end - 8);
        return first + (last ^ size) * ODD;
    }
    if (size >= 4) {
        uint64_t first = load_u32_le(data + start);
        uint64_t last = load_u32_le(data + end - 4);
        return (first << 32) | last;
    }
    if (size == 0) {
        return 0;
    }
    uint64_t first = data[start];
    uint64_t mid = data[start + size / 2];
    uint64_t last = data[end - 1];
    return (first << 16) | (mid << 8) | last;
}

static inline uint64_t next_pow2(uint64_t n) {
    if (n <= 1) return 1;
    return 1ULL << (64 - __builtin_clzll(n - 1));
}

// --- Splitting and trimming ---

static Area trim_area(
    const uint8_t *a,
    const uint64_t *x,
    const uint8_t *b,
    const uint64_t *y,
    Area area
) {
    uint64_t l = area.left;
    uint64_t le = area.left_end;
    uint64_t r = area.right;
    uint64_t re = area.right_end;
    while (l < le && r < re && equal_line(a, x, l, b, y, r)) {
        l++;
        r++;
    }
    while (l < le && r < re && equal_line(a, x, le - 1, b, y, re - 1)) {
        le--;
        re--;
    }
    return (Area){l, le, r, re};
}

// The index of the first stop at or after `place`, which is at most the last one.
static uint64_t stop_at(const VecU64 *stops, uint64_t place) {
    uint64_t from = 0;
    uint64_t size = stops->len;
    while (size > 1) {
        uint64_t half = size / 2;
        from += stops->d[from + half - 1] < place ? half : 0;
        size -= half;
    }
    return from;
}

static Area split_lines(
    const uint8_t *a,
    uint64_t m,
    const uint8_t *b,
    uint64_t n,
    VecU64 *left,
    VecU64 *right
) {
    uint64_t most = min_u64(m, n);
    uint64_t head = agreeing(a, 0, b, 0, most);
    if (head > 0) {
        head = line_start_before(a, head);
    }
    uint64_t tail = agreeing_back(a, m, b, n, most - head);
    if (tail > 0) {
        const uint8_t *lf = (const uint8_t *)memchr(a + (m - tail), '\n', (size_t)tail);
        tail = lf ? (uint64_t)((a + m) - lf - 1) : 0;
    }

    left->len = 0;
    if (left->cap < m / 24 + 10) {
        VecU64_reserve(left, line_room(a, m));
    }
    VecU64_push(left, 0);
    lines_after(left, a, 0, m);
    uint64_t first = stop_at(left, head);
    uint64_t end_left = stop_at(left, m - tail);
    uint64_t after = left->len - 1 - end_left;

    right->len = 0;
    if (right->cap < n / 24 + 10) {
        uint64_t middle = line_room(b + head, (n - tail) - head);
        VecU64_reserve(right, first + middle + after + 10);
    }
    VecU64_reserve(right, first + 1);
    memcpy(right->d, left->d, (size_t)(first + 1) * sizeof(uint64_t));
    right->len = first + 1;
    lines_after(right, b, head, n - tail);
    uint64_t end_right = right->len - 1;
    uint64_t tail_count = left->len - (end_left + 1);
    if (tail_count > 0) {
        VecU64_reserve(right, right->len + tail_count);
        for (uint64_t i = end_left + 1; i < left->len; i++) {
            right->d[right->len++] = left->d[i] + n - m;
        }
    }
    return trim_area(a, left->d, b, right->d, (Area){first, end_left, first, end_right});
}

// --- Line numbering and shared-line filtering ---

static uint64_t few_number(
    const LineTable *table,
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    uint64_t at
) {
    uint64_t split = x_len - 1;
    uint64_t start = x[at];
    uint64_t end = x[at + 1];
    uint64_t key = ends_key(a, start, end);
    for (uint64_t id = 0; id < table->slots.len; id++) {
        if (table->slots.d[id] == key) {
            uint64_t place = table->entries.d[id] & LOW_HALF;
            bool same = (place < split)
                            ? equal_exact(a, start, end, a, x[place], x[place + 1])
                            : equal_exact(a, start, end, b, y[place - split], y[place - split + 1]);
            if (same) {
                return id;
            }
        }
    }
    return table->slots.len;
}

static bool number_few(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    Area area,
    LineTable *table,
    VecU32 *old,
    VecU32 *fresh
) {
    uint64_t height = area.left_end - area.left;
    uint64_t width = area.right_end - area.right;
    table->slots.len = 0;
    table->entries.len = 0;
    old->len = 0;
    fresh->len = 0;
    VecU64_reserve(&table->slots, height + width);
    VecU64_reserve(&table->entries, height + width);
    VecU32_reserve(old, height);
    VecU32_reserve(fresh, width);

    uint64_t start = x[area.left];
    for (uint64_t i = area.left; i < area.left_end; i++) {
        uint64_t end = x[i + 1];
        uint64_t key = ends_key(a, start, end);
        uint64_t id = 0;
        while (id < table->slots.len) {
            if (table->slots.d[id] == key) {
                uint64_t place = table->entries.d[id] & LOW_HALF;
                if (equal_exact(a, start, end, a, x[place], x[place + 1])) {
                    break;
                }
            }
            id++;
        }
        if (id == table->slots.len) {
            VecU64_push(&table->slots, key);
            VecU64_push(&table->entries, ONE_HIGH | i);
        } else {
            table->entries.d[id] += ONE_HIGH;
        }
        VecU32_push(old, (uint32_t)id);
        start = end;
    }

    uint64_t known = table->slots.len;
    uint64_t split = x_len - 1;
    start = y[area.right];
    for (uint64_t j = area.right; j < area.right_end; j++) {
        uint64_t end = y[j + 1];
        uint64_t key = ends_key(b, start, end);
        uint64_t id = 0;
        while (id < table->slots.len) {
            if (table->slots.d[id] == key) {
                uint64_t place = table->entries.d[id] & LOW_HALF;
                bool same = (id < known)
                                ? equal_exact(b, start, end, a, x[place], x[place + 1])
                                : equal_exact(b, start, end, b, y[place - split], y[place - split + 1]);
                if (same) {
                    break;
                }
            }
            id++;
        }
        if (id == table->slots.len) {
            VecU64_push(&table->slots, key);
            VecU64_push(&table->entries, split + j);
        }
        VecU32_push(fresh, (uint32_t)id);
        start = end;
    }
    return known == height;
}

static void number_right(
    LineTable *table,
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    Area area,
    const VecU32 *old,
    VecU32 *fresh
) {
    uint64_t m = area.left_end;
    uint64_t n = area.right_end;
    VecU32_fill_zero(fresh, n - area.right);
    uint64_t split = x_len - 1;
    uint64_t known = table->entries.len;
    uint64_t mask = table->slots.len - 1;
    uint64_t i = area.left;
    uint64_t j = area.right;
    bool follows = true;

    while (j < n) {
        uint64_t start = y[j];
        if (follows && i < m && a[x[i]] == b[start]) {
            uint64_t from = x[i];
            uint64_t same = agreeing(a, from, b, start, min_u64(x[m] - from, y[n] - start));
            uint64_t end = j;
            uint64_t stop = start + same;
            while (end < n && y[end + 1] <= stop) {
                end++;
            }
            if (end > j && b[y[end] - 1] != '\n' && x[i + end - j] - from != y[end] - start) {
                end--;
            }
            if (end > j) {
                uint64_t run = end - j;
                memcpy(
                    fresh->d + (j - area.right),
                    old->d + (i - area.left),
                    (size_t)run * sizeof(uint32_t)
                );
                i += run;
                j = end;
                follows = false;
                continue;
            }
        }
        follows = false;
        uint64_t end = y[j + 1];
        uint64_t hash = line_hash(b, start, end);
        uint64_t slot = hash & mask;
        uint64_t id = 0;
        for (;;) {
            uint64_t entry = table->slots.d[slot];
            if (entry == 0) {
                id = table->entries.len;
                VecU64_push(&table->entries, split + j);
                table->slots.d[slot] = (hash & ~LOW_HALF) | (id + 1);
                break;
            }
            if (((entry ^ hash) >> 32) == 0) {
                id = (entry & LOW_HALF) - 1;
                uint64_t place = table->entries.d[id] & LOW_HALF;
                bool same = (id < known)
                                ? equal_exact(b, start, end, a, x[place], x[place + 1])
                                : equal_exact(b, start, end, b, y[place - split], y[place - split + 1]);
                if (same) {
                    break;
                }
            }
            slot = (slot + 1) & mask;
        }
        fresh->d[j - area.right] = (uint32_t)id;
        if (id < known) {
            i = (table->entries.d[id] & LOW_HALF) + 1;
            follows = true;
        }
        j++;
    }
}

static bool number_pair(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    Area area,
    LineTable *table,
    VecU32 *old,
    VecU32 *fresh
) {
    uint64_t height = area.left_end - area.left;
    uint64_t count = height + (area.right_end - area.right);
    if (count <= FEW_LINES) {
        return number_few(a, x, x_len, b, y, area, table, old, fresh);
    }
    uint64_t capacity = next_pow2(count + count / 2 + 1);
    uint64_t mask = capacity - 1;
    VecU64_fill_zero(&table->slots, capacity);
    VecU64_reserve(&table->entries, count);
    VecU32_reserve(old, height);
    old->len = height;
    uint64_t *slots = table->slots.d;
    uint64_t *entries = table->entries.d;
    // The entries hold the hashes first, and at least as many of those are read as there are
    // entries written.
    uint64_t start = x[area.left];
    for (uint64_t k = 0; k < height; k++) {
        uint64_t end = x[area.left + k + 1];
        entries[k] = line_hash(a, start, end);
        start = end;
    }
    uint64_t used = 0;
    for (uint64_t k = 0; k < height; k++) {
        uint64_t i = area.left + k;
        uint64_t hash = entries[k];
        uint64_t slot = hash & mask;
        uint64_t id;
        for (;;) {
            uint64_t entry = slots[slot];
            if (entry == 0) {
                id = used++;
                entries[id] = ONE_HIGH | i;
                slots[slot] = (hash & ~LOW_HALF) | used;
                break;
            }
            if (((entry ^ hash) >> 32) == 0) {
                id = (entry & LOW_HALF) - 1;
                uint64_t j = entries[id] & LOW_HALF;
                if (equal_exact(a, x[i], x[i + 1], a, x[j], x[j + 1])) {
                    entries[id] += ONE_HIGH;
                    break;
                }
            }
            slot = (slot + 1) & mask;
        }
        old->d[k] = (uint32_t)id;
    }
    table->entries.len = used;
    number_right(table, a, x, x_len, b, y, area, old, fresh);
    return used == height;
}

static bool ordered_runs(
    const VecU32 *fresh,
    const VecU64 *entries,
    bool distinct,
    Area area,
    bool check_context,
    VecRun *old_runs,
    VecRun *new_runs
) {
    old_runs->len = 0;
    new_runs->len = 0;
    uint64_t first = area.left;
    uint64_t height = area.left_end - first;
    uint64_t left = 0;
    uint64_t right = 0;
    uint64_t kept = 0;
    for (uint64_t j = 0; j < fresh->len; j++) {
        uint64_t id = fresh->d[j];
        if (distinct && id >= height) {
            continue;
        }
        uint64_t i = id;
        if (!distinct) {
            uint64_t entry = entries->d[id];
            if ((entry >> 32) == 0) {
                continue;
            }
            if ((entry >> 32) != 1) {
                return false;
            }
            i = (entry & LOW_HALF) - first;
        }
        if (i < left || (check_context && max_u64(i, j) - kept > 6)) {
            return false;
        }
        if (i > left) {
            VecRun_push(old_runs, (ChangeRun){first + kept, i - left});
        }
        if (j > right) {
            VecRun_push(new_runs, (ChangeRun){first + kept, j - right});
        }
        kept++;
        left = i + 1;
        right = j + 1;
    }
    uint64_t width = fresh->len;
    if (check_context && kept > 0 && max_u64(height, width) - kept > 6) {
        return false;
    }
    if (height > left) {
        VecRun_push(old_runs, (ChangeRun){first + kept, height - left});
    }
    if (width > right) {
        VecRun_push(new_runs, (ChangeRun){first + kept, width - right});
    }
    return true;
}

static uint64_t line_slot_exact(
    const LineTable *table,
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    uint64_t line,
    uint64_t hash
) {
    uint64_t mask = table->slots.len - 1;
    uint64_t split = x_len - 1;
    uint64_t start = x[line];
    uint64_t end = x[line + 1];
    uint64_t slot = hash & mask;
    for (;;) {
        uint64_t entry = table->slots.d[slot];
        if (entry == 0) {
            return slot;
        }
        if (((entry ^ hash) >> 32) == 0) {
            uint64_t id = (entry & LOW_HALF) - 1;
            uint64_t place = table->entries.d[id] & LOW_HALF;
            bool same = (place < split)
                            ? equal_exact(a, start, end, a, x[place], x[place + 1])
                            : equal_exact(a, start, end, b, y[place - split], y[place - split + 1]);
            if (same) {
                return slot;
            }
        }
        slot = (slot + 1) & mask;
    }
}

static bool same_shared_order(const VecU32 *old, const VecU32 *fresh, const VecU64 *counts) {
    uint64_t j = 0;
    for (uint64_t i = 0; i < old->len; i++) {
        uint32_t id = old->d[i];
        if ((counts->d[id] & LOW_HALF) == 0) {
            continue;
        }
        while (j < fresh->len && counts->d[fresh->d[j]] < ONE_HIGH) {
            j++;
        }
        if (j == fresh->len || fresh->d[j] != id) {
            return false;
        }
        j++;
    }
    while (j < fresh->len && counts->d[fresh->d[j]] < ONE_HIGH) {
        j++;
    }
    return j == fresh->len;
}

static uint64_t occurrence_limit(uint64_t size) {
    uint64_t limit = 2;
    uint64_t rest = size;
    while (rest >= 4) {
        limit *= 2;
        rest /= 4;
    }
    return limit;
}

// How far around a frequent line its neighbors count.
static const uint64_t AROUND = 100ULL;

// The neighbors of a frequent line. Those before it start at `low`, those after it are `next .. stop`,
// and `before` and `after` of them are missing on the other side. All lines up to `seen` are counted.
typedef struct {
    uint64_t seen;
    uint64_t low;
    uint64_t before;
    uint64_t next;
    uint64_t stop;
    uint64_t after;
} Nearby;

static bool between_changes(
    const uint32_t *ids,
    uint64_t total,
    const uint64_t *counts,
    unsigned half,
    uint64_t limit,
    uint64_t i,
    Nearby *near
) {
    uint64_t first = i - min_u64(i, AROUND);
    uint64_t at = i;
    uint64_t before = 0;
    while (at > near->seen && at > first) {
        uint64_t count = (counts[ids[at - 1]] >> half) & LOW_HALF;
        if (count == 0) {
            before++;
        } else if (count < limit) {
            break;
        }
        at--;
    }
    if (at > near->seen) {
        near->low = at;
        near->before = before;
    } else {
        near->before += before;
        while (near->low < first) {
            near->before -= ((counts[ids[near->low]] >> half) & LOW_HALF) == 0;
            near->low++;
        }
    }
    near->seen = i;
    if (near->before == 0) {
        return false;
    }
    if (near->stop <= i) {
        near->next = i + 1;
        near->stop = i + 1;
        near->after = 0;
    }
    while (near->next <= i) {
        near->after -= ((counts[ids[near->next]] >> half) & LOW_HALF) == 0;
        near->next++;
    }
    while (near->stop < min_u64(total, near->next + AROUND)) {
        uint64_t count = (counts[ids[near->stop]] >> half) & LOW_HALF;
        if (count == 0) {
            near->after++;
        } else if (count < limit) {
            break;
        }
        near->stop++;
    }
    uint64_t missing = near->before + near->after;
    uint64_t frequent = (i - near->low) + (near->stop - near->next) - missing;
    return near->after != 0 && missing > 6 + 3 * frequent;
}

// Keeps the lines worth comparing. The half of `counts` from bit `half` on tells how often the other
// side has a line.
static void usable_lines(
    Shared *sh,
    const uint64_t *counts,
    unsigned half,
    uint64_t size,
    VecU8 *changed
) {
    uint64_t limit = occurrence_limit(size);
    uint64_t total = sh->numbers.len;
    uint32_t *ids = sh->numbers.d;
    VecU64_reserve(&sh->lines, total);
    uint64_t *lines = sh->lines.d;
    Nearby near = {0};
    uint64_t kept = 0;
    // A line before `reach` has one that the other side lacks at most `AROUND` lines before it.
    uint64_t reach = 0;
    for (uint64_t at = 0; at < total; at++) {
        uint64_t count = (counts[ids[at]] >> half) & LOW_HALF;
        bool missing = count == 0;
        if (count >= limit && at < reach) {
            missing = between_changes(ids, total, counts, half, limit, at, &near);
        }
        lines[kept] = at;
        changed->d[at] = missing;
        reach = count == 0 ? at + AROUND + 1 : reach;
        kept += !missing;
    }
    sh->lines.len = kept;
    if (kept < total) {
        for (uint64_t k = 0; k < kept; k++) {
            ids[k] = ids[lines[k]];
        }
        sh->numbers.len = kept;
    }
}

static void shared_lines(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    Area whole,
    Area area,
    const LineTable *table,
    Shared *left,
    Shared *right,
    VecU64 *counts,
    VecU8 *removed,
    VecU8 *added
) {
    uint64_t total = table->entries.len;
    // How often the old text has each line, over how often the new one has it.
    VecU64_reserve(counts, total);
    counts->len = total;
    for (uint64_t i = 0; i < total; i++) {
        counts->d[i] = table->entries.d[i] & ~LOW_HALF;
    }
    uint64_t missing_right = 0;
    for (uint64_t i = 0; i < right->numbers.len; i++) {
        missing_right += ++counts->d[right->numbers.d[i]] < ONE_HIGH;
    }
    uint64_t height = whole.left_end - whole.left;
    uint64_t around = height - left->numbers.len;
    if (missing_right < right->numbers.len && around > 0) {
        uint64_t missing_left = 0;
        for (uint64_t i = 0; i < left->numbers.len; i++) {
            if ((counts->d[left->numbers.d[i]] & LOW_HALF) == 0) {
                missing_left++;
            }
        }
        if ((missing_left > 6 || missing_right > 6)
            || !same_shared_order(&left->numbers, &right->numbers, counts)) {
            uint64_t head = area.left - whole.left;
            bool few = (left->numbers.len + right->numbers.len <= FEW_LINES);
            for (uint64_t j = 0; j < around; j++) {
                uint64_t i = (j < head) ? (whole.left + j) : (area.left_end + (j - head));
                if (few) {
                    uint64_t id = few_number(table, a, x, x_len, b, y, i);
                    if (id < total) {
                        counts->d[id] += ONE_HIGH + 1;
                    }
                    continue;
                }
                uint64_t hash = line_hash(a, x[i], x[i + 1]);
                uint64_t slot = line_slot_exact(table, a, x, x_len, b, y, i, hash);
                uint64_t entry = table->slots.d[slot];
                if (entry != 0) {
                    counts->d[(entry & LOW_HALF) - 1] += ONE_HIGH + 1;
                }
            }
        }
    }
    usable_lines(left, counts->d, 0, height, removed);
    usable_lines(right, counts->d, 32, whole.right_end - whole.right, added);
}

// --- Myers linear-space divide-and-conquer search ---

static inline Crossing path_cut(EditSlice box, bool backward, uint64_t x, uint64_t y, bool complete) {
    return (Crossing){
        .x = backward ? (box.width - x) : x,
        .y = backward ? (box.height - y) : y,
        .prefix = complete || !backward,
        .suffix = complete || backward,
    };
}

static inline Crossing path_point(
    EditSlice box,
    bool backward,
    uint64_t at,
    uint64_t depth,
    int64_t value,
    bool complete
) {
    uint64_t x = at + (uint64_t)value;
    uint64_t y = (depth - at) + (uint64_t)value;
    return backward ? path_cut(box, true, y, x, complete) : path_cut(box, false, x, y, complete);
}

/* Free slots below the path without deletions, always OUTSIDE. */
#define PAD 4

static void step_paths(VecI64 *reach, uint64_t low) {
    uint64_t at = reach->len;
    int64_t *d = reach->d;
    while (at > low + 1) {
        __m256i same = _mm256_loadu_si256((const __m256i *)(d + at - 4));
        __m256i below = _mm256_loadu_si256((const __m256i *)(d + at - 5));
        __m256i more = _mm256_cmpgt_epi64(below, same);
        _mm256_storeu_si256((__m256i *)(d + at - 4), _mm256_blendv_epi8(same, below, more));
        at -= 4;
    }
    d[low] = OUTSIDE;
}

static uint64_t common_run(const uint32_t *a, uint64_t m, const uint32_t *b, uint64_t n, uint64_t x, uint64_t y) {
    uint64_t i = x;
    uint64_t j = y;
    while (i + 8 <= m && j + 8 <= n) {
        __m256i left = _mm256_loadu_si256((const __m256i *)(a + i));
        __m256i right = _mm256_loadu_si256((const __m256i *)(b + j));
        unsigned other = (unsigned)_mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpeq_epi32(left, right))) ^ 0xff;
        if (other != 0) {
            return i - x + (uint64_t)__builtin_ctz(other);
        }
        i += 8;
        j += 8;
    }
    while (i < m && j < n && a[i] == b[j]) {
        i++;
        j++;
    }
    return i - x;
}

static uint64_t follow_runs(
    const uint32_t *a,
    uint64_t m,
    const uint32_t *b,
    uint64_t n,
    uint64_t edge,
    uint64_t from,
    bool seek_run,
    VecI64 *reach
) {
    uint64_t chosen = 0;
    int64_t best = (int64_t)(2 * (edge - PAD));
    int64_t *d = reach->d;
    uint64_t slots = reach->len;
    for (uint64_t at = from; at < slots; at++) {
        uint64_t matches = (uint64_t)d[at];
        uint64_t x = at - PAD + matches;
        uint64_t y = edge - at + matches;
        if (x < m && y < n) {
            if (a[x] == b[y]) {
                uint64_t run = common_run(a, m, b, n, x, y);
                int64_t value = (int64_t)(matches + run);
                d[at] = value;
                if (seek_run && run >= 21 && value >= best) {
                    best = value;
                    chosen = at;
                }
            }
        } else if (x > m || y > n) {
            d[at] = OUTSIDE;
        }
    }
    return chosen;
}

static uint64_t advance_front(
    const uint32_t *a,
    uint64_t m,
    const uint32_t *b,
    uint64_t n,
    uint64_t depth,
    bool seek_run,
    VecI64 *reach
) {
    if (depth <= m) {
        VecI64_push(reach, OUTSIDE);
    }
    uint64_t low = PAD - 1 + depth - min_u64(depth, n);
    step_paths(reach, low);
    return follow_runs(a, m, b, n, depth + PAD, low + 1, seek_run, reach);
}

static uint64_t meeting(
    const VecI64 *reach,
    const VecI64 *opposite,
    uint64_t m,
    uint64_t n,
    uint64_t depth,
    uint64_t other
) {
    uint64_t distance = depth + other;
    if (distance + m < n || distance + n < m || ((distance + m + n) % 2) != 0) {
        return 0;
    }
    uint64_t meet = (distance + m - n) / 2;
    int64_t target = (int64_t)(m - meet);
    uint64_t at = min_u64(depth, meet) + PAD;
    uint64_t peer = at + other - meet;
    if (peer >= opposite->len) {
        uint64_t over = peer - opposite->len + 1;
        at -= min_u64(at, over);
        peer = opposite->len - 1;
    }
    __m256i threshold = _mm256_set1_epi64x(target - 1);
    while (at >= PAD && peer >= PAD) {
        __m256i f = _mm256_loadu_si256((const __m256i *)(reach->d + at - 3));
        __m256i r = _mm256_loadu_si256((const __m256i *)(opposite->d + peer - 3));
        __m256i gt = _mm256_cmpgt_epi64(_mm256_add_epi64(f, r), threshold);
        if (_mm256_movemask_epi8(gt) != 0) {
            while (reach->d[at] + opposite->d[peer] < target) {
                at--;
                peer--;
            }
            return at;
        }
        at -= 4;
        peer -= 4;
    }
    return 0;
}

static bool extend_paths(
    const uint32_t *a,
    uint64_t m,
    const uint32_t *b,
    uint64_t n,
    EditSlice box,
    uint64_t depth,
    bool backward,
    VecI64 *reach,
    const VecI64 *opposite,
    Crossing *out
) {
    uint64_t run = advance_front(a, m, b, n, depth, !box.exact && depth > 256, reach);
    uint64_t other = backward ? depth : (depth - 1);
    uint64_t hit = meeting(reach, opposite, m, n, depth, other);
    if (hit > 0) {
        *out = path_point(box, backward, hit - PAD, depth, reach->d[hit], true);
        return true;
    }
    if (run > 0) {
        *out = path_point(box, backward, run - PAD, depth, reach->d[run], false);
        return true;
    }
    return false;
}

static uint64_t farthest_slot(const VecI64 *reach) {
    uint64_t best = PAD;
    for (uint64_t at = PAD + 1; at < reach->len; at++) {
        if (reach->d[at] >= reach->d[best]) {
            best = at;
        }
    }
    return best;
}

static void fill_outside(VecI64 *v, uint64_t n) {
    VecI64_reserve(v, n);
    for (uint64_t i = 0; i < n; i++) {
        v->d[i] = OUTSIDE;
    }
    v->len = n;
}

static Crossing bisect_near(const uint32_t *a, const uint32_t *b, EditSlice box, VecI64 *reach) {
    const uint32_t *left = a + box.left;
    const uint32_t *right = b + box.right;
    if (reach->len < 2 * SMALL_BOX) {
        fill_outside(reach, 2 * SMALL_BOX);
    }
    uint64_t half = (box.width + box.height) / 2;
    bool meets = ((box.width + box.height) % 2) != 0;
    uint64_t shift = meets ? (box.height - half - 1) : (half - box.height);
    int64_t *r = reach->d;
    r[0] = OUTSIDE;
    r[1] = 0;
    r[2] = OUTSIDE;
    r[SMALL_BOX] = OUTSIDE;
    r[SMALL_BOX + 1] = 0;
    r[SMALL_BOX + 2] = OUTSIDE;
    uint64_t near = 0;
    bool backward = false;
    uint64_t depth = 1;
    int64_t target = (int64_t)half;
    for (;;) {
        uint64_t m = backward ? box.height : box.width;
        uint64_t n = backward ? box.width : box.height;
        uint64_t low = depth - min_u64(depth, n);
        uint64_t at = min_u64(depth, m) + 1;
        int64_t same = r[near + at];
        r[near + depth + 2] = OUTSIDE;
        while (at > low) {
            uint64_t slot = at;
            at--;
            int64_t below = r[near + at];
            uint64_t matches = (uint64_t)max_i64(same, below);
            same = below;
            uint64_t x = at + matches;
            uint64_t y = (depth - at) + matches;
            while (x < m && y < n) {
                bool eq = backward ? (left[n - 1 - y] == right[m - 1 - x]) : (left[x] == right[y]);
                if (!eq) {
                    break;
                }
                x++;
                y++;
            }
            if (x > m || y > n) {
                r[near + slot] = OUTSIDE;
                continue;
            }
            int64_t value = (int64_t)(x - at);
            r[near + slot] = value;
            if (meets) {
                uint64_t peer = slot + shift;
                if ((uint64_t)(peer - 1) <= depth && value + r[(near ^ SMALL_BOX) + peer] >= target) {
                    return path_point(box, backward, at, depth, value, true);
                }
            }
        }
        r[near + low] = OUTSIDE;
        if (backward) {
            depth++;
        } else {
            target--;
        }
        backward = !backward;
        meets = !meets;
        near ^= SMALL_BOX;
    }
}

static Crossing bisect_paths(
    const uint32_t *a,
    const uint32_t *b,
    const uint32_t *a_back,
    uint64_t a_total,
    const uint32_t *b_back,
    uint64_t b_total,
    EditSlice box,
    uint64_t budget,
    VecI64 *front,
    VecI64 *back
) {
    const uint32_t *left = a + box.left;
    const uint32_t *right = b + box.right;
    const uint32_t *left_rev = a_back + (a_total - (box.left + box.width));
    const uint32_t *right_rev = b_back + (b_total - (box.right + box.height));
    front->len = 0;
    fill_outside(front, PAD);
    VecI64_push(front, 0);
    back->len = 0;
    fill_outside(back, PAD);
    VecI64_push(back, 0);

    uint64_t depth = 1;
    for (;;) {
        Crossing hit;
        if (extend_paths(left, box.width, right, box.height, box, depth, false, front, back, &hit)) {
            return hit;
        }
        if (extend_paths(right_rev, box.height, left_rev, box.width, box, depth, true, back, front, &hit)) {
            return hit;
        }
        if (!box.exact && depth >= budget) {
            uint64_t f = farthest_slot(front);
            uint64_t r = farthest_slot(back);
            if (front->d[f] > back->d[r]) {
                return path_point(box, false, f - PAD, depth, front->d[f], false);
            }
            return path_point(box, true, r - PAD, depth, back->d[r], false);
        }
        depth++;
    }
}

static uint64_t only_place(const uint32_t *ids, uint64_t from, uint64_t stop, uint32_t line, bool *unique) {
    uint64_t found = stop;
    for (uint64_t i = from; i < stop; i++) {
        if (ids[i] == line) {
            if (found != stop) {
                *unique = false;
                return stop;
            }
            found = i;
        }
    }
    *unique = true;
    return found;
}

static void mark_lines(VecU8 *changed, const VecU64 *lines, uint64_t from, uint64_t stop, uint64_t kept) {
    for (uint64_t i = from; i < stop; i++) {
        if (i != kept) {
            changed->d[lines->d[i]] = 1;
        }
    }
}

static void reverse_into(const VecU32 *src, VecU32 *dst) {
    VecU32_reserve(dst, src->len);
    for (uint64_t i = 0; i < src->len; i++) {
        dst->d[i] = src->d[src->len - 1 - i];
    }
    dst->len = src->len;
}

static void edit_regions(
    const Shared *a,
    const Shared *b,
    VecU8 *removed,
    VecU8 *added,
    VecU32 *a_back,
    VecU32 *b_back,
    VecI64 *front,
    VecI64 *back,
    VecSlice *remaining
) {
    uint64_t width = a->lines.len;
    uint64_t height = b->lines.len;
    bool reversed = false;
    uint64_t budget = 256;
    while (budget * budget <= width + height + 3) {
        budget *= 2;
    }
    remaining->len = 0;
    VecSlice_push(remaining, (EditSlice){0, 0, width, height, false});

    while (remaining->len > 0) {
        EditSlice part = remaining->d[--remaining->len];
        uint64_t left = part.left;
        uint64_t right = part.right;
        uint64_t end = left + part.width;
        uint64_t stop = right + part.height;
        while (left < end && right < stop && a->numbers.d[left] == b->numbers.d[right]) {
            left++;
            right++;
        }
        while (left < end && right < stop && a->numbers.d[end - 1] == b->numbers.d[stop - 1]) {
            end--;
            stop--;
        }
        if (left == end || right == stop) {
            for (uint64_t i = left; i < end; i++) {
                removed->d[a->lines.d[i]] = 1;
            }
            for (uint64_t j = right; j < stop; j++) {
                added->d[b->lines.d[j]] = 1;
            }
            continue;
        }
        if (end - left == 1 && stop - right < SMALL_BOX) {
            bool unique = false;
            uint64_t at = only_place(b->numbers.d, right, stop, a->numbers.d[left], &unique);
            if (unique) {
                removed->d[a->lines.d[left]] = (at == stop) ? 1 : 0;
                mark_lines(added, &b->lines, right, stop, at);
                continue;
            }
        } else if (stop - right == 1 && end - left < SMALL_BOX) {
            bool unique = false;
            uint64_t at = only_place(a->numbers.d, left, end, b->numbers.d[right], &unique);
            if (unique) {
                added->d[b->lines.d[right]] = (at == end) ? 1 : 0;
                mark_lines(removed, &a->lines, left, end, at);
                continue;
            }
        }
        EditSlice area = {left, right, end - left, stop - right, part.exact};
        Crossing cut;
        if (area.width + area.height <= SMALL_BOX) {
            cut = bisect_near(a->numbers.d, b->numbers.d, area, front);
        } else {
            if (!reversed) {
                reverse_into(&a->numbers, a_back);
                reverse_into(&b->numbers, b_back);
                reversed = true;
            }
            cut = bisect_paths(
                a->numbers.d, b->numbers.d, a_back->d, width, b_back->d, height,
                area, budget, front, back
            );
        }
        VecSlice_push(
            remaining,
            (EditSlice){area.left + cut.x, area.right + cut.y, area.width - cut.x, area.height - cut.y, cut.suffix}
        );
        VecSlice_push(remaining, (EditSlice){area.left, area.right, cut.x, cut.y, cut.prefix});
    }
}

static void collect_runs(const VecU8 *marks, uint64_t first, VecRun *runs) {
    runs->len = 0;
    uint64_t count = marks->len;
    uint64_t rank = first;
    uint64_t i = 0;
    while (i < count) {
        if (!marks->d[i]) {
            rank++;
            i++;
            continue;
        }
        uint64_t start = i;
        while (i < count && marks->d[i]) {
            i++;
        }
        VecRun_push(runs, (ChangeRun){rank, i - start});
    }
}

static void shortest_runs(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    Area whole,
    Area area,
    EditScratch *work
) {
    uint64_t height = area.left_end - area.left;
    uint64_t width = area.right_end - area.right;
    if (height == 0 || width == 0 || (height == 1 && width <= 2) || (width == 1 && height <= 2)) {
        work->old_runs.len = 0;
        work->fresh_runs.len = 0;
        if (height > 0) {
            VecRun_push(&work->old_runs, (ChangeRun){area.left, height});
        }
        if (width > 0) {
            VecRun_push(&work->fresh_runs, (ChangeRun){area.left, width});
        }
        return;
    }
    bool distinct = number_pair(
        a, x, x_len, b, y, area, &work->table, &work->left.numbers, &work->right.numbers
    );
    bool context = (whole.left_end - whole.left > height);
    if (ordered_runs(&work->right.numbers, &work->table.entries, distinct, area, context, &work->old_runs, &work->fresh_runs)) {
        return;
    }
    VecU8_fill_zero(&work->removed, height);
    VecU8_fill_zero(&work->added, width);
    shared_lines(
        a, x, x_len, b, y, whole, area, &work->table,
        &work->left, &work->right, &work->counts, &work->removed, &work->added
    );
    edit_regions(
        &work->left, &work->right, &work->removed, &work->added,
        &work->old_back, &work->fresh_back, &work->front, &work->back, &work->remaining
    );
    collect_runs(&work->removed, area.left, &work->old_runs);
    collect_runs(&work->added, area.left, &work->fresh_runs);
}

static void changed_runs(
    const VecRun *old_runs,
    const VecRun *fresh_runs,
    uint64_t first_left,
    uint64_t first_right,
    VecChange *changes
) {
    uint64_t i = 0;
    uint64_t j = 0;
    uint64_t before = 0;
    uint64_t after = first_right;
    while (i < old_runs->len || j < fresh_runs->len) {
        uint64_t left_rank = (i < old_runs->len) ? old_runs->d[i].rank : UINT64_MAX;
        uint64_t right_rank = (j < fresh_runs->len) ? fresh_runs->d[j].rank : UINT64_MAX;
        uint64_t rank = min_u64(left_rank, right_rank);
        uint64_t removed = 0;
        uint64_t added = 0;
        if (left_rank == rank) {
            removed = old_runs->d[i++].size;
        }
        if (right_rank == rank) {
            added = fresh_runs->d[j++].size;
        }
        VecChange_push(changes, (LineChange){rank + before, rank - first_left + after, removed, added});
        before += removed;
        after += added;
    }
}

static void split_changes(
    const VecChange *changes,
    uint64_t first,
    VecRun *old_runs,
    VecRun *fresh_runs
) {
    old_runs->len = 0;
    fresh_runs->len = 0;
    uint64_t before = 0;
    uint64_t after = 0;
    for (uint64_t i = 0; i < changes->len; i++) {
        LineChange edit = changes->d[i];
        if (edit.removed > 0) {
            VecRun_push(old_runs, (ChangeRun){first + edit.before - before, edit.removed});
        }
        if (edit.added > 0) {
            VecRun_push(fresh_runs, (ChangeRun){first + edit.after - after, edit.added});
        }
        before += edit.removed;
        after += edit.added;
    }
}

// --- Histogram diff ---

static void shortest_gap(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    Region gap,
    VecChange *changes,
    EditScratch *work
) {
    Area whole = {gap.l, gap.m, gap.r, gap.n};
    Area area = trim_area(a, x, b, y, whole);
    shortest_runs(a, x, x_len, b, y, whole, area, work);
    changed_runs(&work->old_runs, &work->fresh_runs, area.left, area.right, changes);
}

static bool single_alternative(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    U64Pair second,
    U64Pair third
) {
    uint64_t left = second.a;
    uint64_t right = third.a;
    uint64_t n = x_len - 1;
    for (uint64_t i = 0; i < n; i++) {
        if (left == 0 && right == 0) {
            return false;
        }
        uint64_t size = x[i + 1] - x[i];
        if (size == left && i != second.b && equal_line(a, x, i, a, x, second.b)) {
            left = 0;
        } else if (size == right && i != third.b && equal_line(a, x, i, a, x, third.b)) {
            right = 0;
        }
    }
    return left != 0 || right != 0;
}

static bool has_single_line(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    uint64_t from,
    uint64_t to
) {
    U64Pair first = {0, 0}, second = {0, 0}, third = {0, 0};
    for (uint64_t i = from; i < to; i++) {
        uint64_t size = x[i + 1] - x[i];
        if (size > first.a) {
            third = second;
            second = first;
            first = (U64Pair){size, i};
        } else if (size < first.a && size > second.a) {
            third = second;
            second = (U64Pair){size, i};
        } else if (size < second.a && size > third.a) {
            third = (U64Pair){size, i};
        }
    }
    if (first.a == 0) {
        return false;
    }
    __m256i one = _mm256_set1_epi64x((int64_t)first.a);
    uint64_t i = 0;
    uint64_t n = x_len - 1;
    while (i < n) {
        while (i + 4 <= n) {
            __m256i starts = _mm256_loadu_si256((const __m256i *)(x + i));
            __m256i ends = _mm256_loadu_si256((const __m256i *)(x + i + 1));
            __m256i eq = _mm256_cmpeq_epi64(_mm256_sub_epi64(ends, starts), one);
            if (_mm256_movemask_epi8(eq) != 0) {
                break;
            }
            i += 4;
        }
        if (i == n) {
            break;
        }
        if (i != first.b && x[i + 1] - x[i] == first.a && equal_line(a, x, i, a, x, first.b)) {
            return single_alternative(a, x, x_len, second, third);
        }
        i++;
    }
    return true;
}

static U64Pair sure_ends(
    const uint8_t *a,
    const uint64_t *x,
    uint64_t x_len,
    const uint8_t *b,
    const uint64_t *y,
    uint64_t y_len,
    Area area
) {
    uint64_t m = x_len - 1;
    uint64_t n = y_len - 1;
    uint64_t head = area.left;
    uint64_t tail = m - area.left_end;
    uint64_t fresh = area.right_end - area.right;
    if (fresh == 0 || area.left == area.left_end) {
        uint64_t both = 0;
        while (both < head && equal_line(a, x, m - tail - both - 1, b, y, n - tail - both - 1)) {
            both++;
        }
        if (tail + both > head) {
            head -= both;
            tail += both;
        }
    }
    uint64_t large = max_u64(head, tail);
    uint64_t small = min_u64(head, tail);
    if (large > small && small > fresh) {
        uint64_t near = min_u64((large + 1 - fresh) / 2, 32);
        uint64_t far = min_u64(near, small - fresh);
        uint64_t before = (head == large) ? near : far;
        uint64_t after = (head == large) ? far : near;
        if (has_single_line(a, x, x_len, head - before, head)
            && has_single_line(a, x, x_len, m - tail, m - tail + after)) {
            return (U64Pair){head, tail};
        }
    }
    if (large > fresh + small) {
        uint64_t near = min_u64(large - fresh - small, 32);
        if (head == large && has_single_line(a, x, x_len, head - near, head)) {
            return (U64Pair){head, 0};
        }
        if (head != large && has_single_line(a, x, x_len, m - tail, m - tail + near)) {
            return (U64Pair){0, tail};
        }
    }
    return (U64Pair){0, 0};
}

// Counts the lines of `old` in the upper halves of `spots`. The lower halves and `following` lead
// through the places of each line, counted from one.
static void chain_lines(const uint32_t *old, uint64_t m, uint64_t *spots, uint32_t *following) {
    for (uint64_t i = m; i > 0; i--) {
        uint64_t id = old[i - 1];
        uint64_t spot = spots[id];
        following[i - 1] = (uint32_t)spot;
        spots[id] = (((spot >> 32) + 1) << 32) | i;
    }
}

static void forget_lines(const uint32_t *old, uint64_t m, uint64_t *spots) {
    for (uint64_t i = 0; i < m; i++) {
        spots[old[i]] = 0;
    }
}

typedef struct {
    bool common;
    uint64_t left;
    uint64_t right;
    uint64_t length;
} AnchorMatch;

// The longest run of equal lines through the rarest line that both sides have. Puts the runs that come
// before it in `ties` if several are that long and go through a single line.
static AnchorMatch anchor_run(
    const uint32_t *old,
    const uint32_t *fresh,
    uint64_t m,
    uint64_t n,
    uint64_t *spots,
    uint32_t *following,
    VecPair *ties
) {
    chain_lines(old, m, spots, following);
    bool common = false;
    uint64_t rarity = 64;
    uint64_t length = 0;
    uint64_t left = 0;
    uint64_t right = 0;
    uint64_t j = 0;
    while (j < n) {
        uint64_t id = fresh[j];
        uint64_t next = j + 1;
        uint64_t spot = spots[id];
        uint64_t freq = spot >> 32;
        if (freq == 0) {
            j = next;
            continue;
        }
        common = true;
        if (freq <= rarity) {
            uint64_t link = spot & LOW_HALF;
            while (link != 0) {
                uint64_t u = link - 1;
                uint64_t v = j;
                uint64_t rank = freq;
                while (u > 0 && v > 0 && old[u - 1] == fresh[v - 1]) {
                    u--;
                    v--;
                    rank = min_u64(rank, spots[old[u]] >> 32);
                }
                uint64_t end = link;
                uint64_t stop = j + 1;
                while (end < m && stop < n && old[end] == fresh[stop]) {
                    rank = min_u64(rank, spots[old[end]] >> 32);
                    end++;
                    stop++;
                }
                next = max_u64(next, stop);
                if (rank < rarity || end - u > length) {
                    ties->len = 0;
                    left = u;
                    right = v;
                    length = end - u;
                    rarity = rank;
                } else if (rank == 1 && end - u == length && u >= left + length && v >= right + length) {
                    VecPair_push(ties, (U64Pair){left, right});
                    left = u;
                    right = v;
                }
                while (link != 0 && link <= end) {
                    link = following[link - 1];
                }
            }
        }
        j = next;
    }
    return (AnchorMatch){common, left, right, length};
}

static uint64_t firm_anchors(
    const uint32_t *old,
    const uint32_t *fresh,
    uint64_t m,
    uint64_t n,
    const VecPair *anchors,
    uint64_t length,
    VecU64 *spots,
    const uint32_t *following,
    VecU64 *seats,
    VecU64 *later
) {
    uint64_t firm = anchors->len;
    bool seated = false;
    VecU64 single = {0};
    uint64_t at = 0;

    for (uint64_t k = 0; k + 1 < anchors->len; k++) {
        uint64_t top = anchors->d[k].a + length;
        uint64_t start = anchors->d[k].b + length;
        single.len = 0;
        while (at < top) {
            uint64_t id = old[at];
            spots->d[id] -= ONE_HIGH;
            if ((spots->d[id] >> 32) == 1) {
                VecU64_push(&single, id);
            }
            at++;
        }
        for (uint64_t j = start; j < anchors->d[k + 1].b; j++) {
            uint64_t count = spots->d[fresh[j]] >> 32;
            if (count > 0 && count <= 64) {
                firm = k + 1;
                break;
            }
        }
        if (firm == k + 1) {
            break;
        }
        for (uint64_t si = 0; si < single.len; si++) {
            uint64_t id = single.d[si];
            if ((spots->d[id] >> 32) != 1) {
                continue;
            }
            if (!seated) {
                seated = true;
                if (seats->len == 0) {
                    VecU64_fill_zero(seats, spots->len);
                }
                VecU64_reserve(later, n);
                uint64_t j = n;
                while (j > 0) {
                    j--;
                    uint64_t line = fresh[j];
                    later->d[j] = seats->d[line];
                    seats->d[line] = j + 1;
                }
            }
            uint64_t seat = spots->d[id] & LOW_HALF;
            while (following[seat - 1] != 0) {
                seat = following[seat - 1];
            }
            uint64_t link = seats->d[id];
            while (link != 0) {
                if (link > start) {
                    uint64_t u = seat - 1;
                    uint64_t v = link - 1;
                    while (u > top && v > start && old[u - 1] == fresh[v - 1]) {
                        u--;
                        v--;
                    }
                    uint64_t end = 0;
                    while (end <= length && u + end < m && v + end < n && old[u + end] == fresh[v + end]) {
                        end++;
                    }
                    if (end > length) {
                        firm = k + 1;
                        break;
                    }
                }
                link = later->d[link - 1];
            }
            if (firm <= k + 1) {
                break;
            }
        }
        if (firm <= k + 1) {
            break;
        }
    }
    if (seated) {
        for (uint64_t j = 0; j < n; j++) {
            seats->d[fresh[j]] = 0;
        }
    }
    VecU64_free(&single);
    return firm;
}

static void histogram_changes(
    const uint8_t *a,
    const VecU64 *lines_a,
    const uint8_t *b,
    const VecU64 *lines_b,
    Area area,
    VecChange *changes,
    AnchorScratch *anchors,
    EditScratch *scratch
) {
    uint64_t all_left = lines_a->len - 1;
    uint64_t all_right = lines_b->len - 1;
    U64Pair ends = (all_left + all_right > 48)
                       ? sure_ends(a, lines_a->d, lines_a->len, b, lines_b->d, lines_b->len, area)
                       : (U64Pair){0, 0};
    uint64_t skipped = ends.a;
    uint64_t rest = ends.b;
    const uint64_t *x = lines_a->d + skipped;
    uint64_t x_len = (all_left - rest + 1) - skipped;
    const uint64_t *y = lines_b->d + skipped;
    uint64_t m = x_len - 1;
    uint64_t n = ((all_right - rest + 1) - skipped) - 1;

    Area inner = {skipped, all_left - rest, skipped, all_right - rest};
    bool distinct = number_pair(
        a, lines_a->d, lines_a->len, b, lines_b->d, inner,
        &scratch->table, &anchors->left, &anchors->right
    );
    if (distinct
        && ordered_runs(
            &anchors->right, &scratch->table.entries, true, inner, false,
            &scratch->old_runs, &scratch->fresh_runs
        )) {
        return;
    }

    VecU64_fill_zero(&anchors->counts, scratch->table.entries.len);
    anchors->regions.len = 0;
    VecRegion_push(&anchors->regions, (Region){0, m, 0, n});
    anchors->ties.len = 0;
    VecU32_fill_zero(&anchors->following, anchors->left.len);
    anchors->seats.len = 0;
    anchors->later.len = 0;

    uint64_t whole = all_left + all_right;
    uint64_t work = whole * 64;
    if (skipped + rest != 0) {
        work -= whole;
        if (skipped != 0 && rest != 0) {
            work -= whole - 2 * max_u64(skipped, rest);
        }
    }

    while (anchors->regions.len > 0) {
        Region reg = anchors->regions.d[--anchors->regions.len];
        if (reg.l == reg.m && reg.r == reg.n) {
            continue;
        }
        if (reg.l == reg.m || reg.r == reg.n) {
            VecChange_push(changes, (LineChange){reg.l, reg.r, reg.m - reg.l, reg.n - reg.r});
            continue;
        }
        uint64_t span = (reg.m - reg.l) + (reg.n - reg.r);
        if (work < span) {
            shortest_gap(a, x, x_len, b, y, reg, changes, scratch);
            continue;
        }
        work -= span;
        const uint32_t *before = anchors->left.d + reg.l;
        const uint32_t *after = anchors->right.d + reg.r;
        uint64_t height = reg.m - reg.l;
        uint64_t width = reg.n - reg.r;
        AnchorMatch best = anchor_run(
            before, after, height, width, anchors->counts.d, anchors->following.d, &anchors->ties
        );
        uint64_t left = best.left;
        uint64_t right = best.right;
        if (anchors->ties.len > 0) {
            VecPair_push(&anchors->ties, (U64Pair){left, right});
            uint64_t firm = firm_anchors(
                before, after, height, width, &anchors->ties, best.length,
                &anchors->counts, anchors->following.d, &anchors->seats, &anchors->later
            );
            anchors->ties.len = firm;
            if (anchors->ties.len > 0) {
                U64Pair last = anchors->ties.d[--anchors->ties.len];
                left = last.a;
                right = last.b;
            }
        }
        forget_lines(before, height, anchors->counts.d);
        left += reg.l;
        right += reg.r;
        if (best.length > 0) {
            if (left + best.length < reg.m || right + best.length < reg.n) {
                VecRegion_push(&anchors->regions, (Region){left + best.length, reg.m, right + best.length, reg.n});
            }
            while (anchors->ties.len > 0) {
                U64Pair prev = anchors->ties.d[--anchors->ties.len];
                prev.a += reg.l;
                prev.b += reg.r;
                VecRegion_push(&anchors->regions, (Region){prev.a + best.length, left, prev.b + best.length, right});
                left = prev.a;
                right = prev.b;
            }
            if (reg.l < left || reg.r < right) {
                VecRegion_push(&anchors->regions, (Region){reg.l, left, reg.r, right});
            }
        } else if (best.common) {
            shortest_gap(a, x, x_len, b, y, reg, changes, scratch);
        } else {
            VecChange_push(changes, (LineChange){reg.l, reg.r, reg.m - reg.l, reg.n - reg.r});
        }
    }
    split_changes(changes, skipped, &scratch->old_runs, &scratch->fresh_runs);
}

// --- Run sliding and placement ---

typedef struct {
    uint64_t cursor;
    uint64_t seen;
    uint64_t low;
    uint64_t start;
    uint64_t size;
} SlidRun;

static bool run_stays(const uint8_t *data, const uint64_t *lines, uint64_t lines_len, uint64_t start, uint64_t end) {
    if (start > 0 && equal_line(data, lines, start - 1, data, lines, end - 1)) {
        return false;
    }
    if (end + 1 < lines_len && equal_line(data, lines, start, data, lines, end)) {
        return false;
    }
    return true;
}

static SlidRun slide_run(
    const uint8_t *data,
    const uint64_t *lines,
    uint64_t lines_len,
    const VecRun *runs,
    VecRun *kept,
    uint64_t first,
    uint64_t before
) {
    uint64_t end_line = lines_len - 1;
    uint64_t count = runs->len;
    uint64_t cursor = first + 1;
    uint64_t seen = before;
    uint64_t start = runs->d[first].rank + seen;
    uint64_t end = start + runs->d[first].size;
    uint64_t low = start;
    for (;;) {
        while (start > 0 && equal_line(data, lines, start - 1, data, lines, end - 1)) {
            start--;
            end--;
            uint64_t above = kept->len;
            if (above > 0 && kept->d[above - 1].rank + seen == start) {
                uint64_t met = kept->d[above - 1].size;
                kept->len = above - 1;
                seen -= met;
                start -= met;
            }
        }
        low = start;
        uint64_t met = cursor;
        for (;;) {
            uint64_t stop = (cursor < count) ? (runs->d[cursor].rank + seen + (end - start)) : end_line;
            while (end < stop && equal_line(data, lines, start, data, lines, end)) {
                start++;
                end++;
            }
            if (end < stop || cursor == count) {
                break;
            }
            end += runs->d[cursor].size;
            cursor++;
        }
        if (cursor == met) {
            break;
        }
    }
    return (SlidRun){cursor, seen, low, start, end - start};
}

static void align_runs(
    const uint8_t *data,
    const VecU64 *lines,
    VecRun *runs,
    const VecRun *peer,
    VecRun *kept
) {
    if (runs->len == 0) {
        return;
    }
    kept->len = 0;
    uint64_t count = runs->len;
    uint64_t peers = peer->len;
    uint64_t g = 0;
    uint64_t seen = 0;
    uint64_t cursor = 0;
    while (cursor < count) {
        ChangeRun run = runs->d[cursor];
        uint64_t begin = run.rank + seen;
        if (run_stays(data, lines->d, lines->len, begin, begin + run.size)) {
            VecRun_push(kept, run);
            seen += run.size;
            cursor++;
            continue;
        }
        SlidRun slid = slide_run(data, lines->d, lines->len, runs, kept, cursor, seen);
        cursor = slid.cursor;
        seen = slid.seen;
        uint64_t position = slid.start;
        if (slid.low < slid.start) {
            while (g > 0 && peer->d[g - 1].rank + seen > slid.start) {
                g--;
            }
            while (g < peers && peer->d[g].rank + seen <= slid.start) {
                g++;
            }
            if (g > 0 && peer->d[g - 1].rank + seen >= slid.low) {
                position = peer->d[g - 1].rank + seen;
            }
        }
        VecRun_push(kept, (ChangeRun){position - seen, slid.size});
        seen += slid.size;
    }
    runs->len = 0;
    VecRun_reserve(runs, kept->len);
    if (kept->len > 0) {
        memcpy(runs->d, kept->d, (size_t)kept->len * sizeof(ChangeRun));
    }
    runs->len = kept->len;
}

// --- Top-level compare_text (fresh LineDiff and DiffScratch per call) ---

static uint64_t uniform_width(const uint8_t *data, uint64_t n) {
    if (n == 0) {
        return 0;
    }
    const uint8_t *lf = (const uint8_t *)memchr(data, '\n', (size_t)n);
    if (!lf) {
        return 0;
    }
    uint64_t width = (uint64_t)(lf - data) + 1;
    if (n % width == 0 && agreeing(data, 0, data, width, n - width) == n - width) {
        return width;
    }
    return 0;
}

static LineDiff compare_text(
    const uint8_t *a,
    uint64_t a_len,
    const uint8_t *b,
    uint64_t b_len,
    int algo
) {
    LineDiff result = {0};
    if (max_u64(a_len, b_len) >= COUNTED) {
        uint64_t xw = uniform_width(a, a_len);
        uint64_t yw = uniform_width(b, b_len);
        if (xw != 0 && yw != 0) {
            VecU64_reserve(&result.left, line_room(a, a_len));
            VecU64_push(&result.left, 0);
            lines_after(&result.left, a, 0, a_len);
            VecU64_reserve(&result.right, line_room(b, b_len));
            VecU64_push(&result.right, 0);
            lines_after(&result.right, b, 0, b_len);
            uint64_t m = result.left.len - 1;
            uint64_t n = result.right.len - 1;
            uint64_t kept = (xw == yw && memcmp(a, b, (size_t)xw) == 0) ? min_u64(m, n) : 0;
            if (kept != m || kept != n) {
                VecChange_push(&result.changes, (LineChange){kept, kept, m - kept, n - kept});
            }
            return result;
        }
    }

    Area area = split_lines(a, a_len, b, b_len, &result.left, &result.right);
    uint64_t height = area.left_end - area.left;
    uint64_t width = area.right_end - area.right;
    Area whole = {0, result.left.len - 1, 0, result.right.len - 1};
    if (algo == ALGO_MYERS
        && ((height == 0 && width == 0)
            || (height == 1 && width == 1)
            || whole.left_end == 0
            || whole.right_end == 0)) {
        if (height > 0 || width > 0) {
            VecChange_push(&result.changes, (LineChange){area.left, area.right, height, width});
        }
        return result;
    }

    DiffScratch *work = (DiffScratch *)calloc(1, sizeof(DiffScratch));
    if (!work) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    if (algo == ALGO_MYERS) {
        shortest_runs(a, result.left.d, result.left.len, b, result.right.d, whole, area, &work->search);
    } else {
        histogram_changes(
            a, &result.left, b, &result.right, area,
            &result.changes, &work->anchors, &work->search
        );
    }
    result.changes.len = 0;
    align_runs(a, &result.left, &work->search.old_runs, &work->search.fresh_runs, &work->kept);
    align_runs(b, &result.right, &work->search.fresh_runs, &work->search.old_runs, &work->kept);
    changed_runs(&work->search.old_runs, &work->search.fresh_runs, 0, 0, &result.changes);

    diff_scratch_free(work);
    free(work);
    return result;
}

// --- Harness: IO, verification, digests, perf-fifo window ---

typedef struct {
    const uint8_t *old_bytes;
    uint64_t old_len;
    const uint8_t *new_bytes;
    uint64_t new_len;
} Pair;

typedef struct {
    uint8_t *raw;
    size_t raw_len;
    Pair *pairs;
    uint64_t count;
} InputFile;

static uint8_t *read_whole_file(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "cannot open %s\n", path);
        exit(1);
    }
    if (fseek(f, 0, SEEK_END) != 0) {
        fprintf(stderr, "cannot seek %s\n", path);
        exit(1);
    }
    long sz = ftell(f);
    if (sz < 0) {
        fprintf(stderr, "cannot stat %s\n", path);
        exit(1);
    }
    rewind(f);
    size_t len = (size_t)sz;
    uint8_t *buf = (uint8_t *)xmalloc(len + READABLE);
    memset(buf + len, 0, READABLE);
    if (len > 0 && fread(buf, 1, len, f) != len) {
        fprintf(stderr, "cannot read %s\n", path);
        exit(1);
    }
    fclose(f);
    *out_len = len;
    return buf;
}

static InputFile load_pairs(const char *path) {
    InputFile in = {0};
    in.raw = read_whole_file(path, &in.raw_len);
    size_t at = 0;
    if (at + 8 > in.raw_len) {
        fprintf(stderr, "truncated input\n");
        exit(1);
    }
    in.count = load_u64_le(in.raw + at);
    at += 8;
    in.pairs = (Pair *)xmalloc((size_t)in.count * sizeof(Pair));
    for (uint64_t i = 0; i < in.count; i++) {
        if (at + 16 > in.raw_len) {
            fprintf(stderr, "truncated pair header\n");
            exit(1);
        }
        uint64_t ol = load_u64_le(in.raw + at);
        uint64_t nl = load_u64_le(in.raw + at + 8);
        at += 16;
        if (ol > in.raw_len - at || nl > in.raw_len - at - ol) {
            fprintf(stderr, "truncated pair bytes\n");
            exit(1);
        }
        in.pairs[i].old_bytes = in.raw + at;
        in.pairs[i].old_len = ol;
        at += (size_t)ol;
        in.pairs[i].new_bytes = in.raw + at;
        in.pairs[i].new_len = nl;
        at += (size_t)nl;
    }
    if (at != in.raw_len) {
        fprintf(stderr, "trailing input bytes\n");
        exit(1);
    }
    return in;
}

static inline uint64_t unified_start(uint64_t index, uint64_t count) {
    return count > 0 ? index + 1 : index;
}

static inline uint64_t fnv_u64_le(uint64_t h, uint64_t v) {
    for (int i = 0; i < 8; i++) {
        h = (h ^ (v & 0xffULL)) * FNV_PRIME;
        v >>= 8;
    }
    return h;
}

static inline uint64_t mix_u64(uint64_t h, uint64_t x) {
    return (h ^ x) * FNV_PRIME;
}

static uint64_t fold_tuples(uint64_t digest, const VecChange *changes) {
    digest = fnv_u64_le(digest, changes->len);
    for (uint64_t i = 0; i < changes->len; i++) {
        LineChange c = changes->d[i];
        digest = fnv_u64_le(digest, unified_start(c.before, c.removed));
        digest = fnv_u64_le(digest, c.removed);
        digest = fnv_u64_le(digest, unified_start(c.after, c.added));
        digest = fnv_u64_le(digest, c.added);
    }
    return digest;
}

static inline uint64_t mix_change(uint64_t h, LineChange c) {
    h = mix_u64(h, unified_start(c.before, c.removed));
    h = mix_u64(h, c.removed);
    h = mix_u64(h, unified_start(c.after, c.added));
    return mix_u64(h, c.added);
}

static uint64_t brief_sum(uint64_t sum, const VecChange *changes) {
    uint64_t count = changes->len;
    sum = mix_u64(sum, count);
    if (count > 0) {
        sum = mix_change(sum, changes->d[0]);
        sum = mix_change(sum, changes->d[count / 2]);
        sum = mix_change(sum, changes->d[count - 1]);
    }
    return sum;
}

static bool verify_rebuild(const Pair *p, const LineDiff *diff) {
    if (diff->left.len == 0 || diff->right.len == 0) {
        fprintf(stderr, "empty offset list\n");
        return false;
    }
    uint64_t m = diff->left.len - 1;
    uint64_t n = diff->right.len - 1;
    if (diff->left.d[0] != 0 || diff->left.d[m] != p->old_len
        || diff->right.d[0] != 0 || diff->right.d[n] != p->new_len) {
        fprintf(stderr, "offset bounds mismatch\n");
        return false;
    }
    uint8_t *rebuilt = (uint8_t *)xmalloc((size_t)p->new_len);
    uint64_t out_len = 0;
    uint64_t old_pos = 0;
    uint64_t new_pos = 0;
    for (uint64_t i = 0; i < diff->changes.len; i++) {
        LineChange c = diff->changes.d[i];
        if (c.before < old_pos || c.after < new_pos) {
            fprintf(stderr, "non-monotonic change\n");
            free(rebuilt);
            return false;
        }
        if (c.before + c.removed > m || c.after + c.added > n) {
            fprintf(stderr, "change past end of file\n");
            free(rebuilt);
            return false;
        }
        if (c.removed == 0 && c.added == 0) {
            fprintf(stderr, "empty change\n");
            free(rebuilt);
            return false;
        }
        uint64_t kept_old = c.before - old_pos;
        uint64_t kept_new = c.after - new_pos;
        if (kept_old != kept_new) {
            fprintf(stderr, "unchanged line count mismatch\n");
            free(rebuilt);
            return false;
        }
        if (kept_old > 0) {
            uint64_t from = diff->left.d[old_pos];
            uint64_t span = diff->left.d[c.before] - from;
            if (span > p->new_len - out_len) {
                fprintf(stderr, "rebuilt overflow\n");
                free(rebuilt);
                return false;
            }
            if (span > 0) {
                memcpy(rebuilt + out_len, p->old_bytes + from, (size_t)span);
                out_len += span;
            }
        }
        if (c.added > 0) {
            uint64_t from = diff->right.d[c.after];
            uint64_t span = diff->right.d[c.after + c.added] - from;
            if (span > p->new_len - out_len) {
                fprintf(stderr, "rebuilt overflow\n");
                free(rebuilt);
                return false;
            }
            if (span > 0) {
                memcpy(rebuilt + out_len, p->new_bytes + from, (size_t)span);
                out_len += span;
            }
        }
        old_pos = c.before + c.removed;
        new_pos = c.after + c.added;
    }
    if (m - old_pos != n - new_pos) {
        fprintf(stderr, "trailing line count mismatch\n");
        free(rebuilt);
        return false;
    }
    if (old_pos < m) {
        uint64_t from = diff->left.d[old_pos];
        uint64_t span = diff->left.d[m] - from;
        if (span > p->new_len - out_len) {
            fprintf(stderr, "rebuilt overflow\n");
            free(rebuilt);
            return false;
        }
        if (span > 0) {
            memcpy(rebuilt + out_len, p->old_bytes + from, (size_t)span);
            out_len += span;
        }
    }
    bool ok = (out_len == p->new_len)
              && (out_len == 0 || memcmp(rebuilt, p->new_bytes, (size_t)out_len) == 0);
    free(rebuilt);
    if (!ok) {
        fprintf(stderr, "rebuilt target differs from new bytes\n");
    }
    return ok;
}

static bool perf_toggle(const char *ctl_path, const char *ack_path, const char *cmd) {
    if (!ctl_path || !ack_path) {
        return true;
    }
    int ctl = open(ctl_path, O_WRONLY);
    if (ctl < 0) {
        fprintf(stderr, "cannot open perf.ctl\n");
        return false;
    }
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t w = write(ctl, cmd + off, len - off);
        if (w <= 0) {
            close(ctl);
            fprintf(stderr, "cannot write perf.ctl\n");
            return false;
        }
        off += (size_t)w;
    }
    close(ctl);

    int ack = open(ack_path, O_RDONLY);
    if (ack < 0) {
        fprintf(stderr, "cannot open perf.ack\n");
        return false;
    }
    char got[5];
    size_t rpos = 0;
    while (rpos < 5) {
        ssize_t r = read(ack, got + rpos, 5 - rpos);
        if (r <= 0) {
            close(ack);
            fprintf(stderr, "perf.ack closed\n");
            return false;
        }
        rpos += (size_t)r;
    }
    close(ack);
    if (memcmp(got, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf did not acknowledge\n");
        return false;
    }
    return true;
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static int parse_algo(const char *s) {
    if (strcmp(s, "myers") == 0) return ALGO_MYERS;
    if (strcmp(s, "histogram") == 0) return ALGO_HISTOGRAM;
    fprintf(stderr, "unknown algorithm: %s\n", s);
    exit(1);
}

static int cmd_dump(int algo, const char *in_path, const char *out_path) {
    InputFile in = load_pairs(in_path);
    FILE *f = fopen(out_path, "wb");
    if (!f) {
        fprintf(stderr, "cannot open %s\n", out_path);
        return 1;
    }
    uint8_t raw8[8];
    store_u64_le(raw8, in.count);
    if (fwrite(raw8, 1, 8, f) != 8) {
        fclose(f);
        return 1;
    }
    for (uint64_t i = 0; i < in.count; i++) {
        LineDiff d = compare_text(in.pairs[i].old_bytes, in.pairs[i].old_len, in.pairs[i].new_bytes, in.pairs[i].new_len, algo);
        if (!verify_rebuild(&in.pairs[i], &d)) {
            line_diff_free(&d);
            fclose(f);
            return 1;
        }
        store_u64_le(raw8, d.changes.len);
        if (fwrite(raw8, 1, 8, f) != 8) {
            line_diff_free(&d);
            fclose(f);
            return 1;
        }
        for (uint64_t k = 0; k < d.changes.len; k++) {
            LineChange c = d.changes.d[k];
            uint8_t rec[32];
            store_u64_le(rec + 0, unified_start(c.before, c.removed));
            store_u64_le(rec + 8, c.removed);
            store_u64_le(rec + 16, unified_start(c.after, c.added));
            store_u64_le(rec + 24, c.added);
            if (fwrite(rec, 1, 32, f) != 32) {
                line_diff_free(&d);
                fclose(f);
                return 1;
            }
        }
        line_diff_free(&d);
    }
    fclose(f);
    free(in.pairs);
    free(in.raw);
    return 0;
}

static int cmd_check(int algo, const char *in_path, const char *tuples_path) {
    InputFile in = load_pairs(in_path);
    size_t tlen = 0;
    uint8_t *traw = read_whole_file(tuples_path, &tlen);
    size_t at = 0;
    if (at + 8 > tlen) {
        fprintf(stderr, "truncated tuples\n");
        return 1;
    }
    uint64_t expected_pairs = load_u64_le(traw + at);
    at += 8;
    if (expected_pairs != in.count) {
        fprintf(stderr, "pair count mismatch\n");
        return 1;
    }
    for (uint64_t i = 0; i < in.count; i++) {
        LineDiff d = compare_text(in.pairs[i].old_bytes, in.pairs[i].old_len, in.pairs[i].new_bytes, in.pairs[i].new_len, algo);
        if (!verify_rebuild(&in.pairs[i], &d)) {
            line_diff_free(&d);
            return 1;
        }
        if (at + 8 > tlen) {
            fprintf(stderr, "pair %" PRIu64 ": truncated count\n", i);
            line_diff_free(&d);
            return 1;
        }
        uint64_t expected_count = load_u64_le(traw + at);
        at += 8;
        if (expected_count != d.changes.len) {
            fprintf(stderr, "pair %" PRIu64 ": change count mismatch\n", i);
            line_diff_free(&d);
            return 1;
        }
        for (uint64_t k = 0; k < d.changes.len; k++) {
            if (at + 32 > tlen) {
                fprintf(stderr, "pair %" PRIu64 ": truncated tuple\n", i);
                line_diff_free(&d);
                return 1;
            }
            uint64_t os = load_u64_le(traw + at + 0);
            uint64_t oc = load_u64_le(traw + at + 8);
            uint64_t ns = load_u64_le(traw + at + 16);
            uint64_t nc = load_u64_le(traw + at + 24);
            at += 32;
            LineChange c = d.changes.d[k];
            if (os != unified_start(c.before, c.removed)
                || oc != c.removed
                || ns != unified_start(c.after, c.added)
                || nc != c.added) {
                fprintf(stderr, "pair %" PRIu64 ": tuple mismatch\n", i);
                line_diff_free(&d);
                return 1;
            }
        }
        line_diff_free(&d);
    }
    if (at != tlen) {
        fprintf(stderr, "trailing tuple bytes\n");
        return 1;
    }
    free(traw);
    free(in.pairs);
    free(in.raw);
    printf("ok\n");
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: run|dump|check ALGO INPUT ...\n");
        return 1;
    }
    if (strcmp(argv[1], "dump") == 0) {
        if (argc != 5) {
            fprintf(stderr, "usage: dump ALGO INPUT TUPLES_OUT\n");
            return 1;
        }
        return cmd_dump(parse_algo(argv[2]), argv[3], argv[4]);
    }
    if (strcmp(argv[1], "check") == 0) {
        if (argc != 5) {
            fprintf(stderr, "usage: check ALGO INPUT TUPLES_IN\n");
            return 1;
        }
        return cmd_check(parse_algo(argv[2]), argv[3], argv[4]);
    }
    if (strcmp(argv[1], "run") != 0 || argc < 5) {
        fprintf(stderr, "usage: run ALGO INPUT ROUNDS [--perf-fifo CTL ACK]\n");
        return 1;
    }
    int algo = parse_algo(argv[2]);
    const char *input_path = argv[3];
    char *endptr = NULL;
    uint64_t rounds = strtoull(argv[4], &endptr, 10);
    if (!endptr || *endptr != '\0' || rounds == 0) {
        fprintf(stderr, "invalid rounds\n");
        return 1;
    }
    const char *ctl_path = NULL;
    const char *ack_path = NULL;
    if (argc == 8 && strcmp(argv[5], "--perf-fifo") == 0) {
        if (access(argv[6], F_OK) == 0 && access(argv[7], F_OK) == 0) {
            ctl_path = argv[6];
            ack_path = argv[7];
        }
    }

    InputFile in = load_pairs(input_path);
    uint64_t digest = FNV_OFFSET;
    uint64_t expected = FNV_OFFSET;
    for (uint64_t i = 0; i < in.count; i++) {
        LineDiff d = compare_text(in.pairs[i].old_bytes, in.pairs[i].old_len, in.pairs[i].new_bytes, in.pairs[i].new_len, algo);
        if (!verify_rebuild(&in.pairs[i], &d)) {
            line_diff_free(&d);
            return 1;
        }
        digest = fold_tuples(digest, &d.changes);
        expected = brief_sum(expected, &d.changes);
        line_diff_free(&d);
    }

    bool same = true;
    if (!perf_toggle(ctl_path, ack_path, "enable\n")) {
        return 1;
    }
    uint64_t begin = mono_ns();
    for (uint64_t r = 0; r < rounds; r++) {
        uint64_t found = FNV_OFFSET;
        for (uint64_t i = 0; i < in.count; i++) {
            LineDiff d = compare_text(in.pairs[i].old_bytes, in.pairs[i].old_len, in.pairs[i].new_bytes, in.pairs[i].new_len, algo);
            found = brief_sum(found, &d.changes);
            line_diff_free(&d);
        }
        same = same && (found == expected);
    }
    uint64_t elapsed = mono_ns() - begin;
    if (!perf_toggle(ctl_path, ack_path, "disable\n")) {
        return 1;
    }
    if (!same) {
        fprintf(stderr, "a round differs\n");
        return 1;
    }

    uint64_t units = rounds * in.count;
    printf(
        "{\"rounds\":%" PRIu64 ",\"pairs\":%" PRIu64 ",\"units\":%" PRIu64
        ",\"digest\":\"%016" PRIx64 "\",\"kernel_ns\":%" PRIu64 "}\n",
        rounds, in.count, units, digest, elapsed
    );
    free(in.pairs);
    free(in.raw);
    return 0;
}
