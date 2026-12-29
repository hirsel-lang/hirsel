#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t h = 0x123456789abcdef0ULL;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t w = __builtin_bswap64(xs[i & mask] ^ h);
        uint64_t r = (w << 17) | (w >> 47);
        h = r + __builtin_bswap64(h);
    }
    return h;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = (i + 3) * 0x94d049bb133111ebULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
