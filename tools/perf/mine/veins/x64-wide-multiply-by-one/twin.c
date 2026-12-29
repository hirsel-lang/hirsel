#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint64_t x = n ^ UINT64_C(0x9368e53c2f6af274), y = UINT64_C(0x586ccba894e51d39);
    for (uint64_t i = 0; i < n; ++i) {
        __uint128_t v = (__uint128_t)x * 1 + y;
        uint64_t sum = v, top = v >> 64;
        x = sum;
        y = ((y << 27) | (y >> 37)) ^ top;
    }
    uint64_t hash = 7, words[] = {x, y};
    for (unsigned i = 0; i < 2; ++i)
        for (unsigned j = 0; j < 8; ++j)
            hash = hash * 31 + ((words[i] >> (8 * j)) & 255);
    printf("%" PRIu64 "\n", hash);
}
