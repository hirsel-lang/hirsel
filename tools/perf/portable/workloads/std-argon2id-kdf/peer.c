#include <argon2.h>
#include "encoding.h"
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef struct { uint32_t m, t, p; } Cost;
static const Cost profiles[] = {{19456, 2, 1}, {65536, 3, 1}, {65536, 3, 4}};
typedef struct {
    uint8_t password[64], salt[32], key[24], data[12];
    uint32_t plen, slen, klen, dlen;
} Input;

static void require(int ok, const char *what) {
    if (!ok) {
        fprintf(stderr, "%s\n", what);
        exit(1);
    }
}

static void generate(uint8_t *out, uint32_t size, uint64_t state) {
    for (uint32_t i = 0; i < size; i++) {
        uint64_t z = state += UINT64_C(0x9e3779b97f4a7c15);
        z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
        out[i] = (uint8_t)(z ^ (z >> 31));
    }
}

static Input input(unsigned i) {
    static const uint32_t passwords[] = {0, 7, 32, 64}, keys[] = {0, 0, 16, 24};
    Input x = {.plen = passwords[i], .slen = 8 * (i + 1), .klen = keys[i]};
    uint64_t seed = 0x41524732 + i * UINT64_C(0x10000001);
    generate(x.password, x.plen, seed ^ 0x505744);
    generate(x.salt, x.slen, seed ^ 0x53414c);
    generate(x.key, x.klen, seed ^ 0x4b4559);
    return x;
}

static void hex(const uint8_t *bytes, uint32_t n) {
    for (uint32_t i = 0; i < n; i++) printf("%02x", bytes[i]);
}

static void record(const Input *x) {
    printf("input "); hex(x->password, x->plen); putchar('\n');
    printf("input "); hex(x->salt, x->slen); putchar('\n');
    printf("input "); hex(x->key, x->klen); putchar('\n');
    printf("input "); hex(x->data, x->dlen); putchar('\n');
}

static int raw(const Input *x, Cost c, uint8_t tag[32]) {
    return argon2id_hash_raw(c.t, c.m, c.p, x->password, x->plen, x->salt, x->slen, tag, 32);
}

static int verify(Input *x, const char *phc) {
    if (!x->klen) return argon2id_verify(phc, x->password, x->plen);
    uint8_t salt[32], expected[32], actual[32];
    argon2_context ctx = {
        .pwd = x->password, .pwdlen = x->plen, .salt = salt, .saltlen = sizeof salt,
        .out = expected, .outlen = sizeof expected
    };
    require(decode_string(&ctx, phc, Argon2_id) == ARGON2_OK && ctx.outlen == 32, "decode");
    ctx.secret = x->key;
    ctx.secretlen = x->klen;
    ctx.ad = x->data;
    ctx.adlen = x->dlen;
    ctx.out = actual;
    return argon2id_verify_ctx(&ctx, (const char *)expected);
}

static void answer(Input *x, Cost c) {
    uint8_t tag[32];
    char phc[192], changed[192];
    argon2_context ctx = {
        .out = tag, .outlen = sizeof tag, .pwd = x->password, .pwdlen = x->plen,
        .salt = x->salt, .saltlen = x->slen, .secret = x->key, .secretlen = x->klen,
        .ad = x->data, .adlen = x->dlen, .t_cost = c.t, .m_cost = c.m,
        .lanes = c.p, .threads = c.p, .version = ARGON2_VERSION_13
    };
    if (x->klen) {
        require(argon2id_ctx(&ctx) == ARGON2_OK, "context");
        require(encode_string(phc, sizeof phc, &ctx, Argon2_id) == ARGON2_OK, "encode");
    } else {
        require(raw(x, c, tag) == ARGON2_OK, "raw");
        require(argon2id_hash_encoded(c.t, c.m, c.p, x->password, x->plen, x->salt,
                                      x->slen, 32, phc, sizeof phc) == ARGON2_OK, "PHC");
    }
    printf("raw "); hex(tag, sizeof tag); printf("\nphc %s\n", phc);
    require(verify(x, phc) == ARGON2_OK, "valid tag");
    tag[31] ^= 1;
    require(encode_string(changed, sizeof changed, &ctx, Argon2_id) == ARGON2_OK, "flip");
    require(verify(x, changed) == ARGON2_VERIFY_MISMATCH, "one-bit mismatch");
    printf("flip %s\nverify true false\n", changed);
}

static void oracle(char **bad) {
    Input v = {.plen = 32, .slen = 16, .klen = 8, .dlen = 12};
    memset(v.password, 1, v.plen);
    memset(v.salt, 2, v.slen);
    memset(v.key, 3, v.klen);
    memset(v.data, 4, v.dlen);
    record(&v);
    answer(&v, (Cost){32, 3, 4});
    for (unsigned i = 0; i < 4; i++) {
        Input x = input(i);
        record(&x);
        for (unsigned j = 0; j < 3; j++) answer(&x, profiles[j]);
    }
    for (unsigned i = 0; i < 10; i++) {
        int status = argon2id_verify(bad[i], "password", 8);
        if (status != ARGON2_DECODING_FAIL && status != ARGON2_OUTPUT_TOO_SHORT) {
            fprintf(stderr, "malformed case %u returned %d\n", i, status);
            exit(1);
        }
        printf("reject %s\n", bad[i]);
    }
}

static void count(const char *ctl, const char *ack, const char *command) {
    int out = open(ctl, O_WRONLY);
    ssize_t n = (ssize_t)strlen(command);
    require(out >= 0 && write(out, command, n) == n, "perf.ctl");
    close(out);
    int in = open(ack, O_RDONLY);
    char got[5];
    for (size_t at = 0; at < sizeof got; at += n) {
        n = read(in, got + at, sizeof got - at);
        require(n > 0, "perf.ack");
    }
    require(!memcmp(got, "ack\n", sizeof got), "perf.ack");
    close(in);
}

static uint64_t now(void) {
    struct timespec t;
    require(clock_gettime(CLOCK_MONOTONIC, &t) == 0, "clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

int main(int argc, char **argv) {
    if (argc == 12 && !strcmp(argv[1], "oracle")) {
        oracle(argv + 2);
        return 0;
    }
    require((argc == 3 || argc == 5) && !strcmp(argv[1], "time") &&
            strlen(argv[2]) == 1 && argv[2][0] >= '0' && argv[2][0] <= '2', "arguments");
    Cost c = profiles[argv[2][0] - '0'];
    Input x = input(1);
    uint8_t tag[32];
    int counted = argc == 5 && !access(argv[3], F_OK);
    if (counted) count(argv[3], argv[4], "enable\n");
    uint64_t start = now();
    int status = raw(&x, c, tag);
    uint64_t ns = now() - start;
    if (counted) count(argv[3], argv[4], "disable\n");
    require(status == ARGON2_OK, "derive");
    printf("{\"tag\":\""); hex(tag, sizeof tag);
    printf("\",\"working_kib\":%u,\"kernel_ns\":%" PRIu64 "}\n", c.m, ns);
    return 0;
}
