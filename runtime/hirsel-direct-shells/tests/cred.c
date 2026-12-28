#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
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
extern Outcome hirsel_core_provide_random_tape(Word, Buffer *, Word);
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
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
static int oversize;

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
    if (oversize || (document != fixed && document != session)) {
        Outcome r = FETCH(cred);
        assert(!r.status && r.error == (oversize ? 6 : 5) && !r.value && !r.written);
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
    uint16_t k = strlen(policy);
    uint32_t n = strlen(doc);
    assert(n + k < sizeof row - 15);
    memcpy(row + 1, &label, 8);
    memcpy(row + 9, &k, 2);
    memcpy(row + 11, policy, k);
    memcpy(row + 11 + k, &n, 4);
    memcpy(row + 15 + k, doc, n);
    n += k + 15;
    int fds[2];
    assert(!pipe(fds) && fds[0] > 2);
    assert(write(fds[1], row, n) == (ssize_t)n);
    if (extra) assert(write(fds[1], row + 1, n - 1) == (ssize_t)(n - 1));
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

static const char *coords[] = {"https://bucket.invalid", "auto", "example", "fleet/", "", "1"};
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

// RFC 8032 section 7.1 test 1.
static const unsigned char pkcs8[48] = {
    0x30,0x2e,0x02,0x01,0x00,0x30,0x05,0x06,0x03,0x2b,0x65,0x70,0x04,0x22,0x04,0x20,
    0x9d,0x61,0xb1,0x9d,0xef,0xfd,0x5a,0x60,0xba,0x84,0x4a,0xf4,0x92,0xec,0x2c,0xc4,
    0x44,0x49,0xc5,0x69,0x7b,0x32,0x69,0x19,0x70,0x3b,0xac,0x03,0x1c,0xae,0x7f,0x60};
static const char signer[] = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

typedef struct { Word label; const char *policy, *text; Word claimed; } Record;
static size_t append(unsigned char *wire, size_t at, Record r) {
    uint16_t k = strlen(r.policy);
    size_t size = r.text == (const char *)pkcs8 ? sizeof pkcs8 : strlen(r.text);
    uint32_t n = r.claimed ? r.claimed : size;
    Word label = r.label >> 32 ? r.label : 3UL << 32 | r.label;
    memcpy(wire + at, &label, 8);
    memcpy(wire + at + 8, &k, 2);
    memcpy(wire + at + 10, r.policy, k);
    memcpy(wire + at + 10 + k, &n, 4);
    memcpy(wire + at + 14 + k, r.text, size);
    return at + 14 + k + size;
}

static int launch(Word *input, Word *names, const unsigned char *wire, size_t n, Entry body) {
    int pair[2];
    assert(!pipe(pair) && write(pair[1], wire, n) == (ssize_t)n && !close(pair[1]));
    char env[64];
    snprintf(env, sizeof env, "%d:%d", getppid(), pair[0]);
    assert(!setenv(RIGHTS, env, 1));
    int status = hirsel_core_os_run(input, (Word)names, body);
    assert(!getenv(RIGHTS) && fcntl(pair[0], F_GETFD) == -1 && errno == EBADF);
    return status;
}

static Word claim(Word ctx, Word index, Word role, uint8_t mode) {
    Outcome r = hirsel_core_host_io(ctx, 242, index, role, mode, 0);
    assert(!r.status && !r.error && !r.written);
    return r.value;
}

#define SET(set, number) ((Word)(set) << 32 | (number))
#define WRAP_A "0123456789abcdef0123456789abcdef"
#define WRAP_B "fedcba9876543210fedcba9876543210"
static const Word public[] = {SET(1, 5), SET(2, 9), SET(1, 6)};

static uint8_t labelled(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word held[3];
    for (Word i = 0; i < 3; ++i) {
        assert(claim(ctx, i, 0, 7) == public[i]);
        held[i] = claim(ctx, i, 0, 6);
        assert(held[i] && (!i || held[i] != held[i - 1]));
        hirsel_core_secret_drop(ctx, held[i]);
        assert(claim(ctx, i, 0, 6) == held[i]);
        hirsel_core_secret_drop(ctx, held[i]);
        assert(!claim(ctx, i, 1, 6) && !claim(ctx, i, 1, 7));
        assert(!claim(ctx, public[i], 0, 8) && !claim(ctx, public[i], 1, 8));
    }
    assert(!claim(ctx, 3, 0, 6) && !claim(ctx, 3, 0, 7) && !claim(ctx, UINT64_MAX, 0, 6));
    Word key = claim(ctx, SET(3, 16), 0, 8), dns = claim(ctx, SET(6, 2), 1, 8);
    Word fresh = claim(ctx, SET(7, 0), 1, 8);
    assert(key && dns && fresh && key != dns && dns != fresh);
    assert(!claim(ctx, SET(3, 16), 1, 8) && !claim(ctx, SET(6, 2), 0, 8));
    const Word absent[] = {SET(6, 3), SET(7, 1), SET(3, 17), SET(5, 0), SET(5, 1), 16, 0};
    for (unsigned i = 0; i < sizeof absent / sizeof *absent; ++i)
        assert(!claim(ctx, absent[i], 0, 8) && !claim(ctx, absent[i], 1, 8));
    for (Word i = 0; i < 2; ++i) {
        unsigned char a[16], b[16];
        Buffer id = {a, 0, 16}, token = {b, 0, 16};
        Word args[] = {(Word)&id, (Word)&token, 0, 0, 0};
        assert(FETCH(key).error == 6 && FETCH(held[0]).error == 6);
        Outcome r = FETCH(i ? fresh : dns);
        assert(!r.status && !r.error && r.value && id.len == 2);
        assert(!memcmp(a, i ? "ID" : "WK", 2) && token.len == 3 * i && !memcmp(b, "abc", token.len));
        hirsel_core_secret_drop(ctx, r.value);
    }
    unsigned char sig[64], expected[64];
    const char hex[] = "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
                       "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b";
    for (unsigned i = 0; i < 64; ++i) assert(sscanf(hex + 2 * i, "%2hhx", expected + i) == 1);
    Buffer empty = {0}, room = {sig, 0, 64};
    Word random = hirsel_core_provide_random_tape(ctx, &room, 0).value;
    assert(random);
    Outcome r = hirsel_core_secret_sign(ctx, key, 0, random, &empty, &room, 0);
    assert(!r.status && !r.error && room.len == 64 && !memcmp(sig, expected, 64));
    hirsel_core_secret_drop(ctx, key);
    const char *texts[] = {"deployment", "caf\xc3\xa9", signer};
    for (Word i = 0; i < 3; ++i) {
        size_t n = strlen(texts[i]);
        assert(hirsel_core_host_io(ctx, 243, 35, 6 + i, 1, 0).value == n);
        for (size_t j = 0; j <= n; ++j)
            assert(hirsel_core_host_io(ctx, 243, 36, (6 + i) << 32 | j, 1, 0).value == (unsigned char)texts[i][j]);
    }
    return 0;
}

static int peers[3];
static uint8_t streamed(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(!claim(ctx, 0, 0, 4) && !claim(ctx, 0, 0, 5) && !claim(ctx, 1, 8, 2));
    assert(!claim(ctx, 0, 11, 2) && !claim(ctx, 0, 0, 9) && !claim(ctx, 0, 1, 9));
    for (Word i = 0; i < 4; ++i)
        assert(hirsel_core_host_io(ctx, 243, 35, i, 1, 0).value == strlen(coords[i]));
    // Leave the object stream for launch cleanup to close.
    for (Word i = 0; i < 2; ++i) {
        Word s = claim(ctx, 0, 8 + i, 2);
        assert(s && !claim(ctx, 0, 8 + i, 2));
        Buffer byte = {(unsigned char *)"dc" + i, 1, 0}, empty = {0};
        Outcome halves = hirsel_core_net_split(ctx, s, 0);
        Outcome r = hirsel_core_host_send_pair(ctx, halves.written, &byte, &empty, 0, 0, 0, 0);
        char got;
        assert(!r.status && !r.error && read(peers[i], &got, 1) == 1 && got == "dc"[i]);
    }
    return 0;
}

static Word room(Word ctx) {
    Allocation r = hirsel_core_limit_enter(ctx, UINT64_MAX / 2);
    assert(!r.ptr);
    return r.available;
}

static uint8_t resize(Word ctx, Word *out, Word *input) {
    *out = claim(ctx, *input >> 1, *input & 1, 9);
    return 0;
}

// The seat's ceiling is 65536 bytes over the root limit it starts with.
static uint8_t widened(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word first = room(ctx);
    assert(claim(ctx, 65537, 0, 9) == 65538 && room(ctx) == first);
    assert(claim(ctx, 40000, 0, 9) == 1 && room(ctx) == first + 40000);
    assert(claim(ctx, 25537, 0, 9) == 25538 && claim(ctx, 1, 2, 9) == 0);
    assert(claim(ctx, first + 40001, 1, 9) == first + 40002 && room(ctx) == first + 40000);
    // A nested limit keeps its own room and the root gains the bytes.
    assert(hirsel_core_limit_enter(ctx, 4096).ptr);
    assert(claim(ctx, 25536, 0, 9) == 1 && room(ctx) == 4096);
    hirsel_core_limit_exit(ctx);
    assert(room(ctx) == first + 65536);
    assert(claim(ctx, 65536, 1, 9) == 1 && room(ctx) == first);
    // A helper task moves the Unit's root and a spawned Unit moves nothing.
    Value word = {8, 8, 8, 0};
    Unit unit = {.bridge=resize, .layout={word, word}, .input={8}, .output={8}};
    for (int i = 0; i < 3; ++i) {
        Word input = 512 << 1 | (i == 1), answer = 9;
        Word task = i < 2 ? hirsel_core_spawn(ctx, 10, 4096, &input, resize, unit.layout, 0).task
                          : hirsel_core_spawn_unit(ctx, 10, 4096, &input, &unit, 0).task;
        assert(task);
        Join j = hirsel_core_join(ctx, task, &answer, 0);
        assert(!j.status && !j.kind && answer == (i < 2));
        assert(room(ctx) == first + (i ? 0 : 512));
    }
    return 0;
}

// Coordinates and streams of a journal seat, which holds no bucket Cred.
static void journal_rights(void) {
    // Case 4 is a Place that opens no Store, 12 a plain program and 13 a Place's install.
    static const char *const opening[] = {"--hirsel-wake", "--hirsel-install-child=1"};
    for (int test = 0; test < 14; ++test) {
        Word flag[] = {(Word)opening[test == 13], strlen(opening[test == 13])};
        int fds[3];
        char names[3][16];
        for (int i = 0; i < 3; ++i) {
            int pair[2];
            assert(!(test == 5 && i == 2 ? pipe(pair) : socketpair(AF_UNIX, SOCK_STREAM, 0, pair)));
            fds[i] = fcntl(pair[0], F_DUPFD, test == 6 && i == 2 ? 3 : 20);
            peers[i] = pair[1];
            assert(fds[i] > 0 && !close(pair[0]));
            snprintf(names[i], sizeof names[i], "%d", fds[test == 2 && i == 2 ? 1 : i]);
        }
        const Record records[] = {
            {0, "text", coords[0], 0}, {10, "fd", names[0], 0}, {1, "text", coords[1], 0},
            {2, "text", coords[2], 0}, {3, "text", coords[3], 0}, {11, "fd", names[1], 0},
            {13, "fd", names[2], 0}, {12, "text", coords[4], 0}};
        // Cases 7 to 11 state a ceiling and only case 7 states a good one.
        static const char *const ceilings[] = {"1114112", "1114112", "+1", "18446744073709551616", "1"};
        const Record ceiling = {14, test == 11 ? "wrap" : "text", ceilings[test < 7 || test > 11 ? 0 : test - 7], 0};
        unsigned char wire[1024] = {1};
        size_t at = 1;
        for (int i = 0; i < 7 - (test == 1) + (test == 3); ++i) at = append(wire, at, records[i]);
        for (int i = 0; i < (test > 6 && test < 12) + (test == 8); ++i) at = append(wire, at, ceiling);
        Word input[40] = {1048576, [1]=(Word)flag, [2]=test != 4 && test != 12, [28]=test == 4 || test == 13};
        Entry body = !test || test > 11 ? streamed : test == 7 ? widened : unreachable;
        assert(launch(input, NULL, wire, at, body) == (body == unreachable ? 103 : 0));
        char end;
        for (int i = 0; i < 3; ++i) {
            if (body != unreachable) {
                assert(!read(peers[i], &end, 1));
                assert(fcntl(fds[i], F_GETFD) == -1 && errno == EBADF);
            } else close(fds[i]);
            close(peers[i]);
        }
    }
}

static int links;
static uint8_t forked(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(!claim(ctx, 0, 8, 2) && !claim(ctx, 1, 11, 2) && !claim(ctx, 0, 13, 2));
    assert(!claim(ctx, 0, 0, 9) && !claim(ctx, 0, 1, 9));
    for (Word i = 0; i < 2; ++i) {
        Word s = claim(ctx, 0, 11 + i, 2);
        assert(!s == (i >= (Word)links) && !claim(ctx, 0, 11 + i, 2));
        if (!s) continue;
        Buffer byte = {(unsigned char *)"pc" + i, 1, 0}, empty = {0};
        Outcome halves = hirsel_core_net_split(ctx, s, 0);
        Outcome r = hirsel_core_host_send_pair(ctx, halves.written, &byte, &empty, 0, 0, 0, 0);
        char got;
        assert(!r.status && !r.error && read(peers[i], &got, 1) == 1 && got == "pc"[i]);
    }
    return 0;
}

// Coordinates and fork links of a fork worker, which holds no credential.
static void fork_rights(void) {
    enum { BOTH, PLACE, CODE, SAME, NO_WAKE, LABELLED, JOURNAL, CEILING, CHECKPOINT, ENTRY, TWICE, BARE, CASES };
    Word flag[] = {(Word)"--hirsel-wake", 13};
    Word params[][2] = {{14, 0}}, names[] = {(Word)"aws", 3};
    Word row[] = {(Word)"aws", 3, (Word)"sealed:TEST", 11, (Word)"kdf", 3};
    for (int test = 0; test < CASES; ++test) {
        int fds[5];
        char text[5][16];
        for (int i = 0; i < 5; ++i) {
            int pair[2], other;
            assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
            fds[i] = fcntl(pair[0], F_DUPFD, 20);
            other = pair[1];
            if (i < 2) peers[i] = other;
            else assert(!close(other));
            assert(fds[i] > 0 && !close(pair[0]));
            snprintf(text[i], sizeof text[i], "%d", fds[test == SAME && i == 1 ? 0 : i]);
        }
        unsigned char wire[1024] = {1};
        size_t at = 1;
        if (test == ENTRY) at = append(wire, at, (Record){SET(5, 0), "kdf", fixed, 0});
        for (int i = 0; test != BARE && i < 4; ++i) at = append(wire, at, (Record){i, "text", coords[i], 0});
        if (test != CODE) at = append(wire, at, (Record){20, "fd", text[0], 0});
        if (test != PLACE) at = append(wire, at, (Record){test == TWICE ? 20 : 21, "fd", text[1], 0});
        if (test == LABELLED) at = append(wire, at, (Record){SET(7, 0), "kdf", session, 0});
        if (test == CEILING) at = append(wire, at, (Record){14, "text", "1114112", 0});
        if (test == CHECKPOINT) at = append(wire, at, (Record){16, "sign(ed25519)", (const char *)pkcs8, 0});
        for (int i = 0; test == JOURNAL && i < 3; ++i)
            at = append(wire, at, (Record){(const Word[]){10, 11, 13}[i], "fd", text[2 + i], 0});
        Word input[40] = {1048576, [1]=(Word)flag, [2]=test != NO_WAKE, [28]=test == NO_WAKE};
        if (test == ENTRY) {
            input[7] = (Word)params;
            input[8] = 1;
            input[25] = (Word)row;
            input[26] = 1;
        }
        links = test == BOTH ? 2 : 1;
        Entry body = test < CODE ? forked : unreachable;
        assert(launch(input, (Word *)names, wire, at, body) == (body == unreachable ? 103 : 0));
        for (int i = 0; i < 5; ++i) {
            if (body != unreachable && i < links) assert(fcntl(fds[i], F_GETFD) == -1 && errno == EBADF);
            else close(fds[i]);
            if (i < 2) close(peers[i]);
        }
    }
}

static uint8_t signing(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(claim(ctx, SET(7, 1), 1, 8) && claim(ctx, SET(3, 16), 0, 8));
    return 0;
}

// The journal helper holds the checkpoint key beside bucket right 7:1 and nothing else does.
static void signer_rights(void) {
    enum { HELD, NO_WRITER, READER, SEAT, COORDINATE, NO_TENANT, ENTRY, CASES };
    Word flag[] = {(Word)"--hirsel-wake", 13};
    Word params[][2] = {{14, 0}}, names[] = {(Word)"aws", 3};
    Word row[] = {(Word)"aws", 3, (Word)"sealed:TEST", 11, (Word)"kdf", 3};
    for (int test = 0; test < CASES; ++test) {
        unsigned char wire[1024] = {1};
        size_t at = 1;
        char text[3][16];
        int fds[3];
        if (test == ENTRY) at = append(wire, at, (Record){SET(5, 0), "kdf", fixed, 0});
        if (test != NO_WRITER) at = append(wire, at, (Record){SET(7, test != READER), "kdf", session, 0});
        at = append(wire, at, (Record){16, "sign(ed25519)", (const char *)pkcs8, 0});
        at = append(wire, at, (Record){17, "text", "deployment", 0});
        if (test != NO_TENANT) at = append(wire, at, (Record){18, "text", "tenant", 0});
        at = append(wire, at, (Record){19, "text", signer, 0});
        if (test == COORDINATE) at = append(wire, at, (Record){0, "text", coords[0], 0});
        for (int i = 0; test == SEAT && i < 4; ++i) at = append(wire, at, (Record){i, "text", coords[i], 0});
        for (int i = 0; test == SEAT && i < 3; ++i) {
            int pair[2];
            assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
            fds[i] = fcntl(pair[0], F_DUPFD, 20);
            assert(fds[i] > 0 && !close(pair[0]) && !close(pair[1]));
            snprintf(text[i], sizeof text[i], "%d", fds[i]);
            at = append(wire, at, (Record){(const Word[]){10, 11, 13}[i], "fd", text[i], 0});
        }
        Word input[40] = {1048576, [1]=(Word)flag, [2]=1};
        if (test == ENTRY) {
            input[7] = (Word)params;
            input[8] = 1;
            input[25] = (Word)row;
            input[26] = 1;
        }
        assert(launch(input, (Word *)names, wire, at, test ? unreachable : signing) == (test ? 103 : 0));
        for (int i = 0; test == SEAT && i < 3; ++i) close(fds[i]);
    }
}

static void fleet_rights(void) {
    Word params[][2] = {{1, 0}, {14, 0}}, net[11] = {0};
    Word names[] = {(Word)"net", 3, (Word)"credential", 10};
    Word row[] = {(Word)"credential", 10, (Word)"sealed:fleet_control_write", 26, (Word)"kdf", 3};
    Word input[40] = {1048576, [5]=2, [7]=(Word)params, [8]=2, [9]=(Word)net, [10]=1,
                      [25]=(Word)row, [26]=1};
    static const char worker[] = "{\"AccessKeyId\":\"WK\",\"SecretAccessKey\":\"worker\",\"Token\":\"\",\"Expiration\":\"never\"}";
    const Record opener = {15, "text", coords[5], 0};
    const Record extra[][2] = {
        {opener},
        {opener, opener},
        {{15, "text", "2", 0}},
        {{15, "text", "", 0}},
        {{15, "wrap", "1", 0}},
        {{15, "text", "1", 3}},
        {{15, "text", "1", UINT32_MAX}},
        {{12, "text", "6a", 0}},
        {{17, "text", "deployment", 0}, {18, "text", "tenant", 0}},
        {{0, "text", "https://other.invalid", 0}},
    };
    const Record key = {16, "sign(ed25519)", (const char *)pkcs8, 0}, deployment = {17, "text", "deployment", 0};
    const Record tenant = {18, "text", "caf\xc3\xa9", 0}, checked = {19, "text", signer, 0};
    const Record wrap = {SET(1, 5), "wrap", WRAP_A, 0}, dns = {SET(6, 2), "kdf", worker, 0};
    // Case 0 is accepted. Private rows between public ones leave no index gap.
    const Record labels[][9] = {
        {key, wrap, dns, {SET(2, 9), "tls_send(api.test)", "bearer", 0}, tenant,
         {SET(7, 0), "kdf", session, 0}, checked, {SET(1, 6), "wrap", WRAP_B, 0}, deployment},
        {wrap, wrap},
        {dns, dns},
        {key, key, deployment, tenant, checked},
        {key, deployment, tenant},
        {deployment, tenant, checked},
        {key, deployment, {18, "text", "\xff", 0}, checked},
        {key, deployment, tenant, {19, "text", "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511b", 0}},
        {{16, "mac", (const char *)pkcs8, 0}, deployment, tenant, checked},
        {{SET(1, 5), "wrap", "0123456789abcdef0123456789abcde", 0}},
        {{SET(1, 5), "mac", WRAP_A, 0}},
        {{SET(2, 9), "tls_send(api.test) mac", "bearer", 0}},
        {{SET(6, 2), "kdf", session, 0}},
        {{SET(6, 2), "text", worker, 0}},
        {{SET(7, 2), "kdf", worker, 0}},
        {{SET(4, 0), "sign(ed25519)", (const char *)pkcs8, 0}},
        {{SET(5, 2), "kdf", worker, 0}},
        {{SET(8, 0), "kdf", worker, 0}},
        {{10, "fd", "20", 0}},
    };
    const int old = 7 + sizeof extra / sizeof *extra;
    for (int test = 0; test < old + (int)(sizeof labels / sizeof *labels); ++test) {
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
        for (int i = 0; test >= 7 && test < old && i < 2 && extra[test - 7][i].text; ++i)
            at = append(wire, at, extra[test - 7][i]);
        for (int i = 0; test >= old && i < 9 && labels[test - old][i].text; ++i)
            at = append(wire, at, labels[test - old][i]);
        texts = test == 7 ? 6 : 4;
        if (test == 3) --at;
        if (test == 4) ++at;
        row[3] = test == 5 ? 25 : 26;
        input[5] = test == 6 ? 0 : 2;
        Entry body = test == old ? labelled : test && test != 7 ? unreachable : controller;
        assert(launch(input, names, wire, at, body) == (body == unreachable ? 103 : 0));
    }
}

int main(void) {
    fleet_rights();
    journal_rights();
    fork_rights();
    signer_rights();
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
    const struct { const char *row, *wire; int result; } classes[] = {
        {"kdf redact(11)", "kdf redact(11)", 0}, {"redact(10) kdf", "redact(10) kdf", 6},
        {"kdf redact(11)", "kdf", 103}, {"kdf redact(11)", "kdf redact(12)", 103},
        {"mac redact(11)", "mac redact(11)", 103}, {"kdf redact(011)", "kdf redact(011)", 103}};
    for (unsigned i = 0; i < sizeof classes / sizeof *classes; ++i) {
        row[4] = (Word)classes[i].row;
        row[5] = strlen(classes[i].row);
        fd = rights(fixed, label, classes[i].wire, 0);
        oversize = classes[i].result == 6;
        assert(hirsel_core_os_run(input, (Word)names, classes[i].result == 103 ? unreachable : exercise)
            == (classes[i].result == 103 ? 103 : 0));
        assert(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    }
    puts("Sealed Cred launch, labelled rights, seat streams, fetch, cancellation, Room, expiry, admission and opaque KDF passed");
    return 0;
}
