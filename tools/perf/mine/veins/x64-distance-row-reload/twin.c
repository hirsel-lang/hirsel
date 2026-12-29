#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), h = 1;
    uint64_t a[257], b[257] = {0}, *prev = a, *row = b;
    for (uint64_t j = 0; j < 257; ++j) prev[j] = j;
    for (uint64_t i = 0; i < n; ++i) {
        row[0] = i & 255;
        for (uint64_t j = 0; j < 256; ++j) {
            uint64_t diag = prev[j] + ((i ^ j) & 1);
            uint64_t left = row[j] + 1;
            uint64_t up = prev[j + 1] + 1;
            uint64_t best = left < up ? left : up;
            row[j + 1] = diag < best ? diag : best;
        }
        h = h * 31 + row[256];
        uint64_t *old = row;
        row = prev;
        prev = old;
    }
    for (uint64_t j = 0; j < 257; ++j) h = h * 31 + prev[j];
    printf("%llu\n", (unsigned long long)h);
    return 0;
}
