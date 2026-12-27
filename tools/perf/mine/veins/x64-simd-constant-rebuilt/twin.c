#include <emmintrin.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static void mix(__m128i *x, unsigned long turns) {
    __m128i odd = _mm_setr_epi8(3, 141, 59, 26, 53, 58, 97, 93, 23, 84, 62, 64, 33, 83, 27, 95);
    __m128i add = _mm_setr_epi8(2, 71, 82, 81, 82, 84, 59, 4, 52, 35, 36, 2, 87, 47, 13, 52);
    __m128i flip = _mm_setr_epi8(14, 142, 13, 56, 23, 73, 95, 4, 88, 1, 68, 87, 24, 20, 96, 98);
    for (unsigned long i = 0; i < turns; i++)
        *x = _mm_xor_si128(_mm_add_epi8(_mm_xor_si128(*x, odd), add), flip);
}

int main(int argc, char **argv) {
    unsigned long n = strtoul(argv[1], 0, 10), sum = 0;
    __m128i x = _mm_setr_epi8(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
    unsigned char lanes[16];
    for (unsigned long i = 0; i < n; i++) mix(&x, 1 + (i & 1));
    _mm_storeu_si128((__m128i *)lanes, x);
    for (int i = 0; i < 16; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", sum);
}
