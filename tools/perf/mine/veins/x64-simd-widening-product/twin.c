#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    __m128i x = _mm_set_epi64x(0xc07fb6ef0d763b27ULL, 0x42db874d9ec82fc1ULL);
    __m128i bias = _mm_set_epi64x(0x6bb2cd090fab3541ULL, 0xa20178cb1ef3a937ULL);
    for (uint64_t i = 0; i < n; ++i) {
        __m128i product = _mm_mul_epu32(x, _mm_srli_epi64(x, 32));
        x = _mm_add_epi64(product, bias);
    }
    unsigned char bytes[16];
    _mm_storeu_si128((__m128i *)bytes, x);
    for (int i = 0; i < 16; ++i) sum = sum * 31 + bytes[i];
    printf("%llu\n", (unsigned long long)sum);
}
