#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
__attribute__((noinline)) static uint64_t find(const uint8_t *h, uint64_t len, uint64_t oa, uint64_t ob) {
    __m256i a0 = _mm256_set1_epi8(65), a1 = _mm256_set1_epi8(97), a2 = _mm256_set1_epi8(66), a3 = _mm256_set1_epi8(98);
    __m256i b0 = _mm256_set1_epi8(88), b1 = _mm256_set1_epi8(120), b2 = _mm256_set1_epi8(89), b3 = _mm256_set1_epi8(121);
    for (uint64_t i = 0; i + ob + 32 <= len; i += 32) {
        __m256i xa = _mm256_loadu_si256((const __m256i *)(h + i + oa)), xb = _mm256_loadu_si256((const __m256i *)(h + i + ob));
        __m256i ma = _mm256_or_si256(_mm256_or_si256(_mm256_cmpeq_epi8(xa, a0), _mm256_cmpeq_epi8(xa, a1)),
                                     _mm256_or_si256(_mm256_cmpeq_epi8(xa, a2), _mm256_cmpeq_epi8(xa, a3)));
        __m256i mb = _mm256_or_si256(_mm256_or_si256(_mm256_cmpeq_epi8(xb, b0), _mm256_cmpeq_epi8(xb, b1)),
                                     _mm256_or_si256(_mm256_cmpeq_epi8(xb, b2), _mm256_cmpeq_epi8(xb, b3)));
        uint32_t m = (uint32_t)_mm256_movemask_epi8(_mm256_and_si256(ma, mb));
        if (m) return i + (uint64_t)__builtin_ctz(m);
    }
    return len - ob;
}
int main(int argc, char **argv) {
    uint8_t h[4096]; memset(h, 46, sizeof h);
    uint64_t n = argc == 2 ? strtoull(argv[1], 0, 10) : 0, sum = 0;
    for (uint64_t k = 0; k < n; k++) {
        uint64_t at = (k & 15) * 64 + 2900;
        h[at] = (uint8_t)(65 + (k & 1) + ((k >> 1) & 1) * 32);
        h[at + 5] = (uint8_t)(88 + ((k >> 2) & 1) + ((k >> 3) & 1) * 32);
        sum = sum * 31 + find(h, 4096, 0, 5); h[at] = 46;
    }
    printf("%lu\n", (unsigned long)sum);
}
