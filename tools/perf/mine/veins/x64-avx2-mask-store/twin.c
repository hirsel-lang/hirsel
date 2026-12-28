#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static uint64_t scan(const uint8_t *a, uint64_t start) {
    __m256i zero = _mm256_setzero_si256(), keep = _mm256_set1_epi8(97);
    uint64_t masks[4];
    for (unsigned at = 0; at < 128; at += 32) {
        __m256i v = _mm256_loadu_si256((const __m256i *)(a + start + at));
        masks[at >> 5] = (uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(_mm256_and_si256(v, keep), zero));
    }
    uint64_t h = 0;
    for (int i = 0; i < 4; ++i)
        for (int j = 0; j < 4; ++j) h = h * 31 + ((masks[i] >> (8 * j)) & 255);
    return h;
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), h = 0;
    uint8_t a[256];
    for (unsigned i = 0; i < 256; ++i) a[i] = (uint8_t)(i * 19);
    for (uint64_t i = 0; i < n; ++i) h = h * 31 + scan(a, i & 127);
    printf("%lu\n", (unsigned long)h);
}
