#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    double s[2] = {2.0, 3.0};
    for (uint64_t i = 0; i < n; ++i) {
        s[0] = _mm_cvtsd_f64(_mm_sqrt_pd(_mm_set1_pd(s[0] + (double)(i & 1023))));
        s[1] = _mm_cvtsd_f64(_mm_sqrt_pd(_mm_set1_pd(s[1] * s[0] + 1.0)));
    }
    for (int k = 0; k < 2; ++k) {
        uint64_t bits;
        memcpy(&bits, &s[k], sizeof bits);
        for (unsigned i = 0; i < 8; ++i) sum = sum * 31 + ((bits >> (i * 8)) & 255);
    }
    printf("%lu\n", (unsigned long)sum);
}
