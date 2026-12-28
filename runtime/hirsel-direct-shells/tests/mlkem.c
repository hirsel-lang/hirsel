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
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, void *, uint8_t, Word);
extern Outcome hirsel_core_provide_random_tape(Word, Bytes *, Word);
extern Outcome hirsel_core_provide_random(Word, Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_shake256(const uint8_t *, Word, uint8_t *, Word);

static uint8_t vectors[2][1500000];
static size_t sizes[2];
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
    uint8_t draw[64] = {2}, m[32] = {1}, sent[32] = {0}, got[32] = {0};
    Bytes seed = {draw, 64, 64}, message = {m, 32, 32};
    Bytes ek = {public, public_len, sizeof public}, dk = {private, private_len, sizeof private};
    Bytes ct = {cipher, cipher_len, sizeof cipher}, tx = {sent, 32, 32}, rx = {got, 32, 32};
    Bytes *gen[] = {&seed, &ek, &dk}, *enc[] = {&ek, &message, &ct, &tx}, *dec[] = {&dk, &ct, &rx};
    check_args(ctx, base, gen, 3);
    assert(!call(ctx, 0, 6, gen) && !call(ctx, 0, 255, gen));
    assert(call(ctx, 0, base, gen) == 1);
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
    memcpy(input, draw + 32, 32);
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

// Published records: G seed ek dk, E m ek H(ek) c key, D dk c key, and the key checks
// K dk and P ek, whose verdict and length follow the identifier.
static void published(Word ctx, uint8_t base, Word public_len, Word private_len, Word cipher_len) {
    uint8_t *at = vectors[base != 0], *end = at + sizes[base != 0];
    unsigned seen[256] = {0}, refused[256] = {0};
    while (at < end) {
        uint8_t public[1568], private[3168], cipher[1568] = {0}, key[32] = {0}, m[32] = {1};
        Bytes ek = {public, public_len, sizeof public}, dk = {private, private_len, sizeof private};
        Bytes ct = {cipher, cipher_len, sizeof cipher}, out = {key, 32, 32};
        uint8_t tag = at[0], valid = at[3], *body = at + 3;
        Word len = at[4] | at[5] << 8;
        seen[tag]++;
        if (tag == 'G') {
            Bytes seed = {body, 64, 64}, *gen[] = {&seed, &ek, &dk};
            assert(call(ctx, 0, base, gen) == 1);
            assert(!memcmp(public, body + 64, public_len));
            assert(!memcmp(private, body + 64 + public_len, private_len));
            at = body + 64 + public_len + private_len;
        } else if (tag == 'E') {
            uint8_t *want = body + 64 + public_len;
            Bytes draw = {body, 32, 32}, peer = {body + 32, public_len, public_len};
            Bytes *enc[] = {&peer, &draw, &ct, &out};
            assert(call(ctx, 0, base + 1, enc) == 1);
            assert(!memcmp(cipher, want, cipher_len) && !memcmp(key, want + cipher_len, 32));
            at = want + cipher_len + 32;
        } else if (tag == 'D') {
            uint8_t *sent = body + private_len;
            Bytes own = {body, private_len, private_len}, wire = {sent, cipher_len, cipher_len};
            Bytes *dec[] = {&own, &wire, &out};
            assert(call(ctx, 0, base + 2, dec) == 1);
            assert(!memcmp(key, sent + cipher_len, 32));
            at = sent + cipher_len + 32;
        } else {
            assert(tag == 'K' || tag == 'P');
            Bytes given = {at + 6, len, len}, message = {m, 32, 32};
            Bytes *dec[] = {&given, &ct, &out}, *enc[] = {&given, &message, &ct, &out};
            assert(call(ctx, 0, base + (tag == 'K' ? 2 : 1), tag == 'K' ? dec : enc) == valid);
            assert(valid == !!memcmp(key, (uint8_t[32]){0}, 32));
            refused[tag] += !valid;
            at += 6 + len;
        }
    }
    assert(at == end && seen['G'] && seen['E'] && seen['D'] && refused['K'] && refused['P']);
    printf("ML-KEM-%d: %u key generations, %u encapsulations, %u decapsulations, %u private and "
           "%u public key checks\n", base ? 1024 : 768, seen['G'], seen['E'], seen['D'], seen['K'], seen['P']);
    runs++;
}

static void provider_draws(Word ctx) {
    uint8_t tape[96], recorded[96], control[96], public[1184], private[2400];
    assert(vectors[0][0] == 'G');
    memcpy(tape, vectors[0] + 3, 64);
    memset(tape + 64, 0x5a, 32);
    Bytes src = {tape, 96, 96};
    Outcome rng = hirsel_core_provide_random_tape(ctx, &src, 7);
    assert(!rng.error && !rng.status && rng.value);
    Bytes seed = {recorded, 0, 64}, message = {recorded + 64, 0, 32};
    Outcome r = hirsel_core_host_io(ctx, 18, rng.value, &seed, 0, 7);
    assert(!r.error && !r.status && r.written == 64 && seed.len == 64);
    r = hirsel_core_host_io(ctx, 18, rng.value, &message, 0, 7);
    assert(!r.error && !r.status && r.written == 32 && message.len == 32);
    assert(!memcmp(recorded, vectors[0] + 3, 64) && recorded[95] == 0x5a);
    Bytes ek = {public, 1184, 1184}, dk = {private, 2400, 2400};
    assert(call(ctx, 0, 0, (Bytes *[]){&seed, &ek, &dk}) == 1);
    assert(!memcmp(public, vectors[0] + 67, 1184));
    assert(!memcmp(private, vectors[0] + 67 + 1184, 2400));
    for (unsigned i = 0; i < 2; ++i) {
        rng = hirsel_core_provide_random(ctx, 73, 7);
        assert(!rng.error && !rng.status && rng.value);
        Bytes draw = {i ? control : recorded, 0, 96};
        r = hirsel_core_host_io(ctx, 18, rng.value, &draw, 0, 7);
        assert(!r.error && !r.status && r.written == 96 && draw.len == 96);
    }
    assert(!memcmp(recorded, control, 96));
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    provider_draws(ctx);
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    roundtrip(ctx, 0, 1184, 2400, 1088);
    roundtrip(ctx, 3, 1568, 3168, 1568);
    published(ctx, 0, 1184, 2400, 1088);
    published(ctx, 3, 1568, 3168, 1568);
    hirsel_core_limit_exit(ctx);
    return 0;
}

int main(void) {
    for (int i = 0; i < 2; i++) {
        FILE *f = fopen(i ? "mlkem1024.vector" : "mlkem768.vector", "rb");
        assert(f);
        sizes[i] = fread(vectors[i], 1, sizeof vectors[i], f);
        assert(sizes[i] && sizes[i] < sizeof vectors[i]);
        fclose(f);
    }
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 4);
    puts("Direct ML-KEM-768 and ML-KEM-1024 host operations passed");
    return 0;
}
