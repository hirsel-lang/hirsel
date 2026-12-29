#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef __m256d V;
__attribute__((noinline)) static void stage(const double *a, const double *b, double *x, uint64_t n, uint64_t step) {
    for (uint64_t i = 0; i < n; i += step) {
        if (i + 4 > n) abort();
        V p = _mm256_loadu_pd(a + i), q = _mm256_loadu_pd(b + i);
        V r = _mm256_sub_pd(_mm256_mul_pd(p, q), q), s = _mm256_add_pd(_mm256_mul_pd(q, q), p);
        V t = _mm256_add_pd(_mm256_mul_pd(r, s), _mm256_mul_pd(p, s));
        _mm256_storeu_pd(x + i, _mm256_sub_pd(_mm256_mul_pd(t, r), _mm256_mul_pd(s, q)));
    }
}
int main(int c, char **v) {
    uint64_t n = strtoull(v[1], 0, 10);
    static double a[1024], b[1024], x[1024];
    for (uint64_t i = 0; i < 1024; i++) a[i] = (double)(i * 7 % 64), b[i] = (double)(i * 5 % 32);
    for (uint64_t k = 0; k < n; k++) stage(a, b, x, 1024, 8u << (k & 1));
    uint64_t sum = n, w;
    for (int i = 0; i < 1024; i++) memcpy(&w, x + i, 8), sum = sum * 31 + w;
    printf("%llu\n", (unsigned long long)sum);
}
