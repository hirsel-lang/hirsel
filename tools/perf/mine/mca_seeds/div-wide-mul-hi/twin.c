#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t h = 0x9e3779b97f4a7c15ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t a = h ^ xs[i & mask];
        uint64_t b = xs[(i + 1ULL) & mask] + 0xa0761d6478bd642fULL;
        __uint128_t prod = (__uint128_t)a * (__uint128_t)b;
        h = (uint64_t)(prod >> 64) ^ (uint64_t)prod;
    }
    return h;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = (i + 1ULL) * 0xe7037ed1a0b428dbULL;
    }
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
    return 0;
}
