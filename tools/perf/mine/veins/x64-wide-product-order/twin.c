#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t x = 0x76543210fedcba98ULL, y = 0x123456789abcdef0ULL;
    for (uint64_t i = 0; i < n; ++i) {
        __uint128_t a = (__uint128_t)x * 0x9e3779b97f4a7c15ULL;
        __uint128_t b = (__uint128_t)y * 0xd6e8feb86659fd93ULL;
        x = x * 31 + (a < b);
        y = y * 53 + i;
    }
    uint64_t sum = 0, words[] = {x, y};
    for (unsigned i = 0; i < 16; ++i)
        sum = sum * 31 + ((words[i / 8] >> (i % 8 * 8)) & 255);
    printf("%llu\n", (unsigned long long)sum);
}
