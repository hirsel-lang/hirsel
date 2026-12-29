#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static inline uint32_t rotl32(uint32_t x, unsigned r) { return (x << r) | (x >> (32 - r)); }

__attribute__((noinline)) static uint32_t kernel(uint64_t n) {
    uint32_t a = 0x61707865u, b = 0x3320646eu, c = 0x79622d32u, d = 0x6b206574u;
    for (uint64_t i = 0; i < n; i++) {
        a += b; d = rotl32(d ^ a, 16);
        c += d; b = rotl32(b ^ c, 12);
        a += b; d = rotl32(d ^ a, 8);
        c += d; b = rotl32(b ^ c, 7);
    }
    return a ^ b ^ c ^ d;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    printf("%u\n", kernel(n));
}
