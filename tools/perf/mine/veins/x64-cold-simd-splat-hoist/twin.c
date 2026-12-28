#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t scan(const uint8_t *raw, uint64_t n, uint64_t at, uint64_t flow) {
    if (at > n) return scan(raw, n, at - n, flow) ^ 1;
    while (n - at >= 32) {
        __m256i r = _mm256_loadu_si256((const __m256i *)(raw + at));
        __m256i s = _mm256_or_si256(_mm256_cmpeq_epi8(r, _mm256_set1_epi8('\n')), _mm256_cmpeq_epi8(r, _mm256_set1_epi8(':')));
        if (flow == 0) {
            s = _mm256_or_si256(s, _mm256_or_si256(_mm256_cmpeq_epi8(r, _mm256_set1_epi8('[')), _mm256_cmpeq_epi8(r, _mm256_set1_epi8(']'))));
        }
        uint32_t m = (uint32_t)_mm256_movemask_epi8(s);
        if (m) return at + (uint64_t)__builtin_ctz(m);
        at += 32;
    }
    return at;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    const uint8_t buf[] = "a\naaaaaaaaa:aaaaaaaa[aaa]aaa:aaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + scan(buf, 58, i & 63, (i / 64) & 63);
    printf("%llu\n", (unsigned long long)sum);
}
