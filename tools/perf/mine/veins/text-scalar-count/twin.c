#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t count(const char *p, uint64_t n) {
    uint64_t i = 0, c = 0;
    for (; i + 16 <= n; i += 16) {
        __m128i lead = _mm_cmpgt_epi8(_mm_loadu_si128((const __m128i *)(p + i)), _mm_set1_epi8(-65));
        __m128i sum = _mm_sad_epu8(_mm_sub_epi8(_mm_setzero_si128(), lead), _mm_setzero_si128());
        c += _mm_cvtsi128_si64(sum) + _mm_extract_epi16(sum, 4);
    }
    for (; i < n; i++) c += (p[i] & 0xc0) != 0x80;
    return c;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), len = 0, total = 0;
    char s[176];
    for (int i = 0; i < 96; i++) if (i % 7 == 0) { memcpy(s + len, "é", 2); len += 2; } else s[len++] = 'a';
    for (uint64_t i = 0; i < n; i++) {
        if (i % 7 == 0) { memcpy(s + len, "é", 2); len += 2; } else s[len++] = 'a';
        total = total * 31 + count(s, len);
        if (len > 160) len = 0;
    }
    printf("%llu\n", (unsigned long long)total);
}
