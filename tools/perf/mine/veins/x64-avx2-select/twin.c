#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static void run(float *d, uint32_t *c, uint64_t n) {
    __m256i one = _mm256_set1_epi32(1);
    for (uint64_t i = 0; i < n; i++) {
        __m256i *at = (__m256i *)(c + (i & 31) * 8), x = _mm256_loadu_si256(at);
        __m256 a = _mm256_loadu_ps(d + (i & 31) * 8), b = _mm256_loadu_ps(d + 256 + (i * 5 & 31) * 8);
        __m256i odd = _mm256_cmpeq_epi32(_mm256_and_si256(x, one), one);
        __m256 y = _mm256_blendv_ps(b, _mm256_min_ps(a, b), _mm256_castsi256_ps(odd));
        __m256i sum = _mm256_add_epi32(x, _mm256_castps_si256(y));
        _mm256_storeu_si256(at, _mm256_xor_si256(sum, _mm256_srli_epi32(x, 3)));
    }
}

int main(int argc, char **argv) {
    static float d[512];
    static uint32_t c[256];
    uint64_t sum = 0;
    for (uint64_t i = 0; i < 512; i++) d[i] = i * 37 % 509, c[i & 255] = (uint32_t)(i * 2654435761);
    run(d, c, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 256; i++) sum = sum * 31 + c[i];
    printf("%lu\n", (unsigned long)sum);
}
