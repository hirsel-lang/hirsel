#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    int32_t codes[8] = {3, -5, 7, 11, -13, 17, 19, -23};
    double ys[4] = {0};
    __m128d scale = _mm_set1_pd(0.03125);
    __m128i w = _mm_setzero_si128();
    for (uint64_t i = 0; i < n; i++) {
        w = _mm_add_epi32(w, _mm_loadu_si128((__m128i *)(codes + i % 5)));
        _mm_storeu_pd(ys, _mm_mul_pd(_mm_cvtepi32_pd(w), scale));
        _mm_storeu_pd(ys + 2, _mm_mul_pd(_mm_cvtepi32_pd(_mm_shuffle_epi32(w, 0xee)), scale));
        __asm__("" : : "r"(ys), "r"(codes) : "memory");
    }
    uint8_t bytes[32];
    memcpy(bytes, ys, 32);
    for (int i = 0; i < 32; i++) sum = sum * 31 + bytes[i];
    printf("%lu\n", (unsigned long)sum);
}
