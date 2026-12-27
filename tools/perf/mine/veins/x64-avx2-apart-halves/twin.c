#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static void step(uint32_t *d, uint64_t i) {
    __m256i *p = (__m256i *)(d + i % 3 * 8), *q = (__m256i *)(d + 32 + i % 3 * 8);
    __m256i a = _mm256_loadu_si256(p), b = _mm256_loadu_si256(q);
    __m256i low = _mm256_permute2x128_si256(a, b, 0x20), high = _mm256_permute2x128_si256(a, b, 0x31);
    __m256i x = _mm256_add_epi32(_mm256_slli_epi32(low, 3),
                                 _mm256_xor_si256(high, _mm256_srli_epi32(low, 5)));
    __m256i y = _mm256_add_epi32(_mm256_slli_epi32(x, 7),
                                 _mm256_xor_si256(low, _mm256_srli_epi32(x, 9)));
    _mm256_storeu_si256(p, _mm256_add_epi32(x, _mm256_slli_epi32(y, 1)));
    _mm256_storeu_si256(q, _mm256_add_epi32(y, _mm256_xor_si256(high, _mm256_srli_epi32(x, 3))));
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    uint32_t *d = aligned_alloc(64, 256);
    if (!d) return 1;
    for (uint32_t i = 0; i < 64; i++) d[i] = (i + 1) * 2654435761u;
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) step(d, i);
    uint64_t sum = 0;
    for (int i = 0; i < 64; i++) sum = sum * 31 + d[i];
    printf("%lu\n", (unsigned long)sum);
}
