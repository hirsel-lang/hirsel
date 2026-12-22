#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { unsigned char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_cred_fetch(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Word hirsel_core_secret_share(Word, Word);
extern void hirsel_core_secret_drop(Word, Word);
extern Outcome hirsel_core_secret_derive_hmac_sha256(Word, Word, Buffer *, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_jws_hmac_sign(Word, Word, Buffer *, unsigned char *, Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);

#define TEXT(s) {(unsigned char *)(s), sizeof(s) - 1, 0}
#define RIGHTS "HIRSEL_SECRET_RIGHTS"
#define FETCH(h) hirsel_core_host_io(ctx, 223, (h), (Word)args, 0, 42)
#define DOC(t, e) "{\"AccessKeyId\":\"ID\",\"SecretAccessKey\":\"fixture-key\",\"Token\":\"" t "\",\"Expiration\":\"" e "\"}"
static const char fixed[] = DOC("", "never");
static const char session[] = " { \"Expiration\" : \"2028-02-29T12:34:56Z\", \"Token\":\"abc\",\n"
    "\"SecretAccessKey\":\"fixture-key\",\"AccessKeyId\":\"ID\" } ";
static const char *document;

static void check_key(Word ctx, Word key) {
    Buffer prefix = TEXT("AWS4"), date = TEXT("date"), mac = TEXT("mac"), msg = TEXT("payload");
    unsigned char tag[64];
    // HMAC(HMAC("AWS4" || fixture, "date"), "payload")
    const char expected[] = "6ba8d7a1314f9f31ced966090fb072640460a271d0745a985f4ed3272e7aa7d4";
    assert(hirsel_core_secret_jws_hmac_sign(ctx, key, &msg, tag, 0, 0).error == 1);
    Outcome child = hirsel_core_secret_derive_hmac_sha256(ctx, key, &prefix, &date, &mac, 0);
    assert(!child.status && !child.error && child.value);
    Outcome signed_tag = hirsel_core_secret_jws_hmac_sign(ctx, child.value, &msg, tag, 0, 0);
    assert(!signed_tag.status && !signed_tag.error);
    for (unsigned i = 0; i < 32; ++i) {
        unsigned char byte;
        assert(sscanf(expected + 2 * i, "%2hhx", &byte) == 1 && tag[i] == byte);
    }
    hirsel_core_secret_drop(ctx, child.value);
}

static uint8_t cancelled(Word ctx, Word *out, Word *input) {
    (void)out;
    unsigned char a[8] = "a", b[8] = "b";
    Buffer id = {a, 1, 8}, token = {b, 1, 8};
    Word args[] = {(Word)&id, (Word)&token, 0, 0, 0};
    Outcome r = FETCH(*input);
    assert(r.status == 1 && !r.value && !r.error && !r.written);
    assert(id.len == 1 && token.len == 1 && !a[1] && !b[1]);
    return r.status;
}

static Word seat(Word, uint8_t);

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(!getenv(RIGHTS) && !seat(ctx, 4) && !seat(ctx, 5));
    Word cred = hirsel_core_entry_grant(cfg, 14, 0);
    unsigned char a[8] = "a", b[8] = "b";
    Buffer id = {a, 1, 8}, token = {b, 1, 8};
    Word args[] = {(Word)&id, (Word)&token, 0, 0, 0};
    assert(FETCH(15).error == 6 && FETCH(3).error == 6);
    if (!document) {
        assert(!cred && FETCH(24).error == 6);
        return 0;
    }
    assert(cred && !hirsel_core_secret_share(ctx, cred));
    if (document != fixed && document != session) {
        Outcome r = FETCH(cred);
        assert(!r.status && r.error == 5 && !r.value && !r.written);
        assert(id.len == 1 && token.len == 1 && !a[1] && !b[1]);
        return 0;
    }
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &cred, cancelled, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    hirsel_core_cancel(ctx, s.task);
    Word value = 0;
    Join j = hirsel_core_join(ctx, s.task, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);

    assert(hirsel_core_host_io(ctx, 223, cred, (Word)args, 1, 0).error == 6);
    args[2] = 1;
    assert(FETCH(cred).error == 6);
    args[3] = hirsel_core_entry_grant(cfg, 2, 0);
    Outcome r = FETCH(cred);
    assert(!r.status && r.error == 2 && !r.value && r.written == 6);
    args[2] = document == session;
    args[4] = UINT64_MAX;
    Word n = document == session ? 3 : 0;
    id.cap = 2;
    r = FETCH(cred);
    assert(!r.status && r.error == 1 && r.value == 2 && r.written == n);
    id.cap = (1UL << 62) | 1; // loaded literal
    assert(FETCH(cred).error == 1);
    id.cap = 3;
    token.cap = n;
    if (n) {
        r = FETCH(cred);
        assert(r.error == 1 && r.value == 2 && r.written == n);
    }
    token.cap = n + 1;
    assert(hirsel_core_limit_enter(ctx, 31).ptr);
    r = FETCH(cred);
    assert(!r.status && r.error == 7 && r.value == 32 && r.written == 31);
    hirsel_core_limit_exit(ctx);
    assert(id.len == 1 && token.len == 1 && !a[1] && !b[1]);

    assert(hirsel_core_limit_enter(ctx, 32).ptr);
    Word last = 0;
    for (unsigned i = 0; i < 2; ++i) {
        r = FETCH(cred);
        assert(!r.status && !r.error && r.value && r.value != last && r.value != cred);
        assert(r.written == (n ? UINT64_C(1835440496000000000) : UINT64_MAX));
        assert(id.len == 3 && !memcmp(a, "aID", 3));
        assert(token.len == n + 1 && !memcmp(b, "babc", n + 1));
        last = r.value;
        id.len = token.len = 1;
        assert(FETCH(last).error == 6 && hirsel_core_secret_share(ctx, last) == last);
        hirsel_core_secret_drop(ctx, last);
        assert(FETCH(cred).error == 7);
        hirsel_core_secret_drop(ctx, last);
        assert(!hirsel_core_secret_share(ctx, last));
    }
    hirsel_core_limit_exit(ctx);
    r = hirsel_core_cred_fetch(ctx, cred, &id, &token, 0, 0, 0, 42);
    assert(!r.status && !r.error && r.value != last);
    check_key(ctx, r.value);
    hirsel_core_secret_drop(ctx, r.value);
    return 0;
}

static int rights(const char *doc, Word label, const char *policy, int extra) {
    unsigned char row[512] = {1};
    uint16_t k = 3;
    uint32_t n = strlen(doc);
    assert(n < sizeof row - 18);
    memcpy(row + 1, &label, 8);
    memcpy(row + 9, &k, 2);
    memcpy(row + 11, policy, k);
    memcpy(row + 14, &n, 4);
    memcpy(row + 18, doc, n);
    int fds[2];
    assert(!pipe(fds) && fds[0] > 2);
    assert(write(fds[1], row, 18 + n) == (ssize_t)(18 + n));
    if (extra) assert(write(fds[1], row + 1, 17 + n) == (ssize_t)(17 + n));
    assert(!close(fds[1]));
    char designation[64];
    snprintf(designation, sizeof designation, "%d:%d", getppid(), fds[0]);
    assert(!setenv(RIGHTS, designation, 1));
    document = doc;
    return fds[0];
}

static uint8_t unreachable(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    abort();
}

static Word seat(Word ctx, uint8_t mode) {
    Outcome r = hirsel_core_host_io(ctx, 242, 0, 0, mode, 0);
    assert(!r.status && !r.error && !r.written);
    return r.value;
}

static const char *coords[] = {"https://bucket.invalid", "auto", "example", "fleet/", "6a6f62", "1"};
static int texts;
static uint8_t controller(Word ctx, Word cfg, Word out) {
    (void)out;
    Word control = hirsel_core_entry_grant(cfg, 14, 0), bucket = seat(ctx, 5);
    assert(control && bucket && control != bucket && seat(ctx, 4) == 2);
    assert(!hirsel_core_host_io(ctx, 242, 1, 0, 5, 0).value);
    for (Word i = 0; i < (Word)texts; ++i) {
        size_t n = strlen(coords[i]);
        assert(hirsel_core_host_io(ctx, 243, 35, i, 1, 0).value == n);
        for (size_t j = 0; j <= n; ++j)
            assert(hirsel_core_host_io(ctx, 243, 36, i << 32 | j, 1, 0).value == (Word)coords[i][j]);
    }
    for (Word i = texts; i < 9; ++i) {
        assert(!hirsel_core_host_io(ctx, 243, 35, i, 1, 0).value);
        assert(!hirsel_core_host_io(ctx, 243, 36, i << 32, 1, 0).value);
    }
    for (int i = 0; i < 2; ++i) {
        unsigned char a[16], b[16];
        Buffer id = {a, 0, 16}, token = {b, 0, 16};
        Word args[] = {(Word)&id, (Word)&token, 0, 0, 0};
        Outcome r = FETCH(i ? bucket : control);
        assert(!r.status && !r.error && r.value);
        assert(id.len == 2 && !memcmp(a, i ? "WK" : "ID", 2));
        hirsel_core_secret_drop(ctx, r.value);
    }
    return 0;
}

typedef struct { Word label; const char *policy, *text; Word claimed; } Record;
static size_t append(unsigned char *wire, size_t at, Record r) {
    uint16_t k = strlen(r.policy);
    uint32_t n = r.claimed ? r.claimed : strlen(r.text);
    Word label = 3UL << 32 | r.label;
    memcpy(wire + at, &label, 8);
    memcpy(wire + at + 8, &k, 2);
    memcpy(wire + at + 10, r.policy, k);
    memcpy(wire + at + 10 + k, &n, 4);
    memcpy(wire + at + 14 + k, r.text, strlen(r.text));
    return at + 14 + k + strlen(r.text);
}

static void fleet_rights(void) {
    Word params[][2] = {{1, 0}, {14, 0}}, net[11] = {0};
    Word names[] = {(Word)"net", 3, (Word)"credential", 10};
    Word row[] = {(Word)"credential", 10, (Word)"sealed:fleet_control_write", 26, (Word)"kdf", 3};
    Word input[40] = {1048576, [5]=2, [7]=(Word)params, [8]=2, [9]=(Word)net, [10]=1,
                      [25]=(Word)row, [26]=1};
    const char worker[] = "{\"AccessKeyId\":\"WK\",\"SecretAccessKey\":\"worker\",\"Token\":\"\",\"Expiration\":\"never\"}";
    static char job[2050];
    memset(job, 'a', 2049);
    const Record job_text = {12, "text", coords[4], 0}, opener = {15, "text", coords[5], 0};
    const Record extra[][2] = {
        {opener, job_text},
        {job_text, job_text},
        {opener, opener},
        {{15, "text", "2", 0}},
        {{12, "text", "", 0}},
        {{12, "text", job, 0}},
        {{12, "text", "\xff", 0}},
        {{12, "wrap", "6a", 0}},
        {{12, "text", "6a", 3}},
        {{12, "text", "6a", UINT32_MAX}},
        {{17, "text", "deployment", 0}, {18, "text", "tenant", 0}},
        {{0, "text", "https://other.invalid", 0}},
    };
    for (int test = 0; test < 7 + (int)(sizeof extra / sizeof *extra); ++test) {
        unsigned char wire[4096] = {2};
        size_t at = 1;
        for (Word i = 0; i < 2; ++i) {
            Word label = 5UL << 32 | (test == 1 ? 0 : i);
            memcpy(wire + at, &label, 8);
            memcpy(wire + at + 8, "\003\000kdf", 5);
            const char *doc = i && test != 2 ? worker : fixed;
            uint32_t n = strlen(doc);
            memcpy(wire + at + 13, &n, 4);
            memcpy(wire + at + 17, doc, n);
            at += 17 + n;
        }
        for (int i = 0; i < 4; ++i) {
            uint32_t n = strlen(coords[i]);
            memcpy(wire + at, &n, 4);
            memcpy(wire + at + 4, coords[i], n);
            at += 4 + n;
        }
        for (int i = 0; test >= 7 && i < 2 && extra[test - 7][i].text; ++i)
            at = append(wire, at, extra[test - 7][i]);
        texts = test == 7 ? 6 : 4;
        if (test == 3) --at;
        if (test == 4) ++at;
        row[3] = test == 5 ? 25 : 26;
        input[5] = test == 6 ? 0 : 2;
        int pair[2];
        assert(!pipe(pair) && write(pair[1], wire, at) == (ssize_t)at && !close(pair[1]));
        char env[64];
        snprintf(env, sizeof env, "%d:%d", getppid(), pair[0]);
        assert(!setenv(RIGHTS, env, 1));
        assert(hirsel_core_os_run(input, (Word)names, test && test != 7 ? unreachable : controller) == (test && test != 7 ? 103 : 0));
        assert(!getenv(RIGHTS) && fcntl(pair[0], F_GETFD) == -1 && errno == EBADF);
    }
}

int main(void) {
    fleet_rights();
    Word params[][2] = {{2, 0}, {14, 0}};
    Word names[] = {(Word)"clock", 5, (Word)"aws", 3};
    Word row[] = {(Word)"aws", 3, (Word)"sealed:TEST", 11, (Word)"kdf", 3};
    Word input[40] = {1048576, [5]=4, [7]=(Word)params, [8]=1};
    assert(!hirsel_core_os_run(input, (Word)names, exercise));
    input[8] = 2;
    input[5] |= 1UL << 14;
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    input[5] = 4;
    input[25] = (Word)row;
    input[26] = 1;
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    Word label = 5UL << 32;
    int fd = rights(fixed, label, "kdf", 0);
    char stale[64];
    snprintf(stale, sizeof stale, "%d:%d", getppid() + 1, fd);
    assert(!setenv(RIGHTS, stale, 1));
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    assert(!getenv(RIGHTS) && !close(fd));
    for (unsigned i = 0; i < 6; ++i) {
        fd = rights(fixed, label + (i == 0), i == 1 ? "mac" : "kdf", i == 2);
        if (i == 3) row[0] = (Word)"bad";
        if (i == 4) row[2] = (Word)"sealed:bad!";
        if (i == 5) row[4] = (Word)"mac";
        assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
        assert(!getenv(RIGHTS) && fcntl(fd, F_GETFD) == -1 && errno == EBADF);
        row[0] = (Word)"aws";
        row[2] = (Word)"sealed:TEST";
        row[4] = (Word)"kdf";
    }
    const char *docs[] = {fixed, session, "{}", DOC("abc", "never"), DOC("a\\b", "never"),
        DOC("abc", "2028-02-29T12:60:00Z"), DOC("abc", "2555-01-01T00:00:00Z"),
        "{\"AccessKeyId\":\"ID\",\"SecretAccessKey\":\"x\",\"Token\":\"\",\"Token\":\"\"}"};
    for (unsigned i = 0; i < sizeof docs / sizeof *docs; ++i) {
        fd = rights(docs[i], label, "kdf", 0);
        assert(!hirsel_core_os_run(input, (Word)names, exercise));
        assert(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    }
    puts("Sealed Cred launch, fetch, cancellation, Room, expiry, admission and opaque KDF passed");
    return 0;
}
