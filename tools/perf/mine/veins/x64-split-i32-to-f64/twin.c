#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    __m128i step = _mm_setr_epi32(65537, -12289, 40009, -7);
    __m128i codes = _mm_setr_epi32(-40000, 30000, -2, 1);
    __m256i totals = _mm256_setzero_si256();
    for (uint64_t i = 0; i < n; i++) {
        __m256d values = _mm256_cvtepi32_pd(codes);
        totals = _mm256_add_epi64(totals, _mm256_castpd_si256(values));
        codes = _mm_add_epi32(codes, step);
    }
    uint8_t bytes[32];
    memcpy(bytes, &totals, sizeof bytes);
    for (int i = 0; i < 32; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
