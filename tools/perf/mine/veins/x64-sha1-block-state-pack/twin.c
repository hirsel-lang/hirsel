#include <immintrin.h>
#include <stdio.h>
#include <stdlib.h>
#define R4(k, a, b, c, d, f) do { __m128i t = abcd; abcd = _mm_sha1rnds4_epu32(abcd, e0, k); e0 = _mm_sha1nexte_epu32(t, d); if (f) a = _mm_sha1msg2_epu32(_mm_xor_si128(_mm_sha1msg1_epu32(a, b), c), d); } while (0)
__attribute__((target("sha"), noipa)) static void block(unsigned h[5], const __m128i in[4]) {
    const __m128i rev = _mm_setr_epi8(15,14,13,12,11,10,9,8,7,6,5,4,3,2,1,0);
    __m128i abcd = _mm_shuffle_epi32(_mm_loadu_si128((const __m128i *)h), 0x1b), e0 = _mm_shuffle_epi32(_mm_cvtsi32_si128((int)h[4]), 0x1b);
    __m128i abcd_save = abcd, e0_save = e0;
    __m128i m0 = _mm_shuffle_epi8(in[0], rev), m1 = _mm_shuffle_epi8(in[1], rev), m2 = _mm_shuffle_epi8(in[2], rev), m3 = _mm_shuffle_epi8(in[3], rev);
    e0 = _mm_add_epi32(e0, m0);
    R4(0, m0, m1, m2, m1, 0); R4(0, m0, m1, m2, m2, 0); R4(0, m0, m1, m2, m3, 1); R4(0, m1, m2, m3, m0, 1); R4(0, m2, m3, m0, m1, 1);
    R4(1, m3, m0, m1, m2, 1); R4(1, m0, m1, m2, m3, 1); R4(1, m1, m2, m3, m0, 1); R4(1, m2, m3, m0, m1, 1); R4(1, m3, m0, m1, m2, 1);
    R4(2, m0, m1, m2, m3, 1); R4(2, m1, m2, m3, m0, 1); R4(2, m2, m3, m0, m1, 1); R4(2, m3, m0, m1, m2, 1); R4(2, m0, m1, m2, m3, 1);
    R4(3, m1, m2, m3, m0, 1); R4(3, m2, m3, m0, m1, 1); R4(3, m3, m0, m1, m2, 1); R4(3, m0, m1, m2, m3, 0);
    __m128i t = abcd; abcd = _mm_sha1rnds4_epu32(abcd, e0, 3);
    e0 = _mm_sha1nexte_epu32(t, e0_save); abcd = _mm_add_epi32(abcd, abcd_save);
    _mm_storeu_si128((__m128i *)h, _mm_shuffle_epi32(abcd, 0x1b));
    h[4] = (unsigned)_mm_extract_epi32(e0, 3);
}
int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("sha")) return 2;
    unsigned h[5] = {0x67452301u, 0xefcdab89u, 0x98badcfeu, 0x10325476u, 0xc3d2e1f0u};
    __m128i in[4] = {0};
    for (unsigned long i = 0, n = strtoul(argv[1], 0, 10); i < n; ++i) { in[0] = _mm_cvtsi64_si128(i); block(h, in); }
    printf("%u %u %u %u %u\n", h[0], h[1], h[2], h[3], h[4]);
}
