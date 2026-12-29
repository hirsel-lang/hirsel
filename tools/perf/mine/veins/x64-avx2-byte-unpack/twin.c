#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    const __m256i step = _mm256_setr_epi8(
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
        17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32);
    __m256i a = step;
    __m256i b = _mm256_add_epi8(step, _mm256_set1_epi8(37));
    for (uint64_t i = 0; i < n; i++) {
        __m256i u0 = _mm256_unpacklo_epi8(a, b);
        __m256i u1 = _mm256_unpackhi_epi8(a, b);
        a = _mm256_add_epi8(u0, step);
        b = _mm256_add_epi8(u1, a);
    }
    uint8_t lanes[32];
    _mm256_storeu_si256((__m256i *)lanes, _mm256_add_epi8(a, b));
    uint64_t sum = 0;
    for (int i = 0; i < 32; i++) sum = sum * 31 + lanes[i];
    printf("%llu\n", (unsigned long long)sum);
}
