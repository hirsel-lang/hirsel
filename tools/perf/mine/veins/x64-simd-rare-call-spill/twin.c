#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) static void grow(uint64_t *log, uint64_t x) {
    log[x & 15] = log[x & 15] * 31 + x;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), *log = malloc(64 * 8);
    for (int i = 0; i < 64; i++) log[i] = 7;
    __m128i a = _mm_set1_epi8((char)(log[0] * 5));
    __m128i b = _mm_set1_epi8((char)log[1]), c = _mm_set1_epi8((char)(log[2] * 9));
    __m128i x = _mm_setr_epi8(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
    for (uint64_t i = 0; i < n; i++) {
        __m128i y = _mm_xor_si128(_mm_add_epi8(_mm_xor_si128(x, a), b), c);
        x = _mm_add_epi8(y, _mm_and_si128(_mm_add_epi8(x, a), b));
        if ((i & 1023) == 1023) grow(log, i);
    }
    uint8_t lanes[16];
    memcpy(lanes, &x, 16);
    uint64_t sum = log[15];
    for (int i = 0; i < 16; i++) sum = sum * 31 + lanes[i];
    printf("%llu\n", (unsigned long long)sum);
}
