#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    __m128d scale = _mm_set1_pd(1.0 / 32768.0);
    __m128i step = _mm_setr_epi32(12289, -40961, 7, 65537);
    __m128i w = _mm_setr_epi32(1, -2, 30000, -40000);
    double kept[32] = {0};
    for (uint64_t i = 0; i < n; i++) {
        double *at = kept + (i % 8) * 4;
        _mm_storeu_pd(at, _mm_mul_pd(_mm_cvtepi32_pd(w), scale));
        _mm_storeu_pd(at + 2, _mm_mul_pd(_mm_cvtepi32_pd(_mm_unpackhi_epi64(w, w)), scale));
        w = _mm_add_epi32(w, step);
    }
    uint8_t bytes[sizeof kept];
    memcpy(bytes, kept, sizeof kept);
    for (int i = 0; i < 256; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
