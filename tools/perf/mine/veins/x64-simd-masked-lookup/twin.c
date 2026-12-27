#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <tmmintrin.h>

__attribute__((target("ssse3")))
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10);
    const __m128i table = _mm_setr_epi8(3, 7, 1, 12, 9, 0, 14, 5, 11, 2, 15, 8, 4, 13, 6, 10);
    const __m128i step = _mm_setr_epi8(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
    const __m128i mask = _mm_set1_epi8(15);
    __m128i x = step;
    for (uint64_t i = 0; i < n; i++)
        x = _mm_add_epi8(_mm_shuffle_epi8(table, _mm_and_si128(x, mask)), _mm_add_epi8(x, step));
    uint8_t lanes[16];
    _mm_storeu_si128((__m128i *)lanes, x);
    uint64_t sum = 0;
    for (int i = 0; i < 16; i++) sum = sum * 31 + lanes[i];
    printf("%llu\n", (unsigned long long)sum);
}
