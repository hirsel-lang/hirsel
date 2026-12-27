#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static uint64_t run(const float *a, uint64_t n) {
    __m256 depth = _mm256_set1_ps(0.5f);
    uint64_t hidden = 0;
    for (uint64_t i = 0; i < n; i++) {
        __m256 v = _mm256_loadu_ps(a + (i & 31) * 8);
        hidden = hidden * 3 + (uint32_t)_mm256_movemask_ps(_mm256_cmp_ps(v, depth, _CMP_GT_OQ));
    }
    return hidden;
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    static float a[256];
    for (int i = 0; i < 256; i++) a[i] = (float)(i * 29 % 101) * 0.01f;
    printf("%lu\n", (unsigned long)run(a, strtoull(argv[1], 0, 10)));
}
