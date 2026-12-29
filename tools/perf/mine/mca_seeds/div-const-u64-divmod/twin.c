#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(const uint64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t v = xs[i & mask] ^ sum;
        uint64_t q10 = v / 10ULL;
        uint64_t r10 = v % 10ULL;
        uint64_t q7 = v / 7ULL;
        uint64_t r7 = v % 7ULL;
        sum += (q10 ^ r10) + (q7 + r7);
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        xs[i] = (i + 1ULL) * 0x9e3779b97f4a7c15ULL;
    }
    printf("%llu\n", (unsigned long long)kernel(xs, 256, n));
    return 0;
}
