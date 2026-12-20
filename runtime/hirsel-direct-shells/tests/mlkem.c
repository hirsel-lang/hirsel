#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { uint8_t *data; Word len, cap; } Bytes;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Bytes **, uint8_t, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_shake256(const uint8_t *, Word, uint8_t *, Word);

static struct { uint8_t header[3], seed[64], ek[1184], dk[2400]; } acvp;
static unsigned runs;

static Word call(Word ctx, Word handle, uint8_t mode, Bytes **args) {
    Outcome r = hirsel_core_host_io(ctx, 234, handle, args, mode, 7);
    assert(!r.error && !r.written && !r.status && !r.kind);
    return r.value;
}

static void check_args(Word ctx, uint8_t mode, Bytes **args, unsigned count) {
    assert(!call(ctx, 1, mode, args));
    assert(!call(ctx, 0, mode, NULL));
    for (unsigned i = 0; i < count; i++) {
        Bytes *buf = args[i], saved = *buf;
        args[i] = NULL;
        assert(!call(ctx, 0, mode, args));
        args[i] = buf;
        buf->data = NULL;
        assert(!call(ctx, 0, mode, args));
        *buf = saved;
        buf->len--;
        assert(!call(ctx, 0, mode, args));
        buf->len += 2;
        assert(!call(ctx, 0, mode, args));
        *buf = saved;
    }
}

static void roundtrip(Word ctx, uint8_t base, Word public_len, Word private_len, Word cipher_len) {
    uint8_t public[1568] = {0}, private[3168] = {0}, cipher[1568] = {0};
    uint8_t m[32] = {1}, sent[32] = {0}, got[32] = {0};
    Bytes seed = {acvp.seed, 64, 64}, message = {m, 32, 32};
    Bytes ek = {public, public_len, sizeof public}, dk = {private, private_len, sizeof private};
    Bytes ct = {cipher, cipher_len, sizeof cipher}, tx = {sent, 32, 32}, rx = {got, 32, 32};
    Bytes *gen[] = {&seed, &ek, &dk}, *enc[] = {&ek, &message, &ct, &tx}, *dec[] = {&dk, &ct, &rx};
    check_args(ctx, base, gen, 3);
    assert(!call(ctx, 0, 6, gen) && !call(ctx, 0, 255, gen));
    assert(call(ctx, 0, base, gen) == 1);
    if (base == 0) {
        assert(!memcmp(public, acvp.ek, public_len));
        assert(!memcmp(private, acvp.dk, private_len));
    }
    check_args(ctx, base + 1, enc, 4);
    assert(call(ctx, 0, base + 1, enc) == 1);
    check_args(ctx, base + 2, dec, 3);
    assert(call(ctx, 0, base + 2, dec) == 1);
    assert(memcmp(sent, (uint8_t[32]){0}, 32) && !memcmp(sent, got, 32));
    assert(ek.len == public_len && dk.len == private_len && ct.len == cipher_len);
    assert(tx.len == 32 && rx.len == 32);

    // FIPS 203 implicit rejection returns J(z || c) with the normal success status.
    uint8_t input[32 + 1568], expected[32];
    cipher[cipher_len - 1] ^= 1;
    memcpy(input, acvp.seed + 32, 32);
    memcpy(input + 32, cipher, cipher_len);
    hirsel_core_shake256(input, 32 + cipher_len, expected, 32);
    assert(call(ctx, 0, base + 2, dec) == 1);
    assert(memcmp(sent, got, 32) && !memcmp(got, expected, 32));

    public[0] = public[1] = 0xff;
    memset(sent, 0, 32);
    memset(cipher, 0, cipher_len);
    assert(!call(ctx, 0, base + 1, enc));
    assert(!memcmp(sent, (uint8_t[32]){0}, 32) && !memcmp(cipher, (uint8_t[1568]){0}, cipher_len));
    runs++;
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    roundtrip(ctx, 0, 1184, 2400, 1088);
    roundtrip(ctx, 3, 1568, 3168, 1568);
    hirsel_core_limit_exit(ctx);
    return 0;
}

int main(void) {
    FILE *f = fopen("mlkem.vector", "rb");
    assert(f && fread(&acvp, sizeof acvp, 1, f) == 1 && acvp.header[0] == 'G');
    fclose(f);
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 2);
    puts("Direct ML-KEM-768 and ML-KEM-1024 host operations passed");
    return 0;
}
