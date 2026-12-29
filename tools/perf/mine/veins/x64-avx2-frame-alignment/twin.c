#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    __m256i s[16];
    uint64_t sum = 0, row[4];
    for (uint64_t i = 0; i < 16; i++) s[i] = _mm256_add_epi64(_mm256_set1_epi64x(i * 0x9e3779b9), _mm256_setr_epi64x(1, 2, 3, 4));
    for (uint64_t i = 0, n = strtoull(argv[1], 0, 10); i < n; i++) {
        __m256i a = _mm256_add_epi64(s[i & 15], s[(i + 5) & 15]);
        __m256i b = _mm256_xor_si256(_mm256_add_epi64(s[(i + 9) & 15], a), s[(i + 12) & 15]);
        s[i & 15] = _mm256_add_epi64(a, _mm256_srli_epi64(b, 7));
    }
    for (int i = 0; i < 16; i++) {
        _mm256_storeu_si256((__m256i *)row, s[i]);
        for (int j = 0; j < 4; j++) sum = sum * 31 + row[j];
    }
    printf("%lu\n", (unsigned long)sum);
}
