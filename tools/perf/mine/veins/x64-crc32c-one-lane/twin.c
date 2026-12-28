#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint8_t data[4096];
__attribute__((noinline, target("sse4.2,pclmul"))) static uint32_t update(uint32_t crc, const uint8_t *p, size_t len) {
    __m128i by = _mm_set_epi64x(0x9e4addf8, 0x740eef02), a[4];
    for (int k = 0; k < 4; k++) a[k] = _mm_loadu_si128((const __m128i *)p + k);
    a[0] = _mm_xor_si128(a[0], _mm_cvtsi32_si128(~crc));
    for (size_t at = 64; at < len; at += 64)
        for (int k = 0; k < 4; k++) {
            __m128i low = _mm_clmulepi64_si128(a[k], by, 0x00), high = _mm_clmulepi64_si128(a[k], by, 0x11);
            a[k] = _mm_xor_si128(_mm_xor_si128(low, high), _mm_loadu_si128((const __m128i *)(p + at) + k));
        }
    uint64_t rest = 0, last[8];
    memcpy(last, a, sizeof last);
    for (int k = 0; k < 8; k++) rest = _mm_crc32_u64(rest, last[k]);
    return ~(uint32_t)rest;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), x = 1;
    uint32_t crc = 0;
    for (int i = 0; i < 4096; i++) data[i] = (x = x * 6364136223846793005u + 1) >> 56;
    for (uint64_t i = 0; i < n; i++) crc = update(crc, data, sizeof data);
    printf("%u\n", crc);
}
