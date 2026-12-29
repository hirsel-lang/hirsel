#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint32_t kernel(const uint32_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint32_t acc = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t x = xs[i & mask] ^ acc;
        x = ((x & 0x55555555u) << 1) | ((x >> 1) & 0x55555555u);
        x = ((x & 0x33333333u) << 2) | ((x >> 2) & 0x33333333u);
        x = ((x & 0x0f0f0f0fu) << 4) | ((x >> 4) & 0x0f0f0f0fu);
        x = __builtin_bswap32(x);
        uint32_t par = (uint32_t)__builtin_popcount(x) & 1u;
        acc = x + par;
    }
    return acc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint32_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = (uint32_t)(i + 5) * 2654435761u;
    printf("%u\n", kernel(xs, 256, n));
}
