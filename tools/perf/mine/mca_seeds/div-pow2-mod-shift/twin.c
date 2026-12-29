#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static int64_t kernel(const int64_t *xs, uint64_t len, uint64_t n) {
    uint64_t mask = len - 1;
    int64_t sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        int64_t v = xs[i & mask] ^ sum;
        int64_t q16 = v / 16LL;
        int64_t r16 = v % 16LL;
        int64_t q64 = v / 64LL;
        int64_t r64 = v % 64LL;
        sum = (int64_t)((uint64_t)sum + (uint64_t)((q16 + r16) + (q64 ^ r64)));
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10);
    int64_t xs[256];
    for (uint64_t i = 0; i < 256; i++) {
        uint64_t u = ((i + 5ULL) * 0x04d049bb133111ebULL) & 0x00ffffffffffffffULL;
        int64_t mag = (int64_t)u;
        xs[i] = ((i & 1ULL) == 0ULL) ? mag : -mag;
    }
    printf("%lld\n", (long long)kernel(xs, 256, n));
    return 0;
}
