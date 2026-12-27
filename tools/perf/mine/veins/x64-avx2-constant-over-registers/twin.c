#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static void run(uint32_t *c, uint64_t n) {
    __m256i k[13];
    for (int j = 0; j < 13; j++) k[j] = _mm256_loadu_si256((__m256i *)(c + j * 8));
    for (uint64_t i = 0; i < n; i++) {
        __m256i *at = (__m256i *)(c + 104 + (i & 31) * 8), v = _mm256_loadu_si256(at);
#pragma GCC unroll 13
        for (int j = 0; j < 13; j++)
            v = _mm256_xor_si256(_mm256_add_epi32(v, k[j]), _mm256_srli_epi32(v, 3));
        _mm256_storeu_si256(at, v);
    }
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    static uint32_t c[360];
    for (uint32_t i = 0; i < 360; i++) c[i] = i * 2654435761u;
    run(c, strtoull(argv[1], 0, 10));
    uint64_t sum = 0;
    for (int i = 0; i < 360; i++) sum = sum * 31 + c[i];
    printf("%lu\n", (unsigned long)sum);
}
