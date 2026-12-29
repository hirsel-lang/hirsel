#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((noinline)) static uint64_t run(const uint64_t *stamps, uint64_t n) {
    const __m256i sign = _mm256_set1_epi64x(INT64_MIN);
    const __m256i edge = _mm256_xor_si256(_mm256_set1_epi64x((int64_t)0x9e3779b97f4a7c15u), sign);
    uint64_t seen = 0;
    for (uint64_t i = 0; i < n; i++) {
        __m256i v = _mm256_loadu_si256((const __m256i *)(stamps + (i & 63) * 4));
        __m256i below = _mm256_cmpgt_epi64(edge, _mm256_xor_si256(v, sign));
        seen += (uint64_t)_mm_popcnt_u32((uint32_t)_mm256_movemask_pd(_mm256_castsi256_pd(below)));
    }
    return seen;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    static uint64_t stamps[256];
    for (uint64_t i = 0; i < 256; i++) stamps[i] = (i + 1) * 0xd1342543de82ef95u;
    printf("%lu\n", (unsigned long)run(stamps, strtoull(argv[1], 0, 10)));
}
