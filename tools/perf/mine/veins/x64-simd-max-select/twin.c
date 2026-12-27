#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    static float d[256];
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (int i = 0; i < 256; i++) d[i] = (i * 37) & 255;
    const __m128i step = _mm_setr_epi32(2654435761u, 2246822519u, 3266489917u, 668265263u);
    __m128i x = step;
    for (uint64_t i = 0; i < n; i++) {
        const float *a = d + (i & 31) * 4, *b = a + 128;
        __m128 m = _mm_max_ps(_mm_loadu_ps(a), _mm_loadu_ps(b));
        x = _mm_xor_si128(_mm_add_epi32(x, _mm_castps_si128(m)), step);
    }
    uint32_t lanes[4];
    _mm_storeu_si128((__m128i *)lanes, x);
    for (int k = 0; k < 4; k++) sum = sum * 31 + lanes[k];
    printf("%lu\n", (unsigned long)sum);
}
