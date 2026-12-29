#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), h = 0;
    double b[1024];
    for (unsigned i = 0; i < 1024; i++) b[i] = i + 1;
    for (uint64_t k = 0; k < n; k++) {
        double *p = b + (k & 63) * 4;
        __m256d a = _mm256_loadu_pd(p), c = _mm256_loadu_pd(p + 256);
        __m256d d = _mm256_loadu_pd(p + 512), e = _mm256_loadu_pd(p + 768);
        __m256d x = _mm256_unpacklo_pd(a, c), y = _mm256_unpackhi_pd(a, c);
        __m256d z = _mm256_unpacklo_pd(d, e), w = _mm256_unpackhi_pd(d, e);
        _mm256_storeu_pd(p, _mm256_permute2f128_pd(x, z, 0x20));
        _mm256_storeu_pd(p + 256, _mm256_permute2f128_pd(y, w, 0x20));
        _mm256_storeu_pd(p + 512, _mm256_permute2f128_pd(x, z, 0x31));
        _mm256_storeu_pd(p + 768, _mm256_permute2f128_pd(y, w, 0x31));
    }
    for (unsigned i = 0; i < sizeof b; i++) h = h * 31 + ((unsigned char *)b)[i];
    printf("%llu\n", (unsigned long long)h);
}
