#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline))
static size_t fpush(uint64_t *out, const uint64_t *xs, size_t len, uint64_t lo, uint64_t mask, uint64_t delta) {
    size_t k = 0;
    for (size_t i = 0; i < len; i++) {
        if (xs[i] > lo && (xs[i] & mask) != 0)
            out[k++] = xs[i] + delta;
    }
    return k;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), s = 0x4c495354ULL, acc = 0;
    static uint64_t xs[2048], dst[2048];
    for (size_t i = 0; i < 2048; i++) {
        s = s * 6364136223846793005ULL + 1442695040888963407ULL;
        xs[i] = s;
    }
    for (uint64_t r = 0; r < n; r++) {
        size_t k = fpush(dst, xs, 2048, (r & 7ULL) << 56, 15ULL, 17ULL + r);
        acc += (uint64_t)k ^ dst[0] ^ dst[k - 1];
    }
    printf("%llu\n", (unsigned long long)acc);
}
