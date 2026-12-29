#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline))
static uint64_t nibbles(const uint8_t *d, size_t n, __m128i lo1, __m128i hi1, size_t from) {
    __m256i mask = _mm256_set1_epi8(15), zero = _mm256_setzero_si256();
    __m256i lo = _mm256_broadcastsi128_si256(lo1), hi = _mm256_broadcastsi128_si256(hi1);
    for (size_t at = from; at + 32 < n; at += 32) {
        __m256i a = _mm256_loadu_si256((const __m256i *)(d + at));
        __m256i p = _mm256_and_si256(_mm256_shuffle_epi8(lo, _mm256_and_si256(a, mask)),
            _mm256_shuffle_epi8(hi, _mm256_and_si256(_mm256_srli_epi16(a, 4), mask)));
        if (!_mm256_testz_si256(p, p)) {
            __m256i c = _mm256_loadu_si256((const __m256i *)(d + at + 1));
            __m256i r = _mm256_and_si256(p, _mm256_and_si256(_mm256_shuffle_epi8(hi, _mm256_and_si256(c, mask)),
                _mm256_shuffle_epi8(lo, _mm256_and_si256(_mm256_srli_epi16(c, 4), mask))));
            uint64_t m = (~(uint32_t)_mm256_movemask_epi8(_mm256_cmpeq_epi8(r, zero))) & 0xffffffffULL;
            if (m != 0) return at + (uint64_t)__builtin_ctzll(m);
        }
    }
    return n;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t d[4096]; for (size_t i = 0; i < 4096; i++) d[i] = 0x20;
    d[4000] = 0x7a; d[4001] = 0xa7;
    __m128i lo = _mm_setr_epi8(0,0,0,0,0,0,0,0,0,0,1,0,0,0,0,0), hi = _mm_setr_epi8(0,0,0,0,0,0,0,1,0,0,0,0,0,0,0,0);
    for (uint64_t i = 0; i < n; i++) sum = sum * 31ULL + nibbles(d, 4096, lo, hi, i & 31);
    printf("%llu\n", (unsigned long long)sum);
}
