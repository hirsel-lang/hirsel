#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noipa)) static uint64_t scan_pair(const uint8_t *xs, uint8_t a, uint8_t b, size_t end) {
    __m256i va = _mm256_set1_epi8((char)a), vb = _mm256_set1_epi8((char)b);
    for (size_t at = 0; at <= end; at += 64) {
        __m256i x0 = _mm256_and_si256(_mm256_cmpeq_epi8(_mm256_loadu_si256((const __m256i *)(xs + at)), va),
                                      _mm256_cmpeq_epi8(_mm256_loadu_si256((const __m256i *)(xs + at + 1)), vb));
        __m256i x1 = _mm256_and_si256(_mm256_cmpeq_epi8(_mm256_loadu_si256((const __m256i *)(xs + at + 32)), va),
                                      _mm256_cmpeq_epi8(_mm256_loadu_si256((const __m256i *)(xs + at + 33)), vb));
        if (_mm256_movemask_epi8(_mm256_or_si256(x0, x1))) {
            uint64_t m = (uint32_t)_mm256_movemask_epi8(x0) | ((uint64_t)(uint32_t)_mm256_movemask_epi8(x1) << 32);
            return at + (uint64_t)__builtin_ctzll(m) + 1;
        }
    }
    return 0;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), acc = 0;
    uint8_t buf[128];
    memset(buf, 97, sizeof buf);
    buf[50] = 120; buf[51] = 121;
    for (uint64_t i = 0; i < n; i++) {
        acc = acc * 31 + scan_pair(buf, (uint8_t)(120 + (i & 1)), (uint8_t)(121 + ((i >> 1) & 1)), 16 + (size_t)(i & 31));
    }
    printf("%lu\n", (unsigned long)acc);
}
