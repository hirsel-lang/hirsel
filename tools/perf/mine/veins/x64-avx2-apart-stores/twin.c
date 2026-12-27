#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((target("avx2"), noinline)) static void run(float *xs, uint64_t n) {
    __m256 x = _mm256_loadu_ps(xs), y = _mm256_loadu_ps(xs + 8), flip = _mm256_set1_ps(xs[128]);
    for (uint64_t i = 0; i < n; i++) {
        float *p = xs + (i & 3) * 8;
        __m256 r = _mm256_loadu_ps(p);
        x = _mm256_add_ps(_mm256_mul_ps(x, flip), r);
        y = _mm256_sub_ps(_mm256_mul_ps(y, flip), r);
        _mm256_storeu_ps(p + 32, _mm256_permute2f128_ps(x, y, 0x20));
        _mm256_storeu_ps(p + 64, _mm256_permute2f128_ps(x, y, 0x31));
    }
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    static float xs[136];
    uint32_t bits[136];
    uint64_t sum = 0;
    for (int i = 0; i < 136; i++) xs[i] = i < 128 ? i * 29 % 101 : -1;
    run(xs, strtoull(argv[1], 0, 10));
    memcpy(bits, xs, sizeof bits);
    for (int i = 0; i < 136; i++) sum = sum * 31 + bits[i];
    printf("%lu\n", (unsigned long)sum);
}
