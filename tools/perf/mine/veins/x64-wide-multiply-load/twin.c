#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    static uint64_t a[64];
    if (argc != 2) return 2;
    for (uint64_t i = 0; i < 64; i++) a[i] = (i + 1) * 0x9e3779b97f4a7c15;
    __uint128_t s = (__uint128_t)2 << 64 | 1;
    uint64_t z = 3;
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) {
        uint64_t k = ((uint64_t)s ^ i) & 63;
        for (uint64_t j = 0; j < 64; j++) z += __builtin_add_overflow(s, (__uint128_t)a[j] * a[k ^ j], &s);
    }
    uint64_t w[3] = {s, s >> 64, z}, sum = 0;
    for (int i = 0; i < 24; i++) sum = sum * 31 + (w[i / 8] >> i % 8 * 8 & 255);
    printf("%llu\n", (unsigned long long)sum);
}
