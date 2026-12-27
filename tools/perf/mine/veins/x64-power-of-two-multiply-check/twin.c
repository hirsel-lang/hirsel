#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t *xs = malloc(16 * sizeof *xs), sum = 0;
    if (!xs) abort();
    for (int k = 0; k < 16; k++) xs[k] = 7;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t y = xs[(i + 5) & 15];
        if (y >> 62) abort();
        xs[i & 15] = (y << 2 ^ i) & 0xFFFFFFFF;
    }
    for (int k = 0; k < 16; k++)
        for (int j = 0; j < 4; j++) sum = sum * 31 + (xs[k] >> 8 * j & 255);
    free(xs);
    printf("%lu\n", (unsigned long)sum);
}
