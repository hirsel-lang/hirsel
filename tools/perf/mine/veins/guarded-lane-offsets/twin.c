#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <immintrin.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t size = 1024, at = 0;
    uint8_t *dst = calloc(size, 1);
    if (!dst) return 1;
    __m128i v = _mm_setr_epi8(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
    for (uint64_t i = 0; i < n; i++) {
        v = _mm_add_epi8(v, _mm_set1_epi8((char)i));
        if (size - at >= 64) {
            _mm_storeu_si128((__m128i *)(dst + at), v);
            _mm_storeu_si128((__m128i *)(dst + at + 16), v);
            _mm_storeu_si128((__m128i *)(dst + at + 32), v);
            _mm_storeu_si128((__m128i *)(dst + at + 48), v);
        }
        at = (at + 73) & 1023;
    }
    uint64_t x = 0;
    for (uint64_t i = 0; i < size; i++) x = x * 31 + dst[i];
    printf("%lu\n", (unsigned long)x);
    free(dst);
}
