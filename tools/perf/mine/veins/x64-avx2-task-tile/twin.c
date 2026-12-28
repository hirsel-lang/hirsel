#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static void run(float *a, uint64_t n) {
    __m256 v[6];
    for (int j = 0; j < 6; j++) v[j] = _mm256_loadu_ps(a + j * 8);
    for (uint64_t i = 0; i < n; i++) {
        const float *p = a + (i & 7) * 16;
        __m256 x = _mm256_loadu_ps(p), y = _mm256_loadu_ps(p + 8);
#pragma GCC unroll 3
        for (int r = 0; r < 3; r++) {
            __m256 s = _mm256_broadcast_ss(p + 16 + r);
            v[r * 2] = _mm256_add_ps(v[r * 2], _mm256_mul_ps(s, x));
            v[r * 2 + 1] = _mm256_add_ps(v[r * 2 + 1], _mm256_mul_ps(s, y));
        }
    }
    for (int j = 0; j < 6; j++) _mm256_storeu_ps(a + j * 8, v[j]);
}

int main(int argc, char **argv) {
    union { float f[192]; uint32_t bits[192]; } a;
    uint64_t sum = 0;
    for (int i = 0; i < 192; i++) a.f[i] = (float)(i % 7) * 0.125f;
    run(a.f, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 48; i++) sum = sum * 31 + a.bits[i];
    printf("%lu\n", (unsigned long)sum);
}
