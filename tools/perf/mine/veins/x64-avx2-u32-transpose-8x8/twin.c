#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10);
    uint32_t b[2048], h = 0;
    for (unsigned i = 0; i < 2048; i++) b[i] = (i + 1) * 2654435761u;
    for (uint64_t k = 0; k < n; k++) {
        b[k & 7]++;
        __m256i a[8], c[8];
        for (unsigned i = 0; i < 4; i++) {
            __m256i x = _mm256_loadu_si256((const __m256i *)(b + i * 512));
            __m256i y = _mm256_loadu_si256((const __m256i *)(b + i * 512 + 256));
            a[2*i] = _mm256_unpacklo_epi32(x, y);
            a[2*i+1] = _mm256_unpackhi_epi32(x, y);
        }
        for (unsigned i = 0; i < 4; i++) {
            unsigned j = (unsigned[]){0, 1, 4, 5}[i];
            c[2*i] = _mm256_unpacklo_epi64(a[j], a[j+2]);
            c[2*i+1] = _mm256_unpackhi_epi64(a[j], a[j+2]);
        }
        for (unsigned i = 0; i < 4; i++) {
            _mm256_storeu_si256((__m256i *)(b + i*256), _mm256_permute2x128_si256(c[i], c[i+4], 0x20));
            _mm256_storeu_si256((__m256i *)(b + i*256 + 1024), _mm256_permute2x128_si256(c[i], c[i+4], 0x31));
        }
    }
    for (unsigned i = 0; i < sizeof b; i++) h = h * 31 + ((const uint8_t *)b)[i];
    printf("%u\n", h);
}
