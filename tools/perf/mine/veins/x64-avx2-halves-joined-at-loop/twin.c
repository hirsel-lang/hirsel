#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline)) static void step(double *x) {
    __m256d t[8];
    for (int i = 0; i < 8; i++) t[i] = _mm256_loadu_pd(x + 4 * i);
    for (int k = 32; k < 36; k++) {
        __m256d low = _mm256_loadu_pd(x + 8 * k), high = _mm256_loadu_pd(x + 8 * k + 4);
        for (int i = 0; i < 4; i++) {
            __m256d v = _mm256_set1_pd(x[8 * k + i]);
            t[2 * i] = _mm256_add_pd(t[2 * i], _mm256_mul_pd(v, low));
            t[2 * i + 1] = _mm256_add_pd(t[2 * i + 1], _mm256_mul_pd(v, high));
        }
    }
    for (int i = 0; i < 8; i++) _mm256_storeu_pd(x + 4 * i, t[i]);
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    double x[288];
    for (int i = 0; i < 288; i++) x[i] = i * 7 % 5;
    for (uint64_t k = 0; k < n; k++) step(x);
    union { double d; uint64_t u; } v = {x[0] + x[13] + x[31]};
    printf("%llu\n", (unsigned long long)v.u);
}
