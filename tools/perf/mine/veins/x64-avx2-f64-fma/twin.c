#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), h = n;
    double x[1024];
    for (unsigned i = 0; i < 1024; i++) x[i] = i * 7 % 64;
    __m256d minus = _mm256_set1_pd(-1);
    for (uint64_t k = 0; k < n; k++) {
        double *p = x + (k & 127) * 4;
        _mm256_storeu_pd(p, _mm256_fmadd_pd(_mm256_loadu_pd(p), minus, _mm256_loadu_pd(p + 512)));
    }
    for (unsigned i = 0; i < 1024; i++) {
        union { double d; uint64_t u; } v = {x[i]};
        h = h * 31 + v.u;
    }
    printf("%llu\n", (unsigned long long)h);
}
