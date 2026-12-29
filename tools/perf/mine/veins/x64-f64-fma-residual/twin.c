#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t bits = 0;
    for (uint64_t i = 0; i < n; i++) {
        int64_t k = i & 1023;
        double r = (double)k * 0.000002;
        double ar = -0.5 * r;
        double ar2 = r * ar;
        double residual = fma(ar, r, -ar2);
        uint64_t word;
        memcpy(&word, &residual, sizeof word);
        bits += word;
    }
    printf("%" PRIu64 "\n", bits);
}
