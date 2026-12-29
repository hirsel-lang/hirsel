#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    static uint64_t xs[68];
    uint64_t sum = 0;
    for (uint64_t i = 0; i < 68; i++) xs[i] = (i + 1) * 0x9e3779b97f4a7c15 >> 32;
    __m256i x = _mm256_loadu_si256((__m256i *)(xs + 64));
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) {
        uint64_t *p = xs + (i & 7) * 4;
        __m256i a = _mm256_loadu_si256((__m256i *)p), b = _mm256_loadu_si256((__m256i *)(p + 32));
        __m256i odd = _mm256_mul_epu32(_mm256_srli_epi64(x, 32), b);
        x = _mm256_add_epi64(_mm256_mul_epu32(x, a), odd);
    }
    _mm256_storeu_si256((__m256i *)(xs + 64), x);
    for (int i = 0; i < 68; i++) sum = sum * 31 + xs[i];
    printf("%lu\n", (unsigned long)sum);
}
