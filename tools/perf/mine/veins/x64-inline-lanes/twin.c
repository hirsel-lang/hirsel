#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <immintrin.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), x = 0;
    uint8_t dst[16];
    __m128i a = _mm_setr_epi16(1,2,3,4,5,6,7,8);
    __m128i b = _mm_setr_epi16(3,5,7,9,11,13,15,17);
    for (uint64_t i = 0; i < n; i++) {
        a = _mm_mullo_epi16(a, b);
        _mm_storeu_si128((__m128i *)dst, a);
        x += dst[i & 15];
    }
    printf("%lu\n", (unsigned long)x);
}
