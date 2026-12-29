#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

__attribute__((noinline)) static void pass(uint8_t *out, const uint8_t *src) {
    __m256i mask = _mm256_set1_epi8(15);
    for (size_t i = 0; i < 2048; i += 32) {
        __m256i v = _mm256_loadu_si256((const __m256i *)(src + i));
        __m256i hi = _mm256_and_si256(_mm256_srli_epi16(v, 4), mask);
        __m256i lo = _mm256_and_si256(v, mask);
        __m256i u0 = _mm256_unpacklo_epi8(hi, lo), u1 = _mm256_unpackhi_epi8(hi, lo);
        _mm256_storeu_si256((__m256i *)(out + i * 2), _mm256_permute2x128_si256(u0, u1, 0x20));
        _mm256_storeu_si256((__m256i *)(out + i * 2 + 32), _mm256_permute2x128_si256(u0, u1, 0x31));
    }
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t src[2048], buf[4096];
    memset(src, 37, sizeof(src));
    for (uint64_t r = 0; r < n; r++) {
        pass(buf, src);
        sum = sum * 31 + buf[(r * 131) & 4095];
        src[r & 2047] = (uint8_t)(sum & 255);
    }
    printf("%llu\n", (unsigned long long)sum);
    return 0;
}
