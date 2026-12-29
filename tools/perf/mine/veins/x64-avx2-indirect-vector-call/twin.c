#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static __attribute__((noinline)) __m256i predict(__m256i x, __m256i y, __m256i d) {
    __m256i a = _mm256_subs_epu8(y, d), b = _mm256_subs_epu8(d, x);
    __m256i c = _mm256_subs_epu8(x, d), e = _mm256_subs_epu8(d, y);
    __m256i near = _mm256_subs_epu8(a | e, c | b);
    __m256i ab = _mm256_subs_epu8(a, b) | _mm256_subs_epu8(b, a);
    __m256i far = ab | _mm256_subs_epu8(c, e) | _mm256_subs_epu8(e, c);
    __m256i m = _mm256_cmpeq_epi8(near | _mm256_subs_epu8(a | e, far), _mm256_setzero_si256());
    __m256i k = _mm256_cmpeq_epi8(_mm256_subs_epu8(c | b, far), _mm256_setzero_si256());
    return (x & m) | (((y & k) | (d & ~k)) & ~m);
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint8_t bytes[32] = "0123456789ABCDEFabcdefghijklmnop";
    __m256i left = _mm256_loadu_si256((void *)bytes);
    __m256i up = _mm256_xor_si256(left, _mm256_set1_epi8(91));
    for (uint64_t i = 0; i < n; i++) {
        left = predict(left, up, _mm256_xor_si256(left, up));
        up = _mm256_add_epi8(up ^ left, _mm256_set1_epi8(37));
    }
    _mm256_storeu_si256((void *)bytes, _mm256_xor_si256(left, up));
    for (int i = 0; i < 32; i++) printf("%02x", bytes[i]);
    putchar('\n');
}
