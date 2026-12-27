#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <immintrin.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint8_t dst[128] = {0};
    __m128i a = _mm_set_epi64x(91, 17), b = _mm_set_epi64x(23, 1);
    for (uint64_t i = 0; i < n; i++) {
        uint64_t at = (i & 3) * 32;
        a = _mm_add_epi64(a, b);
        b = _mm_add_epi64(a, b);
        _mm_storeu_si128((__m128i *)(dst + at), _mm_unpacklo_epi64(a, b));
        _mm_storeu_si128((__m128i *)(dst + at + 16), _mm_unpackhi_epi64(a, b));
    }
    uint64_t x = 0;
    for (int i = 0; i < 128; i++) x = x * 31 + dst[i];
    printf("%lu\n", (unsigned long)x);
}
