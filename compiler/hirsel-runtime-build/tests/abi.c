#define _GNU_SOURCE
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#if defined(__APPLE__) && defined(ABI_MATRIX_ONLY)
#define assert(expr) ((expr) ? (void)0 : __builtin_trap())
#else
#include <assert.h>
#endif

typedef uint64_t word;
typedef struct { word first, second; } Pair;
typedef struct { word first, second, third; } Triple;
typedef struct { double a, b, d, e; } Four;
typedef struct { double a, b, d, e, f; } Five;
typedef struct { float a, b, d; } Singles;
typedef struct Receiver Receiver;
typedef struct Context Context;
typedef Pair (*Reply)(Receiver *, Context *, word);
struct Receiver { word cookie; Context *context; Reply callback; };
struct Context { Receiver *receiver; word calls, replies; };

typedef Triple (*Crowded)(Receiver *, Context *, Reply,
    word, double, word, double, word, double, word, double, word, double,
    word, double, word, double, word, double, word, double, word, double);
typedef Pair (*Words)(word, word, word, word, word, word, word, word, word, word);
typedef Four (*Reals)(double, double, double, double, double, double, double, double, double, double);
typedef Four (*Spill)(double, double, double, double, double, double, double, Singles, double, word);
typedef Pair (*Straddled)(word, word, word, word, word, Pair, word, uint32_t, uint16_t, uint8_t);
typedef Triple (*Exhausted)(word, word, word, word, word, word, word, Pair, word, Triple);

extern Pair hirsel_core_reply(Receiver *, Context *, word);
extern Triple hirsel_core_crowded(Receiver *, Context *, Crowded,
    word, double, word, double, word, double, word, double, word, double,
    word, double, word, double, word, double, word, double, word, double);
extern Pair hirsel_core_words(Words, word, word, word, word, word, word, word, word, word, word);
extern Pair hirsel_core_held(Pair (*)(word, word), word, word);
extern Four hirsel_core_reals(Reals, double, double, double, double, double,
                              double, double, double, double, double);
extern Five hirsel_core_five(Five (*)(Five), Five);
extern Four hirsel_core_quads(Four (*)(Four, double, Four, double), Four, double, Four, double);
extern Singles hirsel_core_singles(Singles (*)(Singles), Singles);
extern Four hirsel_core_spill(Spill, double, double, double, double, double, double, double,
                              Singles, double, word);
extern Pair hirsel_core_straddle(Straddled, word, word, word, word, Pair, word,
                                 uint32_t, uint16_t, uint8_t);
extern Triple hirsel_core_exhaust(Exhausted, word, word, word, word, word, word, Pair, word, Triple);

#define BEFORE UINT64_C(0xabcdef0123456789)
#define AFTER UINT64_C(0x1020304050607080)
#define GUARDED(type, name) \
    struct { volatile word before; type value; volatile word after; } name = \
        { .before = BEFORE, .after = AFTER }
#define CHECK(name) assert((name).before == BEFORE && (name).after == AFTER)

static Pair held(word a, word b) {
    return (Pair){a, b};
}

static Triple crowded(Receiver *self, Context *ctx, Reply reply,
                      word a, double f0, word b, double f1, word c, double f2,
                      word d, double f3, word e, double f4, word f, double f5,
                      word g, double f6, word h, double f7, word i, double f8, word j, double f9) {
    assert(self == ctx->receiver && ctx == self->context);
    assert(reply == hirsel_core_reply && reply == self->callback);
    assert(a == 110 && b == 109 && c == 108 && d == 107 && e == 106);
    assert(f == 105 && g == 104 && h == 103 && i == 102 && j == 101);
    assert(f0 == 9.25 && f1 == 8.25 && f2 == 7.25 && f3 == 6.25 && f4 == 5.25);
    assert(f5 == 4.25 && f6 == 3.25 && f7 == 2.25 && f8 == 1.25 && f9 == 0.25);
    assert(ctx->calls == 0 && ctx->replies == 0);
    ctx->calls++;
    GUARDED(Pair, p);
    p.value = reply(self, ctx, AFTER);
    CHECK(p);
    assert(ctx->replies == 1 && p.value.first == BEFORE && p.value.second == ((word)self ^ AFTER));
    return (Triple){p.value.first, p.value.second, (word)ctx};
}

static Pair words(word a, word b, word c, word d, word e, word f, word g, word h, word i, word j) {
    assert(a == 10 && b == 9 && c == 8 && d == 7 && e == 6);
    assert(f == 5 && g == 4 && h == 3 && i == 2 && j == 1);
    return (Pair){BEFORE, AFTER};
}

static Four reals(double a, double b, double c, double d, double e,
                  double f, double g, double h, double i, double j) {
    assert(a == 10.5 && b == 9.5 && c == 8.5 && d == 7.5 && e == 6.5);
    assert(f == 5.5 && g == 4.5 && h == 3.5 && i == 2.5 && j == 1.5);
    return (Four){a, d, g, j};
}

static Five five(Five p) {
    assert(p.a == 5 && p.b == 1 && p.d == 2 && p.e == 3 && p.f == 4);
    return (Five){11, 12, 13, 14, 15};
}

static Four quads(Four p, double a, Four q, double b) {
    assert(p.a == 5 && p.b == 6 && p.d == 7 && p.e == 8 && a == 9.5);
    assert(q.a == 1 && q.b == 2 && q.d == 3 && q.e == 4 && b == 4.5);
    return (Four){p.d, q.e, a, b};
}

static Singles singles(Singles p) {
    assert(p.a == 3 && p.b == 1 && p.d == 2);
    return (Singles){4, 5, 6};
}

static Four spill(double a, double b, double c, double d, double e, double f, double g,
                  Singles p, double tail, word tag) {
    assert(a == 7 && b == 6 && c == 5 && d == 4 && e == 3 && f == 2 && g == 1);
    assert(p.a == 3 && p.b == 2 && p.d == 1 && tail == 8.5 && tag == AFTER);
    return (Four){a, g, p.b, tail};
}

#define NARROW32 UINT32_C(0xf00dcafe)
#define NARROW16 UINT16_C(0xbeef)
#define NARROW8 UINT8_C(0xa5)

static Pair straddled(word tag, word d, word c, word b, word a, Pair p, word tail,
                      uint32_t x, uint16_t y, uint8_t z) {
    assert(tag == AFTER && a == 21 && b == 22 && c == 23 && d == 24);
    assert(p.first == 26 && p.second == 25 && tail == 1027);
    assert(x == NARROW32 && y == NARROW16 && z == NARROW8);
    return (Pair){p.first + tail, x ^ y ^ z};
}

static Triple exhausted(word tag, word f, word e, word d, word c, word b, word a,
                        Pair p, word tail, Triple t) {
    assert(tag == BEFORE && a == 31 && b == 32 && c == 33 && d == 34 && e == 35 && f == 36);
    assert(p.first == 38 && p.second == 37 && tail == 1039);
    assert(t.first == 42 && t.second == 41 && t.third == 40);
    return (Triple){t.first + p.first, tail, a + f};
}

extern void hirsel_core_carry(uint8_t *, const uint8_t *, word);
extern void hirsel_core_clear(word, uint8_t *, word);
typedef struct { uint32_t a, b, d; } Grain;
typedef struct {
    uint8_t name[15], text[151], bytes[37];
    uint16_t halves[75];
    uint32_t singles[7];
    Grain grains[11];
    Triple triples[6];
} Plot;
extern void hirsel_core_plant(Plot *, const Plot *);

extern Pair hirsel_core_divide(word, word);
extern word hirsel_core_divide_narrow(uint32_t, uint8_t, word);
extern word hirsel_core_itself(word);
extern word hirsel_core_rank(const word *, word);
extern void hirsel_core_fold(word *, word, word);
extern word hirsel_core_once(word *, word, word (*)(word *));

enum { PAGE = 65536, ROOM = 256 };

// The start of ROOM writable bytes that end where memory does.
static uint8_t *ledge(void) {
    uint8_t *p = mmap(0, 2 * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    assert(p != MAP_FAILED && !mprotect(p + PAGE, PAGE, PROT_NONE));
    return p + PAGE - ROOM;
}

static void pattern(uint8_t *p, word n, unsigned seed) {
    for (word i = 0; i < n; i++) p[i] = (uint8_t)(i * 7 + seed);
}

static void same(const uint8_t *a, const uint8_t *b, word n) {
    for (word i = 0; i < n; i++) assert(a[i] == b[i]);
}

// Copies `n` bytes within or between buffers and compares every byte of both with a
// loop that moves one byte at a time from the lowest address.
static void carry(uint8_t *to, word at, uint8_t *from, word start, word n) {
    uint8_t want[ROOM], kept[ROOM];
    pattern(to, ROOM, 91);
    pattern(from, ROOM, 5);
    for (word i = 0; i < ROOM; i++) want[i] = to[i], kept[i] = from[i];
    for (volatile word i = 0; i < n; i++) want[at + i] = (to == from ? want : kept)[start + i];
    hirsel_core_carry(to + at, from + start, n);
    same(to, want, ROOM);
    if (to != from) same(from, kept, ROOM);
}

static void moves(void) {
    uint8_t *a = ledge(), *b = ledge();
    for (word n = 0; n <= 64; n++) {
        for (word x = 0; x < 16; x++)
            for (word y = 0; y < 16; y++) carry(a, 16 + x, b, 16 + y, n);
        for (word gap = 0; gap <= 17; gap++) {
            carry(a, 40 + gap, a, 40, n);
            carry(a, 40, a, 40 + gap, n);
        }
        carry(a, ROOM - n, b, ROOM - n, n);
        carry(a, 0, b, ROOM - n, n);
        for (word how = 0; how < 3; how++)
            for (word x = 0; x <= 16; x++) {
                word at = x == 16 ? ROOM - n : 16 + x;
                pattern(a, ROOM, 91);
                hirsel_core_clear(how, a + at, n);
                for (word i = 0; i < ROOM; i++)
                    assert(a[i] == (i - at < n ? 0 : (uint8_t)(i * 7 + 91)));
            }
    }
    struct { word before; Plot plot; word after; } got = {.before = BEFORE, .after = AFTER};
    Plot from, want;
    pattern((uint8_t *)&got.plot, sizeof want, 91);
    pattern((uint8_t *)&want, sizeof want, 91);
    pattern((uint8_t *)&from, sizeof from, 5);
    for (int i = 0; i < 15; i++) want.name[i] = from.name[i];
    for (int i = 0; i < 151; i++) want.text[i] = from.text[i];
    for (int i = 0; i < 37; i++) want.bytes[i] = from.bytes[0];
    for (int i = 0; i < 75; i++) want.halves[i] = from.halves[0];
    for (int i = 0; i < 7; i++) want.singles[i] = from.singles[0];
    for (int i = 0; i < 11; i++) want.grains[i] = from.grains[0];
    for (int i = 0; i < 6; i++) want.triples[i] = from.triples[0];
    hirsel_core_plant(&got.plot, &from);
    CHECK(got);
    same((uint8_t *)&got.plot, (uint8_t *)&want, sizeof want);
}

// Each divisor with the whole parts of (2^64 - 1) / by and 2^63 / by.
static const struct { word by, most, half; } DIVISORS[] = {
    {UINT64_C(1), UINT64_C(18446744073709551615), UINT64_C(9223372036854775808)},
    {UINT64_C(3), UINT64_C(6148914691236517205), UINT64_C(3074457345618258602)},
    {UINT64_C(7), UINT64_C(2635249153387078802), UINT64_C(1317624576693539401)},
    {UINT64_C(10), UINT64_C(1844674407370955161), UINT64_C(922337203685477580)},
    {UINT64_C(1000), UINT64_C(18446744073709551), UINT64_C(9223372036854775)},
    {UINT64_C(4090), UINT64_C(4510206374990110), UINT64_C(2255103187495055)},
    {UINT64_C(4096), UINT64_C(4503599627370495), UINT64_C(2251799813685248)},
    {UINT64_C(1000000), UINT64_C(18446744073709), UINT64_C(9223372036854)},
    {UINT64_C(1000000000), UINT64_C(18446744073), UINT64_C(9223372036)},
    {UINT64_C(18446744073709551615), UINT64_C(1), UINT64_C(0)},
};

static void quotient(word x, word by, word want) {
    Pair got = hirsel_core_divide(x, by);
    assert(got.first == want && got.second == x - want * by);
}

static void quotients(void) {
    for (word i = 0; i < sizeof DIVISORS / sizeof *DIVISORS; i++) {
        word by = DIVISORS[i].by, most = DIVISORS[i].most;
        quotient(UINT64_MAX, by, most);
        quotient(UINT64_C(1) << 63, by, DIVISORS[i].half);
        // A multiple of the divisor, and the words on either side of it.
        word times[] = {1, 2, 3, most / 2, most - 1, most};
        for (word j = 0; j < sizeof times / sizeof *times; j++) {
            word n = times[j];
            if (n == 0 || n > most) continue;
            quotient(n * by, by, n);
            quotient(n * by - 1, by, n - 1);
            if (by > 1 && n * by != UINT64_MAX) quotient(n * by + 1, by, n);
        }
        quotient(0, by, 0);
    }
    // 4294967295 / 7 = 613566756 and 255 / 10 = 25, with 11 / 11 added.
    assert(hirsel_core_divide_narrow(UINT32_MAX, 255, 0) ==
           (11 + 0x55) * UINT64_C(65536) + 613566756 * UINT64_C(256) + 26);
}

// Words on both sides of each place where an operand changes its size or its sign.
static const word EDGES[] = {
    0, 1, 0x7e, 0x7f, 0x80, 0x81, 0xff, 0x100, 0x7fff, 0xff80, 0xff81, 0xffff, 0x7ffffffe, 0x7fffffff,
    0x80000000, 0x80000001, 0xffffff7f, 0xffffff80, 0xffffffff, UINT64_C(0x7fffffffffffffff),
    UINT64_C(0x8000000000000000), UINT64_C(0xffffffff7fffffff), UINT64_C(0xffffffff80000000),
    UINT64_C(0xffffffffffffff7f), UINT64_C(0xffffffffffffff80), UINT64_MAX,
};
#define COUNT (sizeof EDGES / sizeof *EDGES)

static void rank(word v, word x) {
    word at[9];
    for (word i = 0; i < 9; i++) at[i] = v;
    uint8_t b = v;
    uint16_t h = v;
    uint32_t w = v;
    int64_t s = v;
    const int want[] = {
        b < 0x7f, b < 0x80, b >= 0xff, h < 0x7f, h > 0xff80, w <= 0x7fffffff, w < 0x80000000,
        w >= 0xffffff80, v == 0x7f, v < 0x80, v > 0x7fffffff, v >= 0x80000000,
        v < UINT64_C(0xffffffff80000000), v >= UINT64_C(0xffffffffffffff80), s < -128, s >= 0,
        v < x, v == x, x <= v, w > x, 1, w < 5, 1,
    };
    word bits = 0;
    for (word i = 0; i < sizeof want / sizeof *want; i++) bits |= (word)want[i] << i;
    assert(hirsel_core_rank(at, x) == bits);
}

static void fold(word x, word y) {
    word a = x ^ 0x55, b = y ^ 0xaa;
    const word want[] = {
        a + UINT64_C(0x80000000), a + UINT64_C(0x7fffffff), a - UINT64_C(0x80000001), a + b + 0x7f,
        a * 8 + 5, (word)(int8_t)a + b, (word)(int16_t)b + a, (word)(int32_t)a ^ b,
        (word)(uint8_t)b + (uint32_t)a, (a < b ? a + 1 : b * 3) + 4, (a > 0xff ? b : a + 9) + 0x100,
        a * 32,
    };
    word got[sizeof want / sizeof *want];
    hirsel_core_fold(got, x, y);
    for (word i = 0; i < sizeof want / sizeof *want; i++) assert(got[i] == want[i]);
}

// Adds 1000 to a word and returns what it then holds.
static word change(word *p) { return *p += 1000; }

static void once(void) {
    word at[] = {7, 9, 0, 11, 13};
    // The first word is 7 when it is read, and 8 after the store.
    assert(hirsel_core_once(at, 7, change) == (1 | 4 | 32) + 11 * 256 + 1000 * 65536);
    assert(at[0] == 8 && at[1] == 1009 && at[2] == 1000 && at[3] == 1011 && at[4] == 500);
    word again[] = {7, 9, 0, 11, 13};
    assert(hirsel_core_once(again, 8, change) == (2 | 4 | 32) + 11 * 256 + 1000 * 65536);
}

extern void hirsel_core_alias(word *, word, word);
extern word hirsel_core_clobbers(word *, word, word, word, word (*)(word *));
extern word hirsel_core_fetch(word *, word, word);
extern word hirsel_core_swap(word *, word, word);
extern word hirsel_core_update(word *, word);

static word blend(word a, word b) { return a * 3 + b; }
static word drift(word a, word b) { return (a + b) ^ a ^ (b << 1); }

static void alias(word x, word y) {
    word got[12] = {0}, want[12] = {0};
    bool moves = y > 9;
    word a = x;
    want[0] = x * 3 + (moves ? x + 5 : y);
    a = moves ? x + 5 : x;
    want[1] = a;
    word right = moves ? y + 1 : y;
    bool less = a < right;
    if (moves) a = y;
    want[2] = less ? a + 1 : a;
    a = blend(a, a);
    a = drift(a, y);
    a = drift(y, a);
    for (word i = 0; i < 5; i++) a = blend(a, i);
    want[3] = a;
    want[4] = moves ? a : y;
    want[moves ? 7 : 6] = x;
    want[9] = moves ? a : y;
    want[moves ? 10 : 8] = blend(y, a);
    hirsel_core_alias(got, x, y);
    for (word i = 0; i < 12; i++) assert(got[i] == want[i]);
}

static void clobbers(word x, word y, word n) {
    word at[16], was[16];
    for (word i = 0; i < 16; i++) at[i] = was[i] = i * BEFORE;
    if (n & 1) at[0] = was[0] = x;
    word a = x + 1, b = y ^ x, shifted = (a << (n & 63)) + (b >> (n & 31));
    word whole = shifted / 1000 + b / 7, wide = whole * a + b * y;
    word seen = was[0], added = was[1], kept = was[2];
    if (seen == x) was[0] = y;
    was[1] += b;
    was[2] |= a;
    memcpy(was + 5, was, 24);
    memcpy(was + 8, was + 5, n & 15);
    memset(was + 10, 0, n & 7);
    word after = (((((a * 3 + b) * 3 + shifted) * 3 + whole) * 3 + wide) * 3 + seen) * 3 + added;
    after = after * 3 + kept + a + b + (x ^ y) + n;
    word called = was[3] += 1000;
    word want = after * 3 + called + a * 5 + b * 7 + shifted + whole + wide + seen + added + kept + x + y + n;
    assert(hirsel_core_clobbers(at, x, y, n, change) == want);
    assert(!memcmp(at, was, sizeof at));
}

static void atomics(word x, word y) {
    word at[2] = {AFTER, x};
    assert(hirsel_core_fetch(at, x, y) == AFTER * 3 + y && at[0] == (AFTER | x));
    assert(hirsel_core_swap(at + 1, x, y) == x * 3 + y && at[1] == x + 1);
    assert(hirsel_core_swap(at + 1, x, y) == (x + 1) * 3 + y && at[1] == x + 1);
}

static void update(word x) {
    word at[14], want[14];
    for (word i = 0; i < 14; i++) at[i] = want[i] = (i + 1) * BEFORE;
    want[0] += x;
    want[1] -= 0x7f;
    want[2] &= ~(word)0x7f;
    want[3] ^= x;
    want[4] |= 0x80;
    want[5] += UINT64_C(1) << 32;
    want[6] = want[5] - x;
    want[7] *= x;
    want[8] = x - want[8];
    want[9] = (want[9] & ~(word)UINT32_MAX) | (uint32_t)(want[9] + x);
    want[10] = (uint32_t)want[10] + x;
    want[11] += x - 3;
    want[12] += x;
    assert(hirsel_core_update(at, x) == want[12]);
    assert(!memcmp(at, want, sizeof at));
}

static void operands(void) {
    once();
    for (word i = 0; i < COUNT; i++) {
        assert(hirsel_core_itself(EDGES[i]) == (1 | 8 | 32));
        for (word j = 0; j < COUNT; j++) {
            rank(EDGES[i], EDGES[j]);
            fold(EDGES[i], EDGES[j]);
            alias(EDGES[i], EDGES[j]);
            clobbers(EDGES[i], EDGES[j], i * 7 + j);
            atomics(EDGES[i], EDGES[j]);
        }
        update(EDGES[i]);
    }
}

typedef struct { uint32_t a; int16_t b; _Bool d; uint32_t e; } Mixed;
typedef struct { uint16_t a, b; } Halves;
typedef struct { uint32_t a; word b; } Uneven;
extern Mixed hirsel_core_ordered(word (*)(void));
extern Halves hirsel_core_flip_halves(Halves);
extern Uneven hirsel_core_flip_uneven(Uneven);

static word next(void) {
    static word count;
    return ++count;
}

#define CHECK_RECORD_WIDTH(id, n) do { \
    typedef struct { uint8_t bytes[n]; } Record; \
    extern Record hirsel_core_record##id(uint8_t, uint8_t); \
    extern Record hirsel_core_get##id(const uint8_t *); \
    extern void hirsel_core_set##id(uint8_t *, Record); \
    uint8_t *p = end - n; \
    p[-1] = 0x6d; \
    pattern(p, n, 255 - a); \
    Record read = hirsel_core_get##id(p); \
    for (unsigned i = 0; i < n; ++i) assert(read.bytes[i] == (uint8_t)(i * 7 + 255 - a)); \
    Record value = hirsel_core_record##id(a, 255 - a); \
    hirsel_core_set##id(p, value); \
    assert(p[-1] == 0x6d); \
    for (unsigned i = 0; i < n; ++i) { \
        assert(value.bytes[i] == (i % 2 ? 255 - a : a)); \
        assert(p[i] == value.bytes[i]); \
    } \
} while (0)
#define CHECK_RECORD(n) CHECK_RECORD_WIDTH(n, n)

static void record_widths(void) {
    uint8_t *end = ledge() + ROOM;
    for (unsigned a = 0; a < 256; ++a) {
        CHECK_RECORD(1);  CHECK_RECORD(2);  CHECK_RECORD(3);  CHECK_RECORD(4);
        CHECK_RECORD(5);  CHECK_RECORD(6);  CHECK_RECORD(7);  CHECK_RECORD(8);
        CHECK_RECORD(9);  CHECK_RECORD(10); CHECK_RECORD(11); CHECK_RECORD(12);
        CHECK_RECORD(13); CHECK_RECORD(14); CHECK_RECORD(15); CHECK_RECORD(16);
        CHECK_RECORD_WIDTH(_nested, 2);
    }
    assert(munmap(end - PAGE, 2 * PAGE) == 0);
}

static void records(void) {
    record_widths();
    Mixed m = hirsel_core_ordered(next);
    assert(m.a == 1 && m.b == -2 && m.d && m.e == 4);
    Halves h = hirsel_core_flip_halves((Halves){NARROW16, 7});
    assert(h.a == 7 && h.b == NARROW16);
    Uneven u = hirsel_core_flip_uneven((Uneven){NARROW32, BEFORE});
    assert(u.a == (uint32_t)BEFORE && u.b == NARROW32);
}

static void matrix(void) {
    moves();
    records();
    quotients();
    operands();
    GUARDED(Receiver, self);
    GUARDED(Context, ctx);
    self.value = (Receiver){BEFORE, &ctx.value, hirsel_core_reply};
    ctx.value = (Context){&self.value, 0, 0};
    GUARDED(Triple, r);
    r.value = hirsel_core_crowded(&self.value, &ctx.value, crowded,
        101, 0.25, 102, 1.25, 103, 2.25, 104, 3.25, 105, 4.25,
        106, 5.25, 107, 6.25, 108, 7.25, 109, 8.25, 110, 9.25);
    CHECK(r);
    CHECK(self);
    CHECK(ctx);
    assert(ctx.value.calls == 1 && ctx.value.replies == 1 && ctx.value.receiver == &self.value);
    assert(self.value.context == &ctx.value && self.value.callback == hirsel_core_reply);
    assert(self.value.cookie == BEFORE && r.value.first == (word)&ctx.value);
    assert(r.value.second == BEFORE && r.value.third == ((word)&self.value ^ AFTER));
    GUARDED(Pair, pair);
    pair.value = hirsel_core_words(words, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10);
    CHECK(pair);
    assert(pair.value.first == AFTER && pair.value.second == BEFORE);
    pair.value = hirsel_core_held(held, BEFORE, AFTER);
    CHECK(pair);
    assert(pair.value.first == AFTER && pair.value.second == BEFORE);
    GUARDED(Four, q);
    q.value = hirsel_core_reals(reals, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5, 8.5, 9.5, 10.5);
    CHECK(q);
    assert(q.value.a == 1.5 && q.value.b == 4.5 && q.value.d == 7.5 && q.value.e == 10.5);
    q.value = hirsel_core_quads(quads, (Four){1, 2, 3, 4}, 4.5, (Four){5, 6, 7, 8}, 9.5);
    CHECK(q);
    assert(q.value.a == 4 && q.value.b == 7 && q.value.d == 4.5 && q.value.e == 9.5);
    GUARDED(Five, v);
    v.value = hirsel_core_five(five, (Five){1, 2, 3, 4, 5});
    CHECK(v);
    assert(v.value.a == 12 && v.value.b == 13 && v.value.d == 14 && v.value.e == 15 && v.value.f == 11);
    GUARDED(Singles, s);
    s.value = hirsel_core_singles(singles, (Singles){1, 2, 3});
    CHECK(s);
    assert(s.value.a == 5 && s.value.b == 6 && s.value.d == 4);
    q.value = hirsel_core_spill(spill, 1, 2, 3, 4, 5, 6, 7, (Singles){1, 2, 3}, 8.5, AFTER);
    CHECK(q);
    assert(q.value.a == 8.5 && q.value.b == 7 && q.value.d == 1 && q.value.e == 2);
    pair.value = hirsel_core_straddle(straddled, 21, 22, 23, 24, (Pair){25, 26}, 27,
                                      NARROW32, NARROW16, NARROW8);
    CHECK(pair);
    assert(pair.value.first == (NARROW32 ^ NARROW16 ^ NARROW8) && pair.value.second == 1053);
    GUARDED(Triple, t);
    t.value = (Triple){40, 41, 42};
    r.value = hirsel_core_exhaust(exhausted, 31, 32, 33, 34, 35, 36, (Pair){37, 38}, 39, t.value);
    CHECK(r);
    CHECK(t);
    assert(t.value.first == 40 && t.value.second == 41 && t.value.third == 42);
    assert(r.value.first == 67 && r.value.second == 80 && r.value.third == 1039);
}

#ifdef ABI_MATRIX_ONLY
int main(void) {
    matrix();
    return 0;
}
#else
#include <errno.h>
#include <linux/io_uring.h>
#include <linux/sched.h>
#include <math.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stddef.h>
#include <stdlib.h>
#include <sys/epoll.h>
#include <sys/socket.h>

typedef struct { word ptr, size; } Resize;
typedef struct { word ptr, size, owner; } Allocation;
extern int32_t hirsel_core_cross(int32_t);
extern int32_t hirsel_core_dispatch(int32_t (*)(int32_t), int32_t);
extern Resize hirsel_core_resize(Resize, word);
extern Allocation hirsel_core_allocate(Allocation, word);
extern word hirsel_core_step(int32_t, struct epoll_event *, word);
extern struct epoll_event hirsel_core_event(struct epoll_event);
extern void hirsel_core_layout(word *);
extern word hirsel_core_scratch(uint8_t *);
extern word hirsel_core_errno(void);
extern word hirsel_core_sys_errno(int64_t);
extern int64_t hirsel_core_narrow(int8_t, int16_t, int32_t, bool, uint8_t, uint16_t, uint32_t);
extern double hirsel_core_real(float, double, int32_t);
extern bool hirsel_core_less(double, double);
extern word hirsel_core_context(void);
extern void hirsel_core_install(word);
extern void hirsel_core_switch(word *, word);

typedef struct { int32_t (*run)(int32_t); } Ops;
extern int32_t hirsel_core_table(const Ops *, int32_t);
extern float hirsel_core_mixed(word, word, word, word, word, Resize, word,
                               double, double, double, double, double, double, double, double, double);
float mixed(word a, word b, word c, word d, word e, Resize p, word f,
            double g, double h, double i, double j, double k, double l, double m, double n, double o) {
    assert(a == 1 && b == 2 && c == 3 && d == 4 && e == 5 && p.ptr == 6 && p.size == 7 && f == 8);
    assert(g == 9 && h == 10 && i == 11 && j == 12 && k == 13 && l == 14 && m == 15 && n == 16 && o == 17);
    return 17.5f;
}

static int32_t twice(int32_t x) { return x * 2; }
Allocation allocate(Allocation p, word n) {
    assert(p.ptr == 1 && p.size == 2 && p.owner == 3 && n == 4);
    return (Allocation){n, p.ptr, p.size};
}
int32_t fail_call(int32_t x) {
    assert(x == -7);
    errno = EAGAIN;
    return -1;
}
double real_op(float a, double b, int32_t n) {
    assert(a == 3.5f && b == 4.25 && n == -3);
    return a + b + n;
}

static void *thread(void *unused) {
    assert(hirsel_core_context() == 0);
    hirsel_core_install(87);
    assert(hirsel_core_context() == 87);
    return unused;
}

static word initial, suspended;
static volatile int stage;
static _Alignas(16) word other[8192];
static void secondary(void) {
    volatile word local = 17;
    assert((word)&local >= (word)other && (word)&local < (word)(other + 8192));
    stage = 1;
    hirsel_core_switch(&suspended, initial);
    assert(stage == 2 && local == 17);
    stage = 3;
    hirsel_core_switch(&suspended, initial);
    abort();
}

typedef struct __attribute__((packed)) { uint8_t a; uint16_t b; uint8_t d; } Loose;
extern Loose hirsel_core_loose(uint8_t, uint16_t, uint8_t);

int main(void) {
    matrix();
    GUARDED(Loose, loose);
    loose.value = hirsel_core_loose(NARROW8, NARROW16, 7);
    CHECK(loose);
    assert(loose.value.a == NARROW8 && loose.value.b == NARROW16 && loose.value.d == 7);
    assert(hirsel_core_cross(-4) == -3);
    assert(hirsel_core_dispatch(twice, -9) == -18);
    assert(hirsel_core_table(&(Ops){twice}, -8) == -16);
    assert(hirsel_core_mixed(1,2,3,4,5,(Resize){6,7},8,9,10,11,12,13,14,15,16,17) == 17.5f);
    Resize r = hirsel_core_resize((Resize){45, 99}, 7);
    assert(r.ptr == 45 && r.size == 106);
    Allocation a = hirsel_core_allocate((Allocation){1,2,3}, 4);
    assert(a.ptr == 4 && a.size == 1 && a.owner == 2);
    const word layouts[] = {
        sizeof(struct epoll_event), offsetof(struct epoll_event, data), _Alignof(struct epoll_event),
        sizeof(struct sockaddr_in), sizeof(struct msghdr), offsetof(struct msghdr, msg_flags),
        sizeof(struct clone_args), sizeof(struct io_uring_sqe), offsetof(struct io_uring_sqe, user_data),
    };
    word observed[sizeof layouts / sizeof *layouts] = {0};
    hirsel_core_layout(observed);
    assert(!memcmp(layouts, observed, sizeof layouts));
    struct epoll_event e = {0};
    word token = UINT64_C(0xaabbccddeeff1234);
    assert(hirsel_core_step(4, &e, token) == token && e.events == 5 && e.data.u64 == token);
    assert(hirsel_core_step(-9, &e, token) == (word)-9);
    e = hirsel_core_event(e);
    assert(e.events == 6 && e.data.u64 == token + 2);
    uint8_t buf[48];
    memset(buf, 255, sizeof buf);
    assert(hirsel_core_scratch(buf) == 77 && buf[47] == 77);
    for (size_t i = 0; i < 47; i++) assert(buf[i] == 0);
    assert(hirsel_core_errno() == EAGAIN);
    assert(hirsel_core_sys_errno(-4096) == 0 && hirsel_core_sys_errno(-4095) == 4095);
    assert(hirsel_core_sys_errno(-1) == 1 && hirsel_core_sys_errno(104) == 0);
    assert(hirsel_core_narrow(127, -400, -55, true, 250, 60000, UINT32_MAX)
        == INT64_C(-128) - 400 - 55 + 250 + 60000 + UINT32_MAX);
    assert(hirsel_core_narrow(0,0,0,false,0,0,0) == -1);
    assert(hirsel_core_real(1.75f, 4.25, -3) == 6.25);
    assert(hirsel_core_less(-0.2, 0) && !hirsel_core_less(NAN, 1));
    hirsel_core_install(11);
    pthread_t t;
    assert(!pthread_create(&t, NULL, thread, NULL) && !pthread_join(t, NULL));
    assert(hirsel_core_context() == 11);
    other[8190] = (word)secondary;
    hirsel_core_switch(&initial, (word)&other[8184]);
    assert(stage == 1);
    stage = 2;
    hirsel_core_switch(&initial, suspended);
    assert(stage == 3);
}
#endif
