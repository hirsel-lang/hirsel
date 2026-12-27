#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define AT(i) (*((i) < len ? &dst[i] : (abort(), dst)))

__attribute__((noipa)) static uint64_t fold(const uint8_t *dst, uint64_t len, uint64_t at, uint64_t x) {
    if (at >= len) return x;
    return fold(dst, len, at + 1, x * 31 + dst[at]);
}

__attribute__((noipa)) static uint64_t run(uint8_t *dst, uint64_t len, uint64_t n) {
    uint64_t x = 1;
    for (uint64_t i = 0; i < n; i++) {
        x = (x ^ i) * 0x9e3779b97f4a7c15u;
        AT(x >> 54) = AT(x >> 44 & 1023) + 1;
        AT(x >> 34 & 1023) = AT(x >> 24 & 1023) + 3;
        if (!(x & 0xfffff)) x = fold(dst, len, x >> 54, x);
    }
    return fold(dst, len, 0, x);
}

int main(int argc, char **argv) {
    uint8_t *dst = calloc(1024, 1);
    uint64_t n = strtoull(argv[1], 0, 10), a = run(dst, 1024, n / 2), b = run(dst, 1024, n - n / 2);
    printf("%llu %llu\n", (unsigned long long)a, (unsigned long long)b);
}
