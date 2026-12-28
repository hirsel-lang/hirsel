#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static inline uint64_t load64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
__attribute__((noinline)) static uint64_t hash_range(const uint8_t *data, uint64_t start, uint64_t end) {
    uint64_t h = end - start, at = start;
    if (h < 8) return h;
    while (end - at > 16) {
        __uint128_t p = (__uint128_t)(h ^ load64(data + at)) * (load64(data + at + 8) ^ 0x9e3779b97f4a7c15ULL);
        h = (uint64_t)(p >> 64) ^ (uint64_t)p;
        at += 16;
    }
    uint64_t first = load64(data + (at < end - 8 ? at : end - 8));
    __uint128_t p = (__uint128_t)(h ^ first) * (load64(data + end - 8) ^ 0x9e3779b97f4a7c15ULL);
    return (uint64_t)(p >> 64) ^ (uint64_t)p;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *data = malloc(4096);
    for (uint64_t i = 0; i < 4096; i++) data[i] = (uint8_t)(i * 37 + 13);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t a = (i * 19) & 1023, b = (i * 23 + 5) & 1023;
        sum = sum * 31 + (hash_range(data, a, a + 128 + (i & 63)) ^ hash_range(data, b, b + 96 + (i & 63)));
    }
    printf("%llu\n", (unsigned long long)sum); free(data); return 0;
}
