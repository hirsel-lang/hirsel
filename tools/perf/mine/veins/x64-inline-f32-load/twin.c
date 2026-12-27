#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Four __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    float x[8] = {1, 2, 3, 4, 5, 6, 7, 8};
    Four total = {0};
    for (uint64_t i = 0; i < n; i++) {
        Four v;
        memcpy(&v, x + (i & 3), sizeof v);
        total += v;
    }
    float sum = (total[0] + total[1]) + (total[2] + total[3]);
    uint32_t bits;
    memcpy(&bits, &sum, sizeof bits);
    printf("%u\n", bits);
}
