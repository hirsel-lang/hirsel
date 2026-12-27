#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    const __m128 step = _mm_setr_ps(0.25f, 0.5f, 0.75f, 1);
    static union { __m128 m[4]; uint32_t u[16]; } rows[8];
    for (int i = 0; i < 32; i++) rows[i / 4].m[i % 4] = step;
    for (uint64_t i = 0; i < n; i++) {
        const __m128 *r = rows[i % 8].m;
        __m128 *to = rows[(i + 1) % 8].m;
        __m128 x = _mm_add_ps(r[0], step), y = _mm_add_ps(r[1], step);
        __m128 z = _mm_add_ps(r[2], step), w = _mm_add_ps(r[3], step);
        _MM_TRANSPOSE4_PS(x, y, z, w);
        to[0] = x;
        to[1] = y;
        to[2] = z;
        to[3] = w;
        __asm__ volatile("" ::: "memory");
    }
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++) sum = sum * 31 + rows[n % 8].u[i];
    printf("%u\n", sum);
}
