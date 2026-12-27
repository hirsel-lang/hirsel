#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static __m128i before(__m128i ends, __m128i at) {
    return _mm_subs_epu8(_mm_set1_epi8(8), _mm_subs_epu8(ends, at));
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    const __m128i ends = _mm_setr_epi8(8, 8, 8, 8, 8, 8, 8, 8, 16, 16, 16, 16, 16, 16, 16, 16);
    __m128i x = _mm_setr_epi8(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
    for (uint64_t i = 0; i < n; i++) x = _mm_add_epi8(_mm_xor_si128(x, before(ends, x)), _mm_set1_epi8(57));
    uint8_t lanes[16];
    _mm_storeu_si128((__m128i *)lanes, x);
    for (int k = 0; k < 16; k++) sum = sum * 31 + lanes[k];
    printf("%lu\n", (unsigned long)sum);
}
