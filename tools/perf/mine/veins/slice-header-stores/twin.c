#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t a[64], x = 7;
    for (uint64_t i = 0; i < 64; i++) a[i] = i;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t lo = i & 31, hi = lo + ((i >> 5) & 7) + 1;
        if (lo > hi || hi > 64) abort();
        const uint32_t *row = a + lo;
        for (uint64_t k = 0; k < hi - lo; k++) x = (x ^ row[k]) + (uint32_t)i;
    }
    uint32_t sum = 0;
    for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((x >> (8 * j)) & 255);
    printf("%u\n", sum);
}
