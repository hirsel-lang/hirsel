#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2")))
static void run(uint8_t *d, uint64_t n) {
    const __m256i low = _mm256_set1_epi8(15);
    const __m256i table = _mm256_broadcastsi128_si256(
        _mm_setr_epi8(7, 1, 9, 3, 11, 5, 13, 0, 8, 2, 10, 4, 12, 6, 14, 15));
    for (uint64_t i = 0; i < n; i++) {
        __m256i *p = (__m256i *)(d + (i & 31) * 32), v = _mm256_loadu_si256(p);
        v = _mm256_add_epi8(_mm256_shuffle_epi8(table, _mm256_and_si256(v, low)), v);
        v = _mm256_add_epi8(_mm256_shuffle_epi8(table, _mm256_and_si256(v, low)), v);
        _mm256_storeu_si256(p, v);
    }
}

int main(int argc, char **argv) {
    static uint8_t d[1024];
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    for (int i = 0; i < 1024; i++) d[i] = i * 7;
    run(d, strtoull(argv[1], 0, 10));
    uint64_t sum = 0;
    for (int i = 0; i < 1024; i++) sum = sum * 31 + d[i];
    printf("%lu\n", (unsigned long)sum);
}
