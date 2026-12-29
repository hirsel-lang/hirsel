#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static inline __m256i sh(__m256i c, __m256i p, int k) { __m256i x = _mm256_permute2x128_si256(p, c, 0x21); return k == 1 ? _mm256_alignr_epi8(c, x, 15) : k == 2 ? _mm256_alignr_epi8(c, x, 14) : _mm256_alignr_epi8(c, x, 13); }
static uint64_t valid_utf8(const uint8_t *p, uint64_t n) {
    const __m256i b1h = _mm256_setr_epi8(2,2,2,2,2,2,2,2,-128,-128,-128,-128,17,1,13,97, 2,2,2,2,2,2,2,2,-128,-128,-128,-128,17,1,13,97);
    const __m256i b1l = _mm256_setr_epi8(-73,-109,-125,-125,-61,-29,-29,-29,-29,-29,-29,-29,-29,-21,-29,-29, -73,-109,-125,-125,-61,-29,-29,-29,-29,-29,-29,-29,-29,-21,-29,-29);
    const __m256i b2h = _mm256_setr_epi8(1,1,1,1,1,1,1,1,-74,-42,-38,-38,1,1,1,1, 1,1,1,1,1,1,1,1,-74,-42,-38,-38,1,1,1,1);
    const __m256i m = _mm256_set1_epi8(15), e0 = _mm256_set1_epi8(-33), f0 = _mm256_set1_epi8(-17), hi = _mm256_set1_epi8(-128);
    const __m256i inc = _mm256_setr_epi8(-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-17,-33,-65);
    __m256i prev = _mm256_setzero_si256(), z = prev, err = prev;
    for (uint64_t i = 0; i < n; i += 32) {
        __m256i c = _mm256_loadu_si256((const __m256i *)(p + i)), p1 = sh(c, prev, 1), p2 = sh(c, prev, 2), p3 = sh(c, prev, 3);
        __m256i sc = _mm256_and_si256(_mm256_and_si256(_mm256_shuffle_epi8(b1l, _mm256_and_si256(p1, m)), _mm256_shuffle_epi8(b1h, _mm256_and_si256(_mm256_srli_epi16(p1, 4), m))), _mm256_shuffle_epi8(b2h, _mm256_and_si256(_mm256_srli_epi16(c, 4), m)));
        err = _mm256_or_si256(err, _mm256_xor_si256(sc, _mm256_and_si256(_mm256_cmpgt_epi8(_mm256_or_si256(_mm256_subs_epu8(p2, e0), _mm256_subs_epu8(p3, f0)), z), hi)));
        prev = c;
    }
    __m256i all = _mm256_or_si256(err, _mm256_subs_epu8(prev, inc));
    return _mm256_testz_si256(all, all) ? n : 0;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0, len = 0; uint8_t buf[4096];
    const char *c[9] = {"alpha ", "\xc3\xa9", " beta ", "\xce\xbb", " gamma ", "\xe4\xb8\xad", " delta ", "\xf0\x9f\x98\x80", "\n"};
    for (uint64_t i = 0; i < 512; i++) { const char *s = c[(i * 7 + (i >> 3)) % 9]; size_t m = strlen(s); memcpy(buf + len, s, m); len += m; }
    while (len & 31) buf[len++] = ' ';
    for (uint64_t i = 0; i < n; i++) { buf[0] = (uint8_t)(97 + (i & 15)); sum = sum * 31 + valid_utf8(buf, len); }
    return printf("%llu\n", (unsigned long long)sum), 0;
}
