#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define LOAD(at) _mm_loadu_si128((const __m128i *)(p + (at)))
#define SHIFT(crc, by) _mm_clmulepi64_si128(_mm_cvtsi32_si128(crc), _mm_cvtsi32_si128(by), 0)
static uint8_t data[4096];
static uint64_t word(const void *p) { uint64_t w; memcpy(&w, p, 8); return w; }
__attribute__((noinline, target("sse4.2,pclmul"))) static uint32_t update(uint32_t crc, const uint8_t *p) {
    __m128i by = _mm_set_epi64x(0x9e4addf8, 0x740eef02), a[4] = {LOAD(0), LOAD(16), LOAD(32), LOAD(48)};
    uint64_t s[3] = {0}, rest = 0; // p[..1920] is folded, then come three runs of 696 bytes and 88 more
    a[0] = _mm_xor_si128(a[0], _mm_cvtsi32_si128(~crc));
    for (size_t i = 0; i < 29; i++) {
        for (int k = 0; k < 4; k++) a[k] = _mm_xor_si128(LOAD(64 * i + 64 + 16 * k), _mm_xor_si128(
            _mm_clmulepi64_si128(a[k], by, 0x00), _mm_clmulepi64_si128(a[k], by, 0x11)));
        for (int k = 0; k < 9; k++) s[k % 3] = _mm_crc32_u64(s[k % 3], word(p + 1920 + 24 * i + 696 * (k % 3) + k / 3 * 8));
    }
    for (int k = 0; k < 8; k++) rest = _mm_crc32_u64(rest, word((char *)a + 8 * k));
    __m128i sum = _mm_xor_si128(_mm_xor_si128(SHIFT(rest, 0xd7e661ae), SHIFT(s[0], 0x62ec6c6d)), SHIFT(s[1], 0x4b9e0f71));
    rest = _mm_crc32_u64(0, _mm_cvtsi128_si64(sum)) ^ s[2];
    for (size_t at = 4008; at < 4096; at += 8) rest = _mm_crc32_u64(rest, word(p + at));
    return ~(uint32_t)rest;
}
int main(int argc, char **argv) {
    uint64_t n = argc == 2 ? strtoull(argv[1], 0, 10) : 0, x = 1, crc = 0;
    for (int i = 0; i < 4096; i++) data[i] = (x = x * 6364136223846793005u + 1) >> 56;
    for (uint64_t i = 0; i < n; i++) crc = update(crc, data);
    printf("%u\n", (uint32_t)crc);
}
