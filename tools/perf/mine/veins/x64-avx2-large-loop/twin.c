#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint8_t text[2056], marks[2048];

__attribute__((target("avx2"))) static void pass(uint8_t turn) {
    __m256i step = _mm256_set1_epi8((char)turn);
    for (int at = 0; at < 2048; at += 32) {
        __m256i mix = _mm256_loadu_si256((__m256i *)(marks + at));
        for (int k = 0; k < 6; k++) {
            __m256i seen = _mm256_loadu_si256((__m256i *)(text + at + k));
            mix = _mm256_add_epi8(_mm256_xor_si256(mix, seen), step);
        }
        _mm256_storeu_si256((__m256i *)(marks + at), mix);
    }
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    for (unsigned i = 0; i < 2056; i++) text[i] = i * 167 + i / 9;
    for (uint64_t turn = 0; turn < n; turn++) pass(turn);
    for (int i = 0; i < 2048; i++) sum = sum * 31 + marks[i];
    printf("%lu\n", (unsigned long)sum);
}
