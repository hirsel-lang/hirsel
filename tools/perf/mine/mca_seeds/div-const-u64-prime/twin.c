#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t h = 1;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t v = xs[i & mask];
        h = ((h * 257ULL + v) % 1000000007ULL) + (v % 65521ULL);
    }
    return h;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = ((i + 3ULL) * 0xbf58476d1ce4e5b9ULL) & 0xffffffffULL;
    }
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
    return 0;
}
