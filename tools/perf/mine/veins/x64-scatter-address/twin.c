#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t bins[257], x = 271;
    for (unsigned i = 0; i < 256; i++) bins[i] = i;
    for (uint64_t i = 0; i < n; i++) {
        uint32_t j = x & 255, y = bins[j] + (uint32_t)i;
        bins[j] = y;
        x = (y >> 9) ^ (uint32_t)i;
    }
    bins[256] = x;
    uint32_t sum = 0;
    for (unsigned i = 0; i < 257; i++)
        for (unsigned j = 0; j < 4; j++) sum = sum * 31 + ((bins[i] >> (8 * j)) & 255);
    printf("%u\n", sum);
}
