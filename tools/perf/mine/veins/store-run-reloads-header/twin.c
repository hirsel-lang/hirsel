#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define PUT(i, x) do { if ((i) >= z->n) abort(); z->p[i] = (x); } while (0)
struct list { uint64_t *restrict p, n; };

__attribute__((noinline)) static void put(struct list *restrict z, uint64_t x, uint64_t y) {
    __uint128_t v = (__uint128_t)x * y;
    PUT(0, (uint64_t)v ^ y);
    PUT(1, (uint64_t)(v >> 64) ^ x);
    v = (__uint128_t)((uint64_t)(v >> 64) ^ y) * x;
    PUT(2, (uint64_t)v ^ x);
    PUT(3, (uint64_t)(v >> 64) ^ y);
    v = (__uint128_t)((uint64_t)(v >> 64) ^ x) * y;
    PUT(4, (uint64_t)v ^ y);
    PUT(5, (uint64_t)(v >> 64) ^ x);
    if (v >> 64 == 77) put(z, y, v);
}

int main(int argc, char **argv) {
    struct list z = {malloc(48), argc + 4};
    uint64_t sum = 0;
    for (int i = 0; i < 6; i++) z.p[i] = 0x9e3779b97f4a7c15;
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) put(&z, z.p[i & 3] ^ i, z.p[(i & 1) + 4]);
    for (int i = 0; i < 48; i++) sum = sum * 31 + (z.p[i / 8] >> i % 8 * 8 & 255);
    printf("%llu\n", (unsigned long long)sum);
}
