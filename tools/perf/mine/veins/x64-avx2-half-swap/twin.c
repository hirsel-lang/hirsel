#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static void run(uint32_t *c, uint64_t n) {
    for (uint64_t i = 0; i < n; i++) {
        __m256i *at = (__m256i *)(c + (i & 31) * 8), x = _mm256_loadu_si256(at);
        __m256i y = _mm256_loadu_si256((__m256i *)(c + 256 + (i * 5 & 31) * 8));
        __m256i a = _mm256_xor_si256(_mm256_add_epi16(x, y), _mm256_srli_epi16(y, 3));
        a = _mm256_subs_epu16(a, _mm256_mullo_epi16(x, y));
        __m256i b = _mm256_and_si256(_mm256_sub_epi16(a, x), y);
        b = _mm256_adds_epu16(b, _mm256_srli_epi16(a, 5));
        __m256i turned = _mm256_permute2x128_si256(b, b, 1);
        __m256i least = _mm256_sub_epi16(b, _mm256_subs_epu16(b, turned));
        _mm256_storeu_si256(at, _mm256_xor_si256(least, x));
    }
}

int main(int argc, char **argv) {
    static uint32_t c[512];
    uint64_t sum = 0;
    for (uint64_t i = 0; i < 512; i++) c[i] = (uint32_t)(i * 2654435761);
    run(c, strtoull(argv[1], 0, 10));
    for (int i = 0; i < 512; i++) sum = sum * 31 + c[i];
    printf("%lu\n", (unsigned long)sum);
}
