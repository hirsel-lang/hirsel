#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define F(s, k) s = _mm_xor_si128(_mm_xor_si128(_mm_clmulepi64_si128(s, by, 0x00), _mm_clmulepi64_si128(s, by, 0x11)), \
    _mm_shuffle_epi8(_mm_loadu_si128((const __m128i *)(p + k)), rev))
__attribute__((noinline, target("pclmul,ssse3"))) static __m128i folded(const uint8_t *raw, uint64_t n) {
    __m128i by = _mm_set_epi64x(0x8833794c, 0xe6228b11), a = _mm_set_epi64x(2, 1), b = _mm_set_epi64x(4, 3);
    __m128i rev = _mm_set_epi8(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    for (uint64_t i = 0; i < n; i++) {
        const uint8_t *p = raw + i % 128 * 32;
        F(a, 0);
        F(b, 16);
    }
    return _mm_xor_si128(a, b);
}
int main(int argc, char **argv) {
    static uint8_t raw[4096];
    if (argc != 2) return 2;
    for (uint64_t i = 0; i < 4096; i++) raw[i] = (i * i * 7 + i * 13) >> 3 & 255;
    uint64_t w[2];
    _mm_storeu_si128((__m128i *)w, folded(raw, strtoull(argv[1], NULL, 10)));
    printf("%llu\n", (unsigned long long)(w[0] ^ w[1]));
}
