#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { uint8_t *data; Word len, cap; } Bytes;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_secret_seal(Word, Bytes *, Bytes *, Word);
extern void hirsel_core_secret_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern bool hirsel_core_step_enter(Word, Word, Word);
extern Word hirsel_core_step_remaining(Word);
extern void hirsel_core_step_leave(Word);

enum { HOLD = 24575, SIZE = 30001 };
static uint8_t input[SIZE], want[SIZE], storage[SIZE];
static unsigned runs;

static Word seal(Word ctx, const void *data, Word n, const char *policy) {
    static uint8_t copy[8192];
    memcpy(copy, data, n);
    Outcome r = hirsel_core_secret_seal(ctx, &(Bytes){copy, n, 0},
                                        &(Bytes){(uint8_t *)policy, strlen(policy), 0}, 0);
    assert(!r.error && !r.status && r.value);
    return r.value;
}

static Word ok(Outcome r) {
    assert(!r.error && !r.status && !r.kind && !r.written);
    return r.value;
}

static void refused(Outcome r, Word error, Word requested, Word available) {
    assert(!r.status && r.error == error && r.value == requested && r.written == available);
}

static Outcome make(Word ctx, Word secret) { return hirsel_core_host_io(ctx, 236, secret, 0, 8, 7); }
static Outcome add(Word ctx, Word r, Word secret) { return hirsel_core_host_io(ctx, 236, r, secret, 9, 7); }
static void drop(Word ctx, Word r) { ok(hirsel_core_host_io(ctx, 236, r, 0, 12, 7)); }

static Outcome feed(Word ctx, Word r, uint8_t *data, Word n, Bytes *out) {
    Bytes chunk = {data, n, 0};
    Bytes *args[] = {&chunk, out};
    return hirsel_core_host_io(ctx, 236, r, (Word)args, 10, 7);
}

static Outcome finish(Word ctx, Word r, Bytes *out) {
    return hirsel_core_host_io(ctx, 236, r, (Word)out, 11, 7);
}

static void stream(Word ctx, Word r, Word n, Word frame, Word size) {
    Bytes out = {storage, 0, SIZE};
    memset(storage, 0xa5, sizeof storage);
    for (Word at = 0; at < n; at += frame) {
        Word before = out.len;
        Word got = ok(feed(ctx, r, input + at, n - at < frame ? n - at : frame, &out));
        assert(out.len == before + got);
    }
    Word before = out.len, got = ok(finish(ctx, r, &out));
    assert(out.len == before + got && out.len == size && !memcmp(storage, want, size));
    runs++;
}

static Word filled;
static void pad(Word until) {
    static const char text[] = "The quick brown fox jumps over the lazy dog. ";
    for (; filled < until; filled++) input[filled] = text[filled % 45];
}
static void text(const char *s, Word n) { memcpy(input + filled, s, n); filled += n; }

// Replace each literal in order, left to right, over the whole buffer.
static Word replaced(const char *const *needles, const Word *sizes, unsigned count) {
    static uint8_t other[SIZE];
    Word n = filled;
    memcpy(want, input, n);
    for (unsigned k = 0; k < count; k++) {
        Word m = 0;
        for (Word i = 0; i < n;) {
            if (n - i >= sizes[k] && !memcmp(want + i, needles[k], sizes[k])) {
                memcpy(other + m, "***", 3);
                m += 3, i += sizes[k];
            } else other[m++] = want[i++];
        }
        memcpy(want, other, n = m);
    }
    return n;
}

// Spellings written by hand. The 14 Base64 characters are those "open sesame"
// decides after "Aladdin:" (RFC 7617 section 2). JSON of byte 1 is \u0001.
static void spellings(Word ctx) {
#define TEXT(s) s, sizeof s - 1
    static const char first[] = "k9\"p&q<r>'s t\x01", second[] = "'tr1m-me-0'\nline-two-77\r\nshort";
    Word s1 = seal(ctx, TEXT(first), "redact(64)"), s2 = seal(ctx, TEXT(second), "mac redact(64)");
    Word s3 = seal(ctx, TEXT("open sesame"), "redact(64)");
    Word r = ok(make(ctx, s1));
    assert(ok(add(ctx, r, s2)) == 2 && ok(add(ctx, r, s3)) == 3);
    static const char *const needles[] = {
        "k9\"p&q<r>'\\''s t\x01", "k9&quot;p&amp;q&lt;r&gt;&apos;s t\x01",
        "k9%22p%26q%3Cr%3E%27s%20t%01", "k9\\\"p&q<r>'s t\\u0001", first,
        "'tr1m-me-0'", "tr1m-me-0", "line-two-77", "vcGVuIHNlc2FtZ", "open sesame"};
    Word sizes[10];
    for (unsigned i = 0; i < 10; i++) sizes[i] = strlen(needles[i]);
    filled = 0;
    text(TEXT(first));
    for (unsigned i = 0; i < 10; i++) {
        text(needles[i], sizes[i]);
        pad(100 * (i + 1));
    }
    text(first, sizeof first - 2);
    pad(1100);
    text(TEXT("short"));
    pad(24570);
    text(TEXT(first));
    pad(SIZE - 11);
    text(TEXT("open sesame"));
    assert(filled == SIZE);
    Word n = replaced(needles, sizes, 10);
    stream(ctx, r, SIZE, 1, n);
    stream(ctx, r, SIZE, 977, n);
    stream(ctx, r, SIZE, SIZE, n);
    drop(ctx, r);
    refused(finish(ctx, r, &(Bytes){storage, 0, SIZE}), 1, 0, 0);

    // JSON's short escapes, and the hexadecimal one with a letter.
    Word controls = seal(ctx, TEXT("a\b\t\f\\b\x1f"), "redact(9)");
    r = ok(make(ctx, controls));
    filled = 0;
    text(TEXT("<a\\b\\t\\f\\\\b\\u001f>"));
    memcpy(want, "<***>", 5);
    stream(ctx, r, filled, 3, 5);
    drop(ctx, r);
    hirsel_core_secret_drop(ctx, controls);
    hirsel_core_secret_drop(ctx, s1);
    hirsel_core_secret_drop(ctx, s2);
    hirsel_core_secret_drop(ctx, s3);
}

static uint32_t seed = 1;
static uint32_t draw(uint32_t n) {
    seed = seed * 1664525 + 1013904223;
    return (seed >> 16) % n;
}

// An 8192-byte line has the pieces 0..4096, 4090..8186 and 8180..8192. Whole,
// it is one *** raw and as JSON. Each piece also hides alone.
static void pieces(Word ctx) {
    static char secret[8200];
    for (Word i = 0; i < 8200; i++) secret[i] = 'a' + draw(26);
    secret[4092] = '"';
    Word s = seal(ctx, secret, 8192, "redact(8192)"), r = ok(make(ctx, s));
    filled = 0;
    text(TEXT("<"));
    text(secret, 8192);
    text(TEXT("><"));
    text(secret, 4092);
    text(TEXT("\\"));
    text(secret + 4092, 4100);
    text(TEXT("><"));
    text(secret, 4096);
    text(TEXT("><"));
    text(secret + 4090, 4096);
    text(TEXT(">"));
    memcpy(want, "<***><***><***><***>", 20);
    stream(ctx, r, filled, 1021, 20);
    filled = 0;
    text(TEXT("<"));
    text(secret, 4095);
    text(TEXT(">"));
    memcpy(want, input, filled);
    stream(ctx, r, filled, 4097, filled);
    drop(ctx, r);
    hirsel_core_secret_drop(ctx, s);
}

// Over the letters a and b only raw needles can occur, so the expected text
// comes from testing every needle at every position.
static void overlaps(Word ctx) {
    static Word reach[SIZE];
    for (unsigned round = 0; round < 60; round++) {
        uint8_t needle[4][24];
        Word sizes[4], ids[4], r = 0, n = round < 56 ? 400 : 26000;
        for (unsigned k = 0; k < 4; k++) {
            sizes[k] = 6 + draw(k == 3 ? 18 : 4);
            for (Word i = 0; i < sizes[k]; i++) needle[k][i] = 'a' + (round % 2 ? !draw(6) : draw(2));
            ids[k] = seal(ctx, needle[k], sizes[k], "redact(24)");
            if (k) assert(ok(add(ctx, r, ids[k])) == k + 1);
            else r = ok(make(ctx, ids[0]));
        }
        for (Word i = 0; i < n; i++) input[i] = 'a' + (round % 2 ? !draw(6) : draw(2));
        for (Word i = 0; i < n; i++) {
            reach[i] = 0;
            for (unsigned k = 0; k < 4; k++)
                if (n - i >= sizes[k] && !memcmp(input + i, needle[k], sizes[k]) && reach[i] < i + sizes[k])
                    reach[i] = i + sizes[k];
        }
        Word m = 0;
        for (Word i = 0; i < n;) {
            if (!reach[i]) { want[m++] = input[i++]; continue; }
            Word end = reach[i];
            for (Word j = i; j < end; j++) if (reach[j] > end) end = reach[j];
            memcpy(want + m, "***", 3);
            m += 3, i = end;
        }
        stream(ctx, r, n, 1 + draw(300), m);
        drop(ctx, r);
        for (unsigned k = 0; k < 4; k++) hirsel_core_secret_drop(ctx, ids[k]);
    }
}

// A release follows from byte counts alone. redact(64) has 25 * 64 needle
// bytes: 100 steps and 25 * 1600 + 1024 + 24576 = 65600 charged bytes.
static void public_counts(Word ctx) {
    static const char a[] = "alpha-secret-AAAA-0001";
    Word s = seal(ctx, TEXT(a), "redact(64)"), wide = seal(ctx, TEXT("wide-secret"), "redact(4090)");
    Word shorts = seal(ctx, TEXT("five5\nfive5\r"), "redact(64)"), other = seal(ctx, TEXT(a), "mac");
    refused(make(ctx, other), 1, 0, 0);
    assert(hirsel_core_limit_enter(ctx, 65599).ptr);
    refused(make(ctx, s), 4, 65600, 65599);
    refused(make(ctx, shorts), 4, 65600, 65599);
    hirsel_core_limit_exit(ctx);
    assert(hirsel_core_limit_enter(ctx, 65600 + 40000).ptr);
    refused(make(ctx, shorts), 2, 0, 0);
    Word bound1[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound1, 200));
    Word r = ok(make(ctx, s));
    refused(add(ctx, r, other), 1, 0, 0);
    refused(add(ctx, r, shorts), 2, 0, 0);
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    // One piece boundary: 625 * (4090 + 6).
    refused(add(ctx, r, wide), 4, 2560000, 40000);

    filled = 0;
    while (filled < 25500) {
        pad(filled + 479);
        text(a, 21);
    }
    pad(26000);
    Bytes out = {storage, 0, SIZE}, small = {storage, 0, 16};
    Word bound2[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound2, 1 + 1536));
    assert(!ok(feed(ctx, r, input, 1, &out)));
    refused(add(ctx, r, s), 2, 0, 0);
    assert(!ok(feed(ctx, r, input + 1, HOLD - 1, &out)));
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    small.cap = 9;
    refused(feed(ctx, r, input + HOLD, 10, &small), 4, 10, 9);
    assert(!small.len && ok(feed(ctx, r, input + HOLD, 10, &out)) == 10);
    assert(ok(feed(ctx, r, input + HOLD + 10, 26000 - HOLD - 10, &out)) == 26000 - HOLD - 10);
    small.cap = HOLD - 1;
    refused(finish(ctx, r, &small), 4, HOLD, HOLD - 1);
    assert(ok(finish(ctx, r, &out)) == HOLD && out.len == 26000 && !memcmp(storage, input, 26000));
    assert(!ok(finish(ctx, r, &out)));

    assert(ok(add(ctx, r, s)) == 2);
    Allocation full = hirsel_core_limit_enter(ctx, 1);
    assert(!full.ptr && !full.available);
    drop(ctx, r);
    assert(hirsel_core_limit_enter(ctx, 65600 + 40000).ptr);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
    // The run end frees this one.
    assert(ok(make(ctx, s)));
    runs++;
}

static uint8_t guest(Word ctx, Word out, Word in) {
    (void)out, (void)in;
    spellings(ctx);
    pieces(ctx);
    overlaps(ctx);
    public_counts(ctx);
    return 0;
}

int main(void) {
    Word input[40] = {64 * 1024 * 1024};
    assert(!hirsel_core_os_run(input, 0, guest) && runs == 67);
    puts("Direct redaction spellings, pieces, overlaps, release schedule, charges and steps passed");
}
