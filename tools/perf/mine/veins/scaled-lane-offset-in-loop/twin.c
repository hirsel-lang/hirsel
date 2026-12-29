#include <emmintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((noinline)) static void mix(uint64_t *restrict out, const uint64_t *restrict ys) {
    for (uint64_t i = 0; i < 256; i++) {
        __m128i x = _mm_loadu_si128((void *)(out + 2 * i)), y = _mm_loadu_si128((void *)(ys + 2 * i));
        _mm_storeu_si128((void *)(out + 2 * i), _mm_xor_si128(_mm_xor_si128(x, _mm_slli_epi64(x, 7)), y));
    }
}
int main(int argc, char **argv) {
    if (argc < 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0, xs[512], ys[512];
    for (int i = 0; i < 512; i++) xs[i] = 9, ys[i] = 5;
    for (uint64_t i = 0; i < n; i++) {
        ys[i & 511] = (sum ^ i) * 0x9e3779b97f4a7c15u;
        mix(xs, ys);
        sum = sum * 31 + xs[(i * 7) & 511];
    }
    printf("%llu\n", (unsigned long long)sum);
}
