#include <immintrin.h>
#include <stdio.h>
#include <stdlib.h>
#define LOAD(at) _mm_loadu_si128((const __m128i *)(p + (at)))
#define SHIFT(crc, by) _mm_clmulepi64_si128(_mm_cvtsi32_si128(crc), _mm_cvtsi32_si128(by), 0)
#define WORD(at) (*(const unsigned long long *)(p + (at)))
#pragma GCC target("sse4.2,pclmul")
static unsigned block(unsigned crc, const char *p) {
    __m128i by = _mm_set_epi64x(0x9e4addf8, 0x740eef02), a[4] = {LOAD(0), LOAD(16), LOAD(32), LOAD(48)};
    unsigned long long s[3] = {0}, rest = 0; // p[..1920] is folded beside three runs of 696 bytes
    a[0] = _mm_xor_si128(a[0], _mm_cvtsi32_si128(crc));
    for (long i = 0; i < 29; i++) {
        for (int k = 0; k < 2; k++) _mm_prefetch(p + 8192 + 138 * i + 69 * k, _MM_HINT_T0);
        for (int k = 0; k < 4; k++) a[k] = _mm_xor_si128(LOAD(64 * i + 64 + 16 * k), _mm_xor_si128(
            _mm_clmulepi64_si128(a[k], by, 0x00), _mm_clmulepi64_si128(a[k], by, 0x11)));
        for (int k = 0; k < 9; k++) s[k % 3] = _mm_crc32_u64(s[k % 3], WORD(1920 + 24 * i + 696 * (k % 3) + k / 3 * 8));
    }
    for (int k = 0; k < 8; k++) rest = _mm_crc32_u64(rest, ((unsigned long long *)a)[k]);
    __m128i sum = _mm_xor_si128(_mm_xor_si128(SHIFT(rest, 0xd7e661ae), SHIFT(s[0], 0x62ec6c6d)), SHIFT(s[1], 0x4b9e0f71));
    return _mm_crc32_u64(0, _mm_cvtsi128_si64(sum)) ^ s[2];
}
int main(int argc, char **argv) {
    unsigned long long n = atoll(argv[1]), x = 1; unsigned crc = -1, z = 1 << 25; char *p = malloc(z);
    for (unsigned i = 0; i < z; i++) p[i] = (x = x * 6364136223846793005u + 1) >> 56;
    for (; n--; crc = n ? crc : ~crc) for (unsigned at = 0; at < z;)
        if (z - at >= 4008) crc = block(crc, p + at), at += 4008; else crc = _mm_crc32_u64(crc, WORD(at)), at += 8;
    printf("%u\n", crc);
}
