#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <immintrin.h>

__attribute__((noinline))
void mix(uint8_t *xs, uint64_t len, uint64_t end, uint64_t last, uint8_t by) {
    __m256i step = _mm256_set1_epi8((char)by);
    for (uint64_t at = 0; at <= last && at < end; at += 32) {
        if (at > len - 32) abort();
        __m256i lane = _mm256_loadu_si256((const __m256i *)(xs + at));
        __m256i a = _mm256_add_epi8(_mm256_max_epu8(lane, step), _mm256_xor_si256(lane, step));
        __m256i b = _mm256_sub_epi8(_mm256_min_epu8(a, lane), _mm256_and_si256(a, step));
        __m256i sum = _mm256_add_epi8(_mm256_max_epu8(a, b), _mm256_xor_si256(b, lane));
        _mm256_storeu_si256((__m256i *)(xs + at), sum);
    }
}

int main(int argc, char **argv) {
    uint64_t n = argc == 2 ? strtoull(argv[1], NULL, 10) : 0, h = 1;
    uint8_t *b = malloc(4096);
    if (!n || !b) return 2;
    for (int i = 0; i < 4096; i++) b[i] = 7;
    for (uint64_t i = 0; i < n; i++) {
        mix(b, 4096, 4096 - (i & 1) * 32, 4096 - 32, (uint8_t)h);
        h = h * 31 + b[h & 4095];
    }
    for (int i = 0; i < 4096; i++) h = h * 31 + b[i];
    printf("%llu\n", (unsigned long long)h);
    free(b);
    return 0;
}
