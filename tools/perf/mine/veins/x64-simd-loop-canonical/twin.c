#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef float Four __attribute__((vector_size(16)));

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Four a = {.25f, .5f, .75f, 1.f};
    Four total = {0};
    for (uint64_t i = 0; i < n; i++) {
        total += a;
    }
    float sum = (total[0] + total[1]) + (total[2] + total[3]);
    uint32_t bits;
    memcpy(&bits, &sum, sizeof bits);
    printf("%u\n", bits);
}
