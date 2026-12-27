#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    __m128 scale = _mm_setr_ps(.75f, 1.25f, 2.5f, 3.75f);
    __m128i x = _mm_setr_epi32(11, 222, 3333, 44444);
    for (uint64_t i = 0; i < n; i++) {
        __m128i y = _mm_cvttps_epi32(_mm_mul_ps(_mm_cvtepi32_ps(x), scale));
        if (_mm_movemask_epi8(_mm_cmpeq_epi32(y, _mm_set1_epi32(INT32_MIN)))) abort();
        x = _mm_and_si128(_mm_add_epi32(x, y), _mm_set1_epi32(65535));
    }
    uint8_t lanes[16];
    _mm_storeu_si128((__m128i *)lanes, x);
    uint64_t sum = 0;
    for (int i = 0; i < 16; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
