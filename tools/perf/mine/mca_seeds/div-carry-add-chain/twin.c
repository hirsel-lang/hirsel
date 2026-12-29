#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t a0 = 1, a1 = 2, a2 = 3, a3 = 4;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t base = (i * 4ULL) & mask;
        __uint128_t s0 = (__uint128_t)a0 + xs[base];
        __uint128_t s1 = (__uint128_t)a1 + xs[(base + 1ULL) & mask] + (uint64_t)(s0 >> 64);
        __uint128_t s2 = (__uint128_t)a2 + xs[(base + 2ULL) & mask] + (uint64_t)(s1 >> 64);
        uint64_t s3 = a3 + xs[(base + 3ULL) & mask] + (uint64_t)(s2 >> 64);
        a0 = (uint64_t)s0;
        a1 = (uint64_t)s1;
        a2 = (uint64_t)s2;
        a3 = s3;
    }
    return a0 ^ a1 ^ a2 ^ a3;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = (i + 1ULL) * 0xbf58476d1ce4e5b9ULL;
    }
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
    return 0;
}
