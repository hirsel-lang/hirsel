#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint32_t fold(const uint32_t *a, uint64_t size, uint64_t n) {
    uint32_t x = 7;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t lo = i & 31, hi = lo + ((i >> 5) & 15) + 1;
        for (uint64_t k = lo; k < hi; k++) {
            if (k >= size) abort();
            x = (x ^ a[k]) + (uint32_t)i;
        }
    }
    return x;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t a[64];
    for (uint64_t i = 0; i < 64; i++) a[i] = i;
    uint32_t x = fold(a, 64, n);
    uint32_t sum = 0;
    for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((x >> (8 * j)) & 255);
    printf("%u\n", sum);
}
