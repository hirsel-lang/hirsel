#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

__attribute__((target("avx2"), noinline)) static uint64_t find(const uint8_t *text, uint64_t n, uint64_t at, uint8_t byte, uint8_t after) {
    __m256i wanted = _mm256_set1_epi8((char)byte);
    for (; at + 33 <= n; at += 32) {
        __m256i x = _mm256_loadu_si256((const __m256i *)(text + at));
        uint32_t mask = (uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(x, wanted));
        for (; mask; mask &= mask - 1) {
            uint64_t place = at + (uint64_t)__builtin_ctz(mask);
            if (text[place + 1] == after) return place;
        }
    }
    return at;
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    static uint8_t text[4096];
    text[4000] = 1, text[4001] = 1;
    uint64_t sum = 0, n = strtoull(argv[1], 0, 10);
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + find(text, 4096, i & 63, 1, 0);
    printf("%lu\n", (unsigned long)sum);
}
