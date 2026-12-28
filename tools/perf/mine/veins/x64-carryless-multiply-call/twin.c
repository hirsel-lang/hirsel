#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t words[64];
__attribute__((noinline, target("pclmul"))) static __m128i fold(uint64_t n) {
    __m128i by = _mm_set_epi64x(0x081f6054a7842df4, 0x6ae3efbb9dd441f3), a = _mm_set_epi64x(2, 1);
    for (uint64_t i = 0; i < n; i++) {
        __m128i next = _mm_loadu_si128((__m128i *)(words + i % 32 * 2));
        __m128i low = _mm_clmulepi64_si128(a, by, 0x00), high = _mm_clmulepi64_si128(a, by, 0x11);
        a = _mm_xor_si128(_mm_xor_si128(low, high), next);
    }
    return a;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    words[0] = 1;
    for (int i = 1; i < 64; i++) words[i] = words[i - 1] * 6364136223846793005u + 1;
    uint64_t w[2], sum = 0;
    _mm_storeu_si128((__m128i *)w, fold(strtoull(argv[1], 0, 10)));
    for (int i = 0; i < 16; i++) sum = sum * 31 + (w[i / 8] >> (i % 8 * 8) & 255);
    printf("%lu\n", (unsigned long)sum);
}
