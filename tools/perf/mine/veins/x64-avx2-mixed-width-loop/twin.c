#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static void pass(uint32_t *restrict rows, uint32_t *restrict starts) {
    __m128i offsets = _mm_setr_epi32(0, 0x10001, 0x20002, 0x30003);
    for (int i = 0; i < 128; i++) {
        __m256i v = _mm256_loadu_si256((const __m256i *)(rows + 8*i));
        __m128i first = _mm_set1_epi32((int)(starts[4*i] + 0x10001u));
        __m256i mixed = _mm256_xor_si256(v, _mm256_srli_epi32(v, 7));
        _mm256_storeu_si256((__m256i *)(rows + 8*i), _mm256_add_epi32(mixed, _mm256_slli_epi32(v, 3)));
        _mm_storeu_si128((__m128i *)(starts + 4*i), _mm_add_epi32(offsets, first));
    }
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    static uint32_t rows[1024], starts[512];
    uint64_t sum = 0;
    for (int i = 0; i < 1024; i++) rows[i] = (i + 1) * 2654435761u;
    for (uint64_t n = strtoull(argv[1], 0, 10); n; n--) pass(rows, starts);
    for (int i = 0; i < 1024; i++) sum = sum * 31 + rows[i];
    for (int i = 0; i < 512; i++) sum = sum * 31 + starts[i];
    printf("%lu\n", (unsigned long)sum);
}
