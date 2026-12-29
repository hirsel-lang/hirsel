#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t w = xs[i & mask] ^ sum;
        sum += (uint64_t)__builtin_popcountll(w);
    }
    return sum;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) xs[i] = (i + 1) * 0x9e3779b97f4a7c15ULL;
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
}
