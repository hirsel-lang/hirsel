#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static int32_t total(__m128i v) {
    __m128i s = _mm_add_epi32(v, _mm_shuffle_epi32(v, 0x4e));
    return _mm_cvtsi128_si32(_mm_add_epi32(s, _mm_shuffle_epi32(s, 0xb1)));
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    __m128i v = _mm_setr_epi32(1, 2, 3, 4);
    uint32_t h = 1;
    for (uint64_t i = 0; i < n; i++) {
        h = (h ^ total(v)) * 31;
        v = _mm_add_epi32(v, _mm_set1_epi32(h));
    }
    printf("%d\n", (int32_t)h);
}
