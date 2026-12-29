#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static uint64_t kernel(uint64_t *xs, uint64_t n, uint64_t pivot) {
    uint64_t lo = 0, hi = n;
    while (lo < hi) {
        if (xs[lo] < pivot) {
            lo++;
        } else {
            hi--;
            uint64_t tmp = xs[lo];
            xs[lo] = xs[hi];
            xs[hi] = tmp;
        }
    }
    return lo;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t xs[256];
    uint64_t s = 0x123456789abcdef0ULL;
    for (uint64_t i = 0; i < 256; i++) {
        s = s * 6364136223846793005ULL + 1442695040888963407ULL;
        xs[i] = s & 1023ULL;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t piv = (i * 37ULL) & 1023ULL;
        sum += kernel(xs, 256, piv);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
