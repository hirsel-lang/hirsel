#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t acc = 1;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t w = (xs[i & mask] ^ acc) | 1ULL;
        uint64_t lz = (uint64_t)__builtin_clzll(w);
        uint64_t shifted = w << 3;
        uint64_t tz = shifted == 0 ? 64ULL : (uint64_t)__builtin_ctzll(shifted);
        acc = acc * 31ULL + lz + tz;
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = (i + 7) * 0xbf58476d1ce4e5b9ULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
