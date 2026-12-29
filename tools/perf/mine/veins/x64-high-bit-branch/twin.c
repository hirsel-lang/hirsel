#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

static uint64_t width(uint64_t word) {
    if (!(word & 0x80000000000000ULL)) return 2;
    if (!(word & 0x800000000000ULL)) return 3;
    if (!(word & 0x8000000000ULL)) return 4;
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t word = i + sum;
        sum = ((word << 7) | (word >> 57)) ^ width(word);
    }
    printf("%" PRIu64 "\n", sum);
}
