#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t mix(uint64_t x) {
    __uint128_t v = (__uint128_t)(x ^ 0x9e3779b97f4a7c15ULL) * 0xd6e8feb86659fd93ULL;
    return (uint64_t)(v >> 64) ^ (uint64_t)v;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), x = 0x76543210fedcba98ULL;
    for (uint64_t i = 0; i < n; ++i) x = mix(x);
    uint64_t sum = 0;
    for (unsigned i = 0; i < 8; ++i) sum = sum * 31 + ((x >> (8 * i)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
