#include "tommath.h"
#include <inttypes.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { SETS = 16, SEED = 0x9e3779b9, LIMBS = 256, TEXT = 4096 };

static const uint64_t WIDTHS[8] = {0, 1, 2, 4, 8, 16, 32, 64};
static const struct { int bits; uint32_t less; } PRIMES[11] = {
    {2, 1}, {31, 1}, {32, 5}, {61, 1}, {64, 59}, {89, 1},
    {127, 1}, {255, 19}, {521, 1}, {607, 1}, {1279, 1},
};

static void must(mp_err e) {
    if (e != MP_OKAY) {
        fprintf(stderr, "libtommath: %s\n", mp_error_to_string(e));
        exit(1);
    }
}

static uint64_t next(uint64_t *state) {
    *state += 0x9e3779b97f4a7c15;
    uint64_t a = (*state ^ (*state >> 30)) * 0xbf58476d1ce4e5b9;
    uint64_t b = (a ^ (a >> 27)) * 0x94d049bb133111eb;
    return b ^ (b >> 31);
}

static void operands(uint64_t *state, mp_int *out, uint64_t n, bool top) {
    uint32_t limbs[LIMBS];
    for (int k = 0; k < SETS; k++) {
        for (uint64_t i = 0; i < n; i++) limbs[i] = (uint32_t)next(state);
        limbs[n - 1] = top ? limbs[n - 1] | 0x80000000 : limbs[n - 1] & 0x7fffffff;
        must(mp_init(&out[k]));
        must(mp_unpack(&out[k], n, MP_LSB_FIRST, 4, MP_LITTLE_ENDIAN, 0, limbs));
    }
}

static uint64_t fold(uint64_t digest, const uint8_t *bytes, size_t n) {
    digest = (digest ^ n) * 0x100000001b3;
    for (size_t i = 0; i < n; i++) digest = (digest ^ bytes[i]) * 0x100000001b3;
    return digest;
}

static uint64_t fold_all(uint64_t digest, const mp_int *results) {
    for (int k = 0; k < SETS; k++) {
        uint8_t bytes[LIMBS * 4 * 2];
        size_t n;
        must(mp_to_ubin(&results[k], bytes, sizeof bytes, &n));
        digest = fold(digest, bytes, n);
    }
    return digest;
}

#define EACH(call) for (uint64_t i = 0; i < reps; i++) { unsigned k = i % SETS; must(call); }

static uint64_t measure(const char *op, uint64_t n, uint64_t reps) {
    static mp_int a[SETS], b[SETS], m[SETS], r[SETS], rest[SETS];
    static char text[SETS][TEXT];
    uint64_t state = SEED, digest = 0xcbf29ce484222325;
    size_t size;
    operands(&state, a, strcmp(op, "div") ? n : 2 * n, strcmp(op, "modexp") != 0);
    operands(&state, b, n, strcmp(op, "sub") != 0);
    operands(&state, m, n, true);
    for (int k = 0; k < SETS; k++) {
        if (mp_iseven(&m[k])) must(mp_add_d(&m[k], 1, &m[k]));
        must(mp_init(&r[k]));
        must(mp_init(&rest[k]));
        must(mp_to_radix(&a[k], text[k], TEXT, &size, 10));
    }
    if (!strcmp(op, "add")) EACH(mp_add(&a[k], &b[k], &r[k]))
    else if (!strcmp(op, "sub")) EACH(mp_sub(&a[k], &b[k], &r[k]))
    else if (!strcmp(op, "mul")) EACH(mp_mul(&a[k], &b[k], &r[k]))
    else if (!strcmp(op, "square")) EACH(mp_sqr(&a[k], &r[k]))
    else if (!strcmp(op, "div")) {
        EACH(mp_div(&a[k], &b[k], &r[k], &rest[k]))
        return fold_all(fold_all(digest, r), rest);
    } else if (!strcmp(op, "modexp")) EACH(mp_exptmod(&a[k], &b[k], &m[k], &r[k]))
    else if (!strcmp(op, "parse")) EACH(mp_read_radix(&r[k], text[k], 10))
    else if (!strcmp(op, "print")) {
        memset(text, 0, sizeof text);
        EACH(mp_to_radix(&a[k], text[k], TEXT, &size, 10))
        for (int k = 0; k < SETS; k++)
            digest = fold(digest, (const uint8_t *)text[k], strlen(text[k]));
        return digest;
    } else exit(2);
    return fold_all(digest, r);
}

static void shaped(uint64_t *state, mp_int *out, uint64_t n, uint64_t kind) {
    uint32_t limbs[LIMBS];
    for (uint64_t i = 0; i < n; i++) {
        uint32_t word = (uint32_t)next(state);
        limbs[i] = kind == 4 ? 0xffffffff
                 : kind == 5 ? 0xaaaaaaaa
                 : kind == 6 ? i == 0
                 : kind == 7 ? i + 1 == n
                 : word;
    }
    must(mp_unpack(out, n, MP_LSB_FIRST, 4, MP_LITTLE_ENDIAN, 0, limbs));
}

static void modulus(mp_int *out, uint64_t choice) {
    uint64_t pick = choice >> 2;
    int bits = PRIMES[pick % 11].bits;
    switch (choice & 3) {
    case 0: mp_set(out, 1); break;
    case 1: mp_set(out, 2); break;
    case 2: must(mp_2expt(out, (int)(pick % 1100))); break;
    default:
        must(mp_2expt(out, bits));
        must(mp_sub_d(out, PRIMES[pick % 11].less, out));
    }
}

static void show(const mp_int *x) {
    uint8_t bytes[LIMBS * 4 * 2];
    size_t n, limbs = mp_pack_count(x, 0, 4);
    must(mp_to_ubin(x, bytes, sizeof bytes, &n));
    printf(" %c", mp_isneg(x) ? '-' : '+');
    for (size_t i = 0; i < n; i++) printf("%02x", bytes[i]);
    must(mp_pack(bytes, sizeof bytes / 4, &limbs, MP_LSB_FIRST, 4, MP_LITTLE_ENDIAN, 0, x));
    printf(":");
    for (size_t i = 0; i < limbs * 4; i++) printf("%02x", bytes[i]);
}

static void corpus(void) {
    mp_int a, b, m, a_size, b_size, x, y;
    uint64_t state = SEED;
    must(mp_init_multi(&a, &b, &m, &a_size, &b_size, &x, &y, NULL));
    for (int i = 0; i < 1024; i++) {
        uint64_t draw = next(&state);
        shaped(&state, &a_size, WIDTHS[i & 7], draw & 7);
        shaped(&state, &b_size, WIDTHS[i >> 3 & 7], draw >> 3 & 7);
        modulus(&m, draw >> 8);
        must(mp_copy(&a_size, &a));
        must(mp_copy(&b_size, &b));
        if (draw >> 6 & 1) must(mp_neg(&a, &a));
        if (draw >> 7 & 1) must(mp_neg(&b, &b));
        printf("%d", i);
        show(&a);
        show(&b);
        show(&m);
        must(mp_add(&a, &b, &x));
        show(&x);
        must(mp_sub(&a, &b, &x));
        show(&x);
        must(mp_mul(&a, &b, &x));
        show(&x);
        must(mp_sqr(&a_size, &x));
        show(&x);
        if (mp_iszero(&b)) {
            printf(" refused refused");
        } else {
            must(mp_div(&a, &b, &x, &y));
            show(&x);
            show(&y);
        }
        must(mp_exptmod(&a_size, &b_size, &m, &x));
        must(mp_mod(&x, &m, &x));
        show(&x);
        printf("\n");
    }
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "corpus")) {
        corpus();
        return 0;
    }
    if (argc != 4) return 2;
    uint64_t bits = strtoull(argv[2], NULL, 10), reps = strtoull(argv[3], NULL, 10);
    if (bits == 0 || bits % 32 || bits / 32 > LIMBS / 2 || reps < SETS) return 2;
    uint64_t digest = measure(argv[1], bits / 32, reps);
    printf("{\"digest\":\"%" PRIu64 "\",\"units\":%" PRIu64 "}\n", digest, reps);
}
