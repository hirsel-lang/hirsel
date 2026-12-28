#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define AT(p) _mm256_loadu_si256((const __m256i *)(p))
__attribute__((target("avx2"), noinline)) static void pass(int32_t *out, const int32_t *xs) {
    for (int i = 0; i < 128; i++) {
        __m256i k = _mm256_set1_epi32(xs[i]), x = AT(xs + i * 8), y = AT(out + i * 8);
        __m256i a = _mm256_sub_epi32(_mm256_add_epi32(x, y), _mm256_cmpgt_epi32(x, k));
        __m256i b = _mm256_and_si256(_mm256_cmpgt_epi32(k, x), _mm256_xor_si256(y, a));
        _mm256_storeu_si256((__m256i *)(out + i * 8), _mm256_add_epi32(a, b));
    }
}

int main(int argc, char **argv) {
    static int32_t xs[1024], ys[1024];
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    uint64_t sum = 0;
    ys[0] = 1;
    for (int i = 1; i < 1024; i++) ys[i] = (int32_t)((uint32_t)ys[i - 1] * 1566083941u);
    memcpy(xs, ys, sizeof xs);
    for (uint64_t n = strtoull(argv[1], 0, 10); n > 0; n--) pass(ys, xs);
    for (int i = 0; i < 1024; i++) sum = sum * 31 + (uint32_t)ys[i];
    printf("%lu\n", (unsigned long)sum);
}
