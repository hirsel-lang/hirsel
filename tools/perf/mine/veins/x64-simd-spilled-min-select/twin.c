#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static void perturb(float *d, uint64_t i) {
    if (i > 255) perturb(d, i / 256);
    else d[0] = (float)i;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    float d[512];
    for (int i = 0; i < 512; i++) d[i] = (i * 37) % 509;
    __m128 a = _mm_loadu_ps(d + 12);
    __m128i x = _mm_setzero_si128();
    for (uint64_t i = 0; i < n; i++) {
        __m128 v = _mm_loadu_ps(d + (i & 127) * 4);
        x = _mm_add_epi32(x, _mm_castps_si128(_mm_min_ps(v, a)));
        if ((i & 1023) == 1023) perturb(d, i);
    }
    uint32_t lanes[4];
    _mm_storeu_si128((__m128i *)lanes, x);
    for (int i = 0; i < 4; i++) sum = sum * 31 + lanes[i];
    printf("%lu\n", (unsigned long)sum);
}
