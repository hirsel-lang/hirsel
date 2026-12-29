#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static int64_t kernel(const int64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    int64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        int64_t v = xs[i & mask];
        int64_t sgn = v >> 63;
        int64_t absv = (int64_t)((uint64_t)(v ^ sgn) - (uint64_t)sgn);
        int64_t scaled = v >> 5;
        sum = (int64_t)((uint64_t)sum + (uint64_t)absv + (uint64_t)(scaled ^ sgn));
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    int64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        uint64_t u = ((i + 1ULL) * 0x16e8feb86659fd93ULL) & 0x1fffffffffffffffULL;
        int64_t mag = (int64_t)u;
        xs[i] = ((i & 1ULL) == 0ULL) ? mag : -mag;
    }
    printf("%lld\n", (long long)kernel(xs, 256, n));
    return 0;
}
