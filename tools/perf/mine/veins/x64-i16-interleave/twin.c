#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <immintrin.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    __m128i a = _mm_setr_epi16(1,2,3,4,5,6,7,8), b = _mm_set1_epi16(21);
    for (uint64_t i = 0; i < n; i++) {
        __m128i c = _mm_unpacklo_epi16(a, b);
        b = _mm_add_epi16(b, a);
        a = _mm_add_epi16(c, b);
    }
    printf("%d\n", _mm_movemask_epi8(a));
}
