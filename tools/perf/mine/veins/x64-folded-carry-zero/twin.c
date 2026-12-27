#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t a = 0x9e3779b97f4a7c15, b = 0xbf58476d1ce4e5b9, c = 0x94d049bb133111eb;
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) {
        __uint128_t t = (__uint128_t)a * 0xd6e8feb86659fd93 + b;
        __uint128_t u = (__uint128_t)a * 0xa0761d6478bd642f + (uint64_t)(t >> 64) + c;
        a = t;
        b = u;
        c = u >> 64;
    }
    uint64_t w[3] = {a, b, c}, sum = 0;
    for (int i = 0; i < 24; i++) sum = sum * 31 + (w[i / 8] >> i % 8 * 8 & 255);
    printf("%llu\n", (unsigned long long)sum);
}
