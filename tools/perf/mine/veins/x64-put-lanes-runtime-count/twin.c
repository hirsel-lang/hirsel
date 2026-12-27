#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
__attribute__((target("avx2")))
static uint64_t run(uint8_t *dst, uint64_t n) {
    uint64_t len = 0;
    for (uint64_t i = 0; i < n; i++) {
        uint64_t k = i & 31;
        __m256i v = _mm256_set1_epi8((uint8_t)(i * 13 + 7));
        _mm256_storeu_si256((__m256i *)(dst + len), v);
        len += k;
    }
    uint64_t sum = 0;
    for (uint64_t i = 0; i < len; i++) sum = sum * 131 + dst[i];
    return sum;
}
int main(int argc, char **argv) {
    static uint8_t dst[70000000];
    if (argc != 2 || !__builtin_cpu_supports("avx2")) return 2;
    printf("%lu\n", (unsigned long)run(dst, strtoull(argv[1], 0, 10)));
}
