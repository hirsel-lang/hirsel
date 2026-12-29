#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), h = n, w[16];
    double x[1024];
    for (unsigned i = 0; i < 1024; i++) x[i] = i * 7 % 64;
    __m256d s[4] = {_mm256_setzero_pd(), _mm256_setzero_pd(), _mm256_setzero_pd(), _mm256_setzero_pd()};
    for (uint64_t k = 0; k < n; k++) {
        double *p = x + (k & 63) * 8;
        __m256d a = _mm256_loadu_pd(p), b = _mm256_loadu_pd(p + 4), c = _mm256_set1_pd(x[(k & 511) + 512]);
        s[0] = _mm256_fmadd_pd(a, c, s[0]);
        s[1] = _mm256_fmadd_pd(b, c, s[1]);
        s[2] = _mm256_fnmadd_pd(a, c, s[2]);
        s[3] = _mm256_fnmadd_pd(b, c, s[3]);
    }
    memcpy(w, s, sizeof w);
    for (unsigned i = 0; i < 16; i++) h = h * 31 + w[i];
    printf("%llu\n", (unsigned long long)h);
}
