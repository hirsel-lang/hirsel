#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#define ROW(p) _mm256_loadu_si256((const __m256i *)(p))
__attribute__((noipa)) static void fold(uint32_t *out, uint64_t n, const uint32_t *s, uint64_t len,
                                        const uint32_t *at, const uint32_t *by, uint64_t i, uint64_t j, uint64_t k) {
    for (uint64_t x = 0; x < n / 8; x++) {
        uint64_t from = at[i + x] + k;
        if (from + 16 > len) abort();
        __m256i far = _mm256_xor_si256(ROW(s + from + 8), _mm256_set1_epi32(by[j + x * 2 + 1]));
        __m256i near = _mm256_xor_si256(ROW(s + from), _mm256_set1_epi32(by[j + x * 2]));
        _mm256_storeu_si256((__m256i *)(out + x * 8), _mm256_xor_si256(_mm256_max_epu32(near, far), ROW(out + x * 8)));
    }
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    static uint32_t s[2048], at[2048], by[2048], sums[1024];
    for (uint32_t i = 0; i < 2048; i++) s[i] = i * 40503 + i / 9, at[i] = i * 7 & 1023, by[i] = i * 9973 + 77;
    uint64_t n = strtoull(argv[1], 0, 10);
    for (uint64_t t = 0; t < n; t++) fold(sums, 1024, s, 2048, at, by, t & 63, t & 127, t & 255);
    uint32_t sum = 0;
    for (int i = 0; i < 1024; i++) sum = sum * 31 + sums[i];
    printf("%u\n", sum);
}
