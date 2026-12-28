#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    const __m128i t16 = _mm_setr_epi8(3, 7, 1, 12, 9, 0, 14, 5, 11, 2, 15, 8, 4, 13, 6, 10);
    const __m256i table = _mm256_broadcastsi128_si256(t16);
    const __m256i step = _mm256_setr_epi8(
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
        17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32);
    const __m256i mark = _mm256_set1_epi8(47);
    const __m256i mask15 = _mm256_set1_epi8(15);
    __m256i x = step;
    for (uint64_t i = 0; i < n; i++) {
        __m256i ha = _mm256_and_si256(_mm256_srli_epi16(x, 4), mask15);
        __m256i a = _mm256_shuffle_epi8(table, _mm256_subs_epu8(ha, _mm256_cmpeq_epi8(x, mark)));
        __m256i hb = _mm256_and_si256(_mm256_srli_epi16(a, 4), mask15);
        __m256i b = _mm256_shuffle_epi8(table, _mm256_subs_epu8(hb, _mm256_cmpeq_epi8(a, mark)));
        x = _mm256_add_epi8(_mm256_add_epi8(a, b), _mm256_add_epi8(x, step));
    }
    uint8_t lanes[32];
    _mm256_storeu_si256((__m256i *)lanes, x);
    uint64_t sum = 0;
    for (int i = 0; i < 32; i++) sum = sum * 31 + lanes[i];
    printf("%llu\n", (unsigned long long)sum);
}
