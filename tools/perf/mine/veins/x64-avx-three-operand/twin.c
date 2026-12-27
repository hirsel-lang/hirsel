#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((target("avx"), noinline)) static void run(__m128 *m, uint64_t n) {
    __m128 x = m[0], y = m[1], z = m[2];
    const __m128 a = _mm_set1_ps(0.0005f), b = _mm_set1_ps(0.0003f), c = _mm_set1_ps(0.0007f);
    const uint64_t rounds = 3 + (n >> 40);
    for (uint64_t i = 0; i < n; i++) {
        for (uint64_t j = 0; j < rounds; j++) {
            __m128 dx = _mm_sub_ps(_mm_mul_ps(y, c), _mm_mul_ps(z, b));
            __m128 dy = _mm_sub_ps(_mm_mul_ps(z, a), _mm_mul_ps(x, c));
            z = _mm_add_ps(z, _mm_sub_ps(_mm_mul_ps(x, b), _mm_mul_ps(y, a)));
            x = _mm_add_ps(x, dx);
            y = _mm_add_ps(y, dy);
        }
    }
    m[0] = x; m[1] = y; m[2] = z;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    union { float f[12]; uint32_t u[12]; __m128 m[3]; } v;
    uint32_t sum = 0;
    for (int i = 0; i < 12; i++) v.f[i] = i + 1;
    run(v.m, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 12; i++) sum = sum * 31 + v.u[i];
    printf("%u\n", sum);
}
