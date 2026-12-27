#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
__attribute__((target("avx2,tune=haswell"), noinline)) static void turn(float *s) {
    __m256 c = _mm256_set1_ps(.8f), d = _mm256_set1_ps(.6f);
    __m256 p = _mm256_loadu_ps(s), q = _mm256_loadu_ps(s + 8);
    __m256 r = _mm256_loadu_ps(s + 16), t = _mm256_loadu_ps(s + 24);
    _mm256_storeu_ps(s, p * c + r * d);
    _mm256_storeu_ps(s + 8, q * c + t * d);
    _mm256_storeu_ps(s + 16, r * c - p * d);
    _mm256_storeu_ps(s + 24, t * c - q * d);
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    float s[32] = {1, 2, 4, 5};
    for (int i = 4; i < 32; i++) s[i] = 3;
    for (uint64_t i = strtoull(argv[1], 0, 10); i > 0; i--) turn(s), turn(s);
    uint32_t sum = 0;
    for (int i = 0; i < 32; i++) {
        uint32_t w;
        memcpy(&w, s + i, 4);
        sum = sum * 31 + w;
    }
    printf("%u\n", sum);
}
