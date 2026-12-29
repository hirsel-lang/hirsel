#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t n, uint64_t key) {
    uint64_t base = 0;
    uint64_t len = n;
    while (len > 1) {
        uint64_t half = len >> 1;
        uint64_t mid = base + half;
        base = (xs[mid] <= key) ? mid : base;
        len -= half;
    }
    return base;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = i * 5ULL + 3ULL;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t key = (i * 19ULL) & 1023ULL;
        sum += kernel(xs, 256, key);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
