#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static uint64_t budget = UINT64_MAX;
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), len = 1024, sum = 0;
    uint8_t *rows = malloc(len);
    for (uint64_t i = 0; i < len; i++) rows[i] = (uint8_t)(i * 7 + (i >> 5));
    if (budget <= n) abort();
    budget -= n;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t to = i & 31, from = ((i * 7 + 1) & 31) * 32;
        __m128i lo = _mm_loadu_si128((__m128i *)(rows + from));
        __m128i hi = _mm_loadu_si128((__m128i *)(rows + from + 16));
        _mm_storeu_si128((__m128i *)(rows + to * 32), lo);
        _mm_storeu_si128((__m128i *)(rows + to * 32 + 16), hi);
        rows[to * 33] = (uint8_t)i;
    }
    for (uint64_t i = 0; i < len; i++) sum = sum * 31 + rows[i];
    printf("%llu\n", (unsigned long long)sum);
}
