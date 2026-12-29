#include <immintrin.h>
#include <stdio.h>
#include <stdlib.h>
static const unsigned k[64] = {
    0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
    0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
    0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
    0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
};
__attribute__((target("sha"), noipa)) static void block(unsigned h[8], const __m128i *input) {
    const __m128i rev = _mm_setr_epi8(3,2,1,0,7,6,5,4,11,10,9,8,15,14,13,12); __m128i x = _mm_shuffle_epi32(_mm_loadu_si128((__m128i *)h), 0xb1), y = _mm_shuffle_epi32(_mm_loadu_si128((__m128i *)(h + 4)), 0x1b);
    const __m128i a0 = _mm_alignr_epi8(x, y, 8), b0 = _mm_blend_epi16(y, x, 0xf0);
    __m128i a = a0, b = b0, w[16];
    #pragma GCC unroll 16
    for (int i = 0; i < 16; ++i) {
        if (i < 4) w[i] = _mm_shuffle_epi8(input[i], rev);
        else w[i] = _mm_sha256msg2_epu32(_mm_add_epi32(_mm_sha256msg1_epu32(w[i-4], w[i-3]), _mm_alignr_epi8(w[i-1], w[i-2], 4)), w[i-1]);
        x = _mm_add_epi32(w[i], _mm_loadu_si128((const __m128i *)(k + i*4)));
        b = _mm_sha256rnds2_epu32(b, a, x), a = _mm_sha256rnds2_epu32(a, b, _mm_shuffle_epi32(x, 14));
    }
    x = _mm_shuffle_epi32(_mm_add_epi32(a, a0), 0x1b), y = _mm_shuffle_epi32(_mm_add_epi32(b, b0), 0xb1);
    _mm_storeu_si128((__m128i *)h, _mm_blend_epi16(x, y, 0xf0)), _mm_storeu_si128((__m128i *)(h + 4), _mm_alignr_epi8(y, x, 8));
}
int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("sha")) return 2;
    unsigned h[8] = {0};
    __m128i input[4] = {0};
    for (unsigned long i = 0, n = strtoul(argv[1], 0, 10); i < n; ++i) { input[0] = _mm_cvtsi64_si128(i); block(h, input); }
    printf("%u %u %u %u %u %u %u %u\n", h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
}
