#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { bool caught; Word site; } Catch;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { uint8_t *data; Word len, cap; } Bytes;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word *, uint8_t, Word);
extern Outcome hirsel_core_secret_seal(Word, Bytes *, Bytes *, Word);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Bytes *, uint8_t *, Word);
extern void hirsel_core_secret_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern bool hirsel_core_step_enter(Word, Word, Word);
extern Word hirsel_core_step_remaining(Word);
extern void hirsel_core_step_leave(Word);
extern Catch hirsel_core_step_catch(Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);

static unsigned runs;
static uint8_t storage[99];
static Bytes out = {storage, 1, 33};

static void check(Outcome r, Word value, Word error, Word written, uint8_t status) {
    assert(r.value == value && r.error == error && r.written == written);
    assert(r.status == status && !r.kind);
    if (error || status) {
        assert(out.len == 1 && storage[0] == 0x42);
        for (unsigned i = 1; i < sizeof storage; i++) assert(storage[i] == 0xa5);
    }
}

static void refuse(Word ctx, Word handle, Word *args, uint8_t mode, Word requested, Word available) {
    Word bound1[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound1, 1));
    check(hirsel_core_host_io(ctx, 236, handle, args, mode, 42),
          requested, requested ? 2 : 1, available, 0);
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
}

static uint8_t cancelled(Word ctx, Word *dest, Word *input) {
    (void)dest;
    Outcome r = hirsel_core_host_io(ctx, 236, 0, (Word *)*input, 0, 42);
    check(r, 0, 0, 0, 1);
    runs++;
    return r.status;
}

// What a host does to end a run: it sets the byte that sockets.hirsel pins in the root context.
static void *end(void *root) {
    nanosleep(&(struct timespec){.tv_nsec = 20000000}, NULL);
    __atomic_store_n((uint8_t *)root + 177, 2, __ATOMIC_RELEASE);
    return NULL;
}

static uint8_t ended(Word ctx, Word *dest, Word *input) {
    (void)dest;
    pthread_t host;
    assert(!pthread_create(&host, NULL, end, (void *)input[0]));
    Outcome r = hirsel_core_host_io(ctx, 236, input[1], (Word *)input[2], (uint8_t)input[3], 42);
    assert(!pthread_join(host, NULL));
    __atomic_store_n((uint8_t *)input[0] + 177, 0, __ATOMIC_RELEASE);
    assert(r.status == 1 && !r.value && !r.error && !r.written);
    if (!input[3]) check(r, 0, 0, 0, 1);
    return r.status;
}

// Seconds of passes, cut short.
static void cut(Word ctx, Word handle, Word *args, uint8_t mode, Word work) {
    Word input[] = {ctx, handle, (Word)args, mode}, value = 0;
    Spawn s = hirsel_core_spawn(ctx, 10, work + 4096, input, ended, (Layout){{32, 8, 32, 0}, {8, 8, 8, 0}}, 1);
    assert(s.task && !s.status);
    Join j = hirsel_core_join(ctx, s.task, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
}

static void refusals(Word ctx, Word *args) {
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    out.cap = 32;
    refuse(ctx, 1, args, 0, 0, 0);
    refuse(ctx, 0, NULL, 0, 0, 0);
    for (unsigned i = 0; i < 9; i++) {
        Word saved = args[i];
        args[i] = 0;
        refuse(ctx, 0, args, 0, 0, 0);
        if (i >= 4 && i <= 7) {
            args[i] = (Word)UINT32_MAX + 1;
            refuse(ctx, 0, args, 0, 0, 0);
        } else {
            Bytes *buf = (Bytes *)saved;
            uint8_t *ptr = buf->data;
            buf->data = NULL;
            refuse(ctx, 0, args, 0, 0, 0);
            buf->data = ptr;
        }
        args[i] = saved;
    }
    Bytes *salt = (Bytes *)args[1], *data = (Bytes *)args[3];
    salt->len = 7;
    refuse(ctx, 0, args, 0, 0, 0);
    salt->len = 16;
    data->len = 33;
    refuse(ctx, 0, args, 0, 0, 0);
    data->len = 12;
    args[4] = 31;
    refuse(ctx, 0, args, 0, 0, 0);
    args[4] = 32;
    refuse(ctx, 0, args, 0, 32, 31);
    out.cap = 33;
    hirsel_core_limit_exit(ctx);

    assert(hirsel_core_limit_enter(ctx, 32767).ptr);
    // Three passes over 32 blocks and the call's own step come before the memory.
    Word bound[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound, 97));
    check(hirsel_core_host_io(ctx, 236, 0, args, 0, 42), 32768, 2, 32767, 0);
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    // Short on both.
    assert(hirsel_core_step_enter(ctx, (Word)bound, 96));
    check(hirsel_core_host_io(ctx, 236, 0, args, 0, 42), 0, 0, 0, 1);
    assert(hirsel_core_step_catch(ctx).caught == 1);
    hirsel_core_limit_exit(ctx);
    Word input = (Word)args, value = 0;
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 32768, &input, cancelled, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    hirsel_core_cancel(ctx, s.task);
    Join j = hirsel_core_join(ctx, s.task, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
}

static void vector(Word ctx, Word *args, Word steps, const char *hex) {
    memset(storage + 1, 0xa5, sizeof storage - 1);
    out.len = 1;
    out.cap = 1 + args[7];
    assert(strlen(hex) == 2 * args[7]);
    Word bound2[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound2, steps));
    check(hirsel_core_host_io(ctx, 236, 0, args, 0, 42), 0, 0, 0, 0);
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    assert(out.data == storage && out.len == 1 + args[7] && out.cap == out.len);
    assert(storage[0] == 0x42 && storage[out.len] == 0xa5);
    for (Word i = 0; i < args[7]; i++) {
        uint8_t expected;
        assert(sscanf(hex + 2 * i, "%2hhx", &expected) == 1 && storage[1 + i] == expected);
    }
    runs++;
}

// The 4096 KiB vector below, with its password and tag kept sealed.
static void sealed(Word ctx, Bytes *password, Bytes *salt) {
    Bytes kdf = {(uint8_t *)"kdf", 3, 0}, mac = {(uint8_t *)"mac", 3, 0}, none = {0};
    Word id = hirsel_core_secret_seal(ctx, password, &kdf, 0).value;
    Word other = hirsel_core_secret_seal(ctx, password, &mac, 0).value;
    Word args[] = {(Word)salt, 4096, 3, 1, 32, (Word)&mac};
    const Word charge = 4096 * 1024 + 64;
    assert(id && other && hirsel_core_limit_enter(ctx, charge - 1).ptr);
    Outcome r = hirsel_core_host_io(ctx, 236, id, args, 5, 42);
    assert(!r.status && r.error == 2 && r.value == charge && r.written == charge - 1);
    hirsel_core_limit_exit(ctx);
    assert(hirsel_core_limit_enter(ctx, charge).ptr);
    const Word bad[][3] = {{4, 15, 32}, {4, 8161, 32}, {1, 7, 4096}, {2, 0, 3}, {3, 0, 1}, {5, (Word)&none, (Word)&mac}};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; i++) {
        args[bad[i][0]] = bad[i][1];
        r = hirsel_core_host_io(ctx, 236, id, args, 5, 42);
        assert(!r.status && r.error == 1 && !r.value);
        args[bad[i][0]] = bad[i][2];
    }
    r = hirsel_core_host_io(ctx, 236, other, args, 5, 42);
    assert(!r.status && r.error == 1 && !r.value);
    Word bound3[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound3, 12288));
    r = hirsel_core_host_io(ctx, 236, id, args, 5, 42);
    assert(!r.status && !r.error && r.value && hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    // HMAC-SHA256 under that tag, from Python hmac.
    const char hex[] = "178fe13ac20182972b6445a4e9168c8a9d05c82b4d27b0e8123fdd09768c2475";
    Bytes msg = {(uint8_t *)"header.payload", 14, 0};
    uint8_t tag[32], expected;
    assert(!hirsel_core_secret_hmac_sha256(ctx, r.value, &msg, tag, 0).error);
    for (unsigned i = 0; i < 32; i++)
        assert(sscanf(hex + 2 * i, "%2hhx", &expected) == 1 && tag[i] == expected);
    hirsel_core_secret_drop(ctx, r.value);
    Allocation all = hirsel_core_limit_enter(ctx, charge);
    assert(all.ptr);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
    args[2] = 2000;
    cut(ctx, id, args, 5, 4096 * 1024);
    hirsel_core_secret_drop(ctx, other);
    hirsel_core_secret_drop(ctx, id);
}

static uint8_t exercise(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    uint8_t p[80], s[16], k[8], d[12];
    memset(p, 1, sizeof p);
    memset(s, 2, sizeof s);
    memset(k, 3, sizeof k);
    memset(d, 4, sizeof d);
    memset(storage, 0xa5, sizeof storage);
    storage[0] = 0x42;
    Bytes password = {p, 32, 80}, salt = {s, 16, 16}, key = {k, 8, 8}, data = {d, 12, 12};
    Word args[] = {(Word)&password, (Word)&salt, (Word)&key, (Word)&data, 32, 3, 4, 32, (Word)&out};
    refusals(ctx, args);
    args[5] = 200000;
    cut(ctx, 0, args, 0, 32768);
    args[5] = 3;

    // All three calls share one exact workspace, including the failed work debit.
    assert(hirsel_core_limit_enter(ctx, 32768).ptr);
    Word bound4[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound4, 96));
    check(hirsel_core_host_io(ctx, 236, 0, args, 0, 42), 0, 0, 0, 1);
    Catch caught = hirsel_core_step_catch(ctx);
    assert(caught.caught == 1 && caught.site == 42);
    // RFC 9106 section 5.3, with secret and associated data.
    vector(ctx, args, 97, "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
    // core/core/tests/argon2.hirsel ar1_extended_tag, rounded to 32 blocks.
    password = (Bytes){(uint8_t *)"password", 8, 0};
    salt = (Bytes){(uint8_t *)"somesalt", 8, 0};
    key = data = (Bytes){0};
    args[4] = 35; args[5] = 2; args[6] = 2; args[7] = 97;
    vector(ctx, args, 65, "7ab70420018507e241f9765c9a531aee1f4c9c6743ca9165ef57ed77b569f93d"
                          "86b1cf38796d8707dc5fc31fa40d5090e18e854bf98090da93bdeb16075166ff"
                          "133ff1849e0f412edd99835dcd2c46fa6b565d3819dd9630e36971ddd25f1a6531");
    hirsel_core_limit_exit(ctx);

    // libargon2 v0x13. Exact 128-byte H0 input, 129-block segments, three lanes.
    memset(p, 'P', sizeof p);
    password = (Bytes){p, 80, 80};
    args[4] = 1548; args[5] = 1; args[6] = 3; args[7] = 32;
    vector(ctx, args, 1549, "eb5e0fba16b00175cb2bb004c39be9a30c3bf6248027198556b947d5439533c9");
    // First iteration of the core-std benchmark hash_crypto.hirsel (hirsel-benchmarks bench/core-std).
    password = (Bytes){(uint8_t *)"correct horse battery", 21, 0};
    for (unsigned i = 0; i < 16; i++) s[i] = 100 + i;
    salt = (Bytes){s, 16, 16};
    args[4] = 4096; args[5] = 3; args[6] = 1;
    vector(ctx, args, 12289, "16cc9712d5479187f4449da1eeccf67ca5c3875484138223f484e6e7e9f43b18");
    sealed(ctx, &password, &salt);
    return 0;
}

int main(void) {
    Word input[40] = {8 * 1024 * 1024};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 5);
    puts("Direct Argon2id vectors, sealed derivation, append, refusals, refunds and cancellation passed");
    return 0;
}
