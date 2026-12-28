#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    volatile uint8_t places[16];
    uint8_t copy[16], lanes[16];
    for (int i = 0; i < 16; i++) places[i] = (i * 11 + 5) & 17;
    for (int i = 0; i < 16; i++) copy[i] = places[i];
    __m128i order = _mm_loadu_si128((const __m128i *)copy);
    const __m128i step = _mm_setr_epi8(1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16);
    __m128i x = step;
    for (uint64_t i = 0; i < n; i++) {
        __m128i index = _mm_adds_epu8(order, _mm_set1_epi8(0x70));
        x = _mm_add_epi8(_mm_shuffle_epi8(x, index), _mm_add_epi8(x, step));
    }
    _mm_storeu_si128((__m128i *)lanes, x);
    for (int i = 0; i < 16; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
