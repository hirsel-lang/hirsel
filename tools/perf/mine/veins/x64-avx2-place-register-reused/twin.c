#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static const uint8_t PLACES[8] = {0, 6, 2, 12, 10, 4, 14, 8};

__attribute__((target("avx2"), noinline)) static __m256i turn(const uint64_t *m, uint64_t n) {
    __m256i a = _mm256_setr_epi64x(1, 2, 3, 4);
    for (uint64_t i = 0; i < n; i++) {
        __m128i low = _mm_loadu_si128((const __m128i *)(m + PLACES[i & 7]));
        __m128i high = _mm_loadu_si128((const __m128i *)(m + PLACES[(i + 3) & 7]));
        __m256i x = _mm256_inserti128_si256(_mm256_castsi128_si256(low), high, 1);
        a = _mm256_add_epi64(_mm256_xor_si256(a, x), _mm256_slli_epi64(a, 7));
        a = _mm256_xor_si256(a, _mm256_srli_epi64(a, 9));
        a = _mm256_add_epi64(a, _mm256_slli_epi64(a, 3));
        a = _mm256_xor_si256(a, _mm256_srli_epi64(a, 5));
    }
    return a;
}

int main(int argc, char **argv) {
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    uint64_t m[257];
    for (uint64_t i = 0; i < 257; i++) m[i] = (i + 1) * 0x9e3779b97f4a7c15u;
    uint64_t a[4];
    _mm256_storeu_si256((__m256i *)a, turn(m, strtoull(argv[1], 0, 10)));
    printf("%lu\n", (unsigned long)(a[0] ^ a[1] ^ a[2] ^ a[3]));
}
