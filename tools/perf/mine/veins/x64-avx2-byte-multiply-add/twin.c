#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint32_t xs[512], ys[512];
__attribute__((noinline, target("avx2"))) static void pass(void) {
    for (int i = 0; i < 64; i++) {
        __m256i y = _mm256_loadu_si256((__m256i *)(ys + i * 8));
        __m256i a = _mm256_maddubs_epi16(_mm256_loadu_si256((__m256i *)(xs + i * 8)), y);
        y = _mm256_add_epi32(_mm256_xor_si256(y, _mm256_slli_epi32(y, 5)), a);
        _mm256_storeu_si256((__m256i *)(ys + i * 8), y);
    }
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    ys[0] = 1;
    for (int i = 1; i < 512; i++) ys[i] = ys[i - 1] * 2654435761u;
    memcpy(xs, ys, sizeof xs);
    for (uint64_t k = 0; k < n; k++) pass();
    for (int i = 0; i < 2048; i++) sum = sum * 31 + (ys[i / 4] >> (i % 4 * 8) & 255);
    printf("%lu\n", (unsigned long)sum);
}
